# AW live programmable harness — implementation queue

Design base: `a47492f45813f1e85f85e706e7f33292f0c3e6f0`
Implementation baseline: `746101e2f60f14146d86f641b453b1baae848713`
**Current at 9 December 2026.** The [comprehensive handoff](../../docs/AW-LIVE-HARNESS-FULL-COMPREHENSIVE-HANDOFF-2026-12-09.md) gives the local CLI checkpoint, Codex/Pi status, complete historical index and next isolation workflow. The [M1 technical decision](FOUNDATIONS.md#m1-decision--signed-0ea8293) qualifies HP-1–3 for the supported profiles. The [December 6 handoff](../../docs/AW-LIVE-HARNESS-FULL-COMPREHENSIVE-HANDOFF-2026-12-06.md) covers Jobs and Events through the portable output reader. The [finite Jobs checkpoint](#6-december-2026--portable-finite-jobs) covers finite cancellation, stdin, per-consumer ACK, binary output, resumable copies and same-user attachment from Rust, the CLI and MCP Inspect/Work. [HP-4](#hp-4--client-and-transport-expansion) also covers registering, observing and cancelling a standing directory watch on the running Linux owner from Rust and MCP, with retained replay into the example SQLite indexer. Attached Rust and MCP can register, observe and cancel non-waking alarms through the same owner. Attached readers can discover the bound Agent’s active Turn, page its Turn history and use conditional `jobs.get` on a selected Turn. The [7 December handoff](../../docs/AW-LIVE-HARNESS-FULL-COMPREHENSIVE-HANDOFF-2026-12-07.md) covers foreground submission and original Task recovery through signed `8e59782`, the complete history and its executed checks. The [private child workflow](../../../examples/sdk-client/README.md#create-and-recover-a-private-child) covers keyed creation, worker retirement and receipt recovery. An optional initial Input and the [separately selected first Turn](../../../examples/sdk-client/README.md#recover-a-childs-initial-turn) are qualified on the running Linux owner. Planner, reviewer and specialist workflows now use application-authored ordinary Agents. Earlier native guardian and team checkpoints remain historical. [Current SDK workflow](../../../examples/sdk-client/README.md#select-a-harness-for-an-owner-funded-child)

**Earlier implementation status.** HP-1 in progress; native, shared control-v2, attached Rust and MCP expose original Agent operations, revision-checked close, bounded staged Inputs, repeatable Agent/Turn snapshots and bounded observation waits. The MCP CLI drives its original root Agent with joined shutdown. HP-2 now has normalized composition, frozen native preparation and durable private candidates through prepare/get/fork/diff. Initial frozen native adoption and exact Turn association are implemented. Original pipeline and retry constraints preserve admitted selection across steps and retry forks. Routing carries those constraints into working admission; planner and child routing source authority is retained. Keyed native activation changes instructions/limits over the same installed components with exact restart restoration. Configured shared Control, attached Rust and MCP now activate compatible candidates through the original adopted Agent driver. EventType, EventHandler, Hook and View definitions share atomic native extension publication with coherent snapshots and exact local handles. Registered Hook revisions, ordered native Turn-hook replacement, original-driver native resolution and exact routing admission are committed through signed `f33c8c2`; focused adapter/Store, strict feature and dependency checks passed. Optional trusted native preparation on the original adopted Agent driver now enables changed selections through configured shared Control, attached Rust and MCP, with native preparation outside admission and original final checks. Routing classifier Hook admission captures exact native scope and records private evidence through its original operation owner. Signed planner checkpoint `fa43de2` checks exact native scope against its original parent Turn and records private paid-admission evidence. Signed checkpoint `dfa016a` includes Reviewer, Summary, side/title and original Hook custody. Its reviewer continuation applies that contract through original policy/joined-evidence owners and retains unsettled review custody in harness activation. The Summary continuation captures exact plan-target scope, establishes original ContextFlow intent before Hooks, retains private admission and adds indexed target quiescence through schema 67. The side/title continuation now captures exact native Step admission and the original context validator through indexed original auxiliary facts and Process recovery (schema 68). Original Runtime Hook reservations now retain exact Turn/deadline custody until receiver abandonment, with a fenced read-only per-Actor HookCustody projection from original maps; real native parked/idle closure scenarios qualify that boundary while existing admission still drains work. Signed checkpoint `044d82d` makes the live close owner refuse retained Hook custody before terminal publication and expose original fenced diagnostics, preserving Closing and original cleanup/retry. Signed checkpoint `f1ad21c` adds checked native State declarations retaining exact application owner Arcs through the original registry and snapshot preparation, with separate interface/schema versions and expected semantic/scope contracts. Signed checkpoint `c36009d` runs selected native side/title Prompt Hooks after original auxiliary intent, preserving fixed Prompt execution once, the immutable admitted input anchor and original authority/settlement. Signed checkpoint `d0b1fd5` adds typed native InstructionProgram/InstructionProjection authoring through the existing Prompt Hook adapter. Signed checkpoint `ac016eb` binds pending-context captures to original admission; signed `dc7dce8` preserves durable order, repetitions and empty evidence through ContextFlow, archive and replication (Store schema 69). Signed checkpoint `5ee840e` adds native ContextProgram ordering; signed `51ce053` adds explicit selected/discarded partitions under original full-set authority and admission. Signed checkpoint `1a6063b` adds exact bounded UTF-8 prefixes with per-occurrence evidence through Store schema 70, archive v4 and replica v5, retaining legacy full-text representations. Signed checkpoint `ba2caac` registers native Context implementations through the original ExtensionRegistry, retains checked snapshot selections, and replaces selected Context roots through the original Agent and adopted driver. Unchanged handles and component dependencies remain exact; original CAS/replay, current authority and self-MCP busy refusal remain. Signed checkpoint `bfcb442` retains exact admitted Context across original unfrozen authority-segment rebuilds, with explicit Store Pending/Admitted scope and current source checks. Signed checkpoint `8e8afc4` adds checked native original-loop scheduling Strategy through existing ToolParallelism lifecycles and the adopted driver. Signed checkpoint `d3cc03a` captures checked native Toolset selections from the original ToolRegistry, stages original-owner/registration proof before CAS, and fences undeclared provider batches before Tool validation/Hooks/intents/effects. Signed checkpoint `d9ee39d` selects an already-authorized model on the same original account/provider through checked native Route preparation, aligning effective Agent identity and next-Turn driver selection without new grants. Signed checkpoint `09e2857` records bounded typed Tool declaration evidence through original invocation admission, settlement and recovery, retaining legacy unknown and explicit empty under Store71/conditional JSONL2/archive5/portable AW2/replica6. Signed checkpoint `e5c25dd` exposes scoped read-only native Tool inspection during original Prompt callbacks, using exact host-captured registrations and current ToolPolicy/Envelope authority. Signed checkpoint `0897070` forwards explicit optional scopes through typed InstructionProgram/InstructionHook. Signed checkpoint `cf510a2` adds separately host-authorized native Prompt visibility restriction, preserving original grants and final declaration evidence with preparation-local monotone composition. Signed checkpoint `9477781` supplies scoped read-only metadata at original ToolCall/ToolResult callbacks, bound to actual originating invocation declarations and current authority. Signed checkpoint `3486a5a` adds explicit optional ContextProgram Tool inspection over original captured ContextBlocks, with owner checks at configuration, selected/retained preparation and each callback. Its view is prospective before Prompt Hooks; mutation remains Prompt-only and original ContextFlow admission/evidence remains authoritative. Signed checkpoint `90c3ff9` retains original runtime generation/host, exact peer grant and cancellation through canonical finite reads and Process tails, preserving original producer proof, budgets, delivery credit and post-close inspection. Signed checkpoint `9db1145` shares configured finite-read validation, rendering, waits and original delivery credit between JobsTool and a public native API qualified through actual Agent admission. Signed typed Through-ACK and Finish share the original Job owner with namespace/cancellation and exact Control commit fencing. Finish explicitly releases unread known-terminal output, preserves all-target validation and factual partial-cleanup/projection outcomes, and refuses in-flight journal transitions. Twenty-three focused tests and strict affected-library/build checks pass; dependency-tree qualification is retained from unchanged manifests. Generic invocation and public callback lifetime remain open. Unchanged dependencies/custody, participant Input captures and current authority remain original. Broader Route/Tool facets and pipeline/controller Strategy remain open. Broader source selection and new mid-Turn Context admission remain open. Concrete State values/CAS/migration, independent policy-guardian/delegated selection, overlapping admitted old/new execution and generalized state/retirement remain pending. Signed checkpoint `e434b0f` includes typed Through-ACK and Finish. The signed typed Get slice shares original status/tail projection, captures exact status/payload lifetimes across waits, conjoins original Actor authority for tail delivery and composes through admitted native Finish. Twenty focused tests plus strict adapter/default-minimal CLI checks pass; producer proof remains preflight and broader foundation gates remain open. Signed checkpoint `60a2840` includes typed finite Get. The signed typed Cancel slice captures original Control and namespace before routing/preparation, retains existing replay, fences original cancellation intent/runner selection and preserves factual post-effect outcomes. Twenty-six focused tests and strict adapter/default-minimal CLI checks pass; broader foundation gates remain open. Signed checkpoint `5abaf42` includes typed finite Cancel. Signed checkpoint `05ac5f3` includes typed finite Send, which shares original Process stdin and replay, captures exact independent jobs_send/process.input and namespace through queue handoff, and preserves factual versus uncertain outcomes. Queue reservation is inert; OS writes remain asynchronous. See the latest checkpoint for executed qualification and open gates. Typed unified Jobs List now shares original finite/Agent exposure owners, exact independent Read lifetime and consumed-root byte-budget pagination. Seventeen focused tests and strict adapter/default-minimal CLI pass; broader query/snapshot contracts remain open.
At that earlier checkpoint, the HP-1–3 technical exit was open.
Map: [IMPLEMENTATION](IMPLEMENTATION.md) · Contracts: [API_AND_PROTOCOLS](API_AND_PROTOCOLS.md)

HP identifiers are local to this plan. Existing R6/DL-200 ownership and queue remain
authoritative. HP-1–3 establish the shared contracts and working programmable
substrate; later component phases consume those boundaries independently.
Each checkbox represents a coherent deliverable, not an accessor or evidence artifact.

## Committed

### 9 December 2026 — local coding workspace and SDK

- [x] `9d768eb` — Explain pinned context selection and admit optional UTF-8 prefixes within the caller’s byte budget.
- [x] `f92dabe` and `abe5811` — Validate bounded media in `aw-tools`, send ordered input through compatible providers and check strict final answers in the Agent and one-shot CLI.
- [x] `f25c48e` — Recover an application-owned two-child handoff and resume the original accepted send through Rust or MCP.
- [x] `a172a9c` and `6150bd5` — Recover the original browser Turn, attachments and structured result. Steer it, queue a follow-up, answer questions and review a native write against the current file. The [local coding plan](CODEX_PARITY.md#l5-implementation-checkpoint) records the workflow results and remaining gates.
- [x] `5efa054` — Hand the pinned Linux Bubblewrap command to the existing Process owner. The [repository check](../../../crates/aw-process/tests/sandbox_repository.rs) passed as UID 1000 in an L5 Linux guest with a working loopback control.
- [x] `313bb44` — Run direct Bash and Graph Bash under the same prepared Linux sandbox. An [ordinary Agent Turn](../../../crates/aw-tools-adapter/tests/sandbox_bash.rs) wrote `21` then `42` within its grant and preserved the private sibling and read-only input.
- [x] `75e8f17` — The full Linux foreground CLI selects an operator-owned Bash profile. Its SQLite and memory-only execution paths bind the original Agent to the correct Job runtime.

### 6 December 2026 — portable finite Jobs

- [x] `506e78f` — Unified Jobs, Events, durable source constructors and operation recovery across supported clients. See the [workflow guide](../../docs/SDK.md) for histate index checkpoints and source registration.
- [x] `94e5672` — List and observe a Turn’s published Process and Graph roots with current authority, conditional snapshots and bounded waits.
- [x] `1e392ec` — Read retained Process or Graph-node output from the original owner through embedded Rust, attached stdio and MCP. Absolute byte ranges can be replayed. The portable UTF-8 profile preserves all delivery and ACK credit. Standalone MCP Work can explicitly select local tools.
- The [December 6 verification record](../../docs/AW-LIVE-HARNESS-FULL-COMPREHENSIVE-HANDOFF-2026-12-06.md#verification-at-this-checkpoint) covers the status and output checkpoints.
- [x] `bec0fc8` — HP-4 finite cancellation. Attached Rust and eligible MCP connections submit `jobs.cancel` for a listed Process or Graph root on the issuing Agent. The original manager accepts the stop under its native control grant, Actor Envelope, publication and writer. The caller's original Store key recovers the receipt through `operations.get`. An unresolved claim prevents redispatch. Use `jobs.get` for settlement. [SDK workflow](../../docs/SDK.md#cancel-a-listed-process-or-graph)
- [x] `b6fb97a` — HP-4 portable finite send. Attached Rust and eligible MCP connections can send keyed UTF-8 text or EOF to a listed Process root or interactive Graph node on the issuing Agent. The original Process writer confirms the handoff revision. The Store retains the request fingerprint and outcome so a lost reply or a possibly partial write can be inspected through `operations.get`. [SDK workflow](../../docs/SDK.md#send-text-or-eof-to-a-live-process)
- [x] `d2590ab` — HP-4 portable finite ACK. Attached Rust and eligible MCP connections can credit an exact Node page using `jobs.read` with `for_ack: true`. The original output manager records only a contiguous delivered prefix for the authenticated consumer. Keyed `jobs.ack` acknowledges those bytes or explicitly finishes the consumer’s enrolled streams on a terminal node. The original Store recovers the receipt through `operations.get`. [SDK workflow](../../docs/SDK.md#acknowledge-output-after-processing-it)
- [x] `c2e0f9a` — HP-4 binary finite output. An eligible `jobs.read` accepts `encoding: "base64"` for any retained byte range. The attached Rust SDK returns decoded bytes. MCP returns canonical padded base64. Both use the existing producer, raw-byte offsets and consumer ACK credit. [SDK workflow](../../docs/SDK.md#read-binary-output)
- [x] `3e1f1b9` — HP-4 resumable finite-output consumer. The [attached Rust example](../../../examples/sdk-client/README.md#copy-a-finite-output-stream) copies an exact node stream into application-owned SQLite. It saves bytes, raw offset and ACK key atomically, reconciles the key on reconnect and exports a complete stream offline. The original live JobManager supplies subsequent pages. A cold Store can still answer the final receipt lookup.
- [x] `67213e8` — HP-4 same-user local attachment. `aw agent --server-control` offers a finite Jobs profile on its existing Unix socket. `aw attach` discovers or attaches to the original Agent. Direct Rust uses `Client::into_control` with the same exact origin. Both dispatch through the original Store, caller and JobManager. A shared view switch that replaces the executing Agent retires the binding. [Protocol](../../docs/LOCAL-PROTOCOL.md#finite-jobs-over-the-same-user-socket) · [Runnable consumer](../../../examples/sdk-client/README.md#copy-a-finite-output-stream)
- [x] `10c4baa` — HP-4 attached MCP Inspect. `aw mcp attach --stdio --server-socket PATH ORIGIN` serves the read-only tools supported by that original Linux owner. A listed finite root can be observed with conditional `jobs.get`, retained output read at an absolute offset and an existing operation receipt recovered by its key. Inspect reads do not enroll a consumer for ACK. [MCP usage](../../../crates/aw-mcp/README.md#inspect-a-running-linux-owner-over-stdio)
- [x] `acddefc` — HP-4 attached MCP Work. Explicit `--mcp-profile work` on `aw mcp attach` adds credited text and binary reads and keyed ACK when the original owner advertises them. The SDK and MCP can resolve the same saved operation key under the same Store, consumer and Agent. The default Inspect profile stays read-only. [Usage](../../../crates/aw-mcp/README.md#acknowledge-output-with-attached-work)
- [x] `7a29264` — HP-4 finite cancellation and stdin on the running Linux owner. The socket and each attached MCP Work connection select their permitted writes independently. Rust and MCP can send UTF-8 text or EOF to a Process or an interactive Graph node, or cancel a listed Process or Graph root. Each mutation uses the issuing Agent’s original grants, writer and keyed receipt. The default write selection is `jobs.ack`. Inspect remains read-only. [Socket protocol](../../docs/LOCAL-PROTOCOL.md#finite-jobs-over-the-same-user-socket) · [Work selection](../../../crates/aw-mcp/README.md#cancel-a-job-or-write-to-stdin-with-attached-work)

### 6 December 2026 — directory watch replay on the running Linux owner

- [x] `21107ed` — The same-user socket can opt in to `events.read` for registered directory change streams. Each read checks the exact source, issuing Agent, original caller, file grant, access generation and writer epoch. The Store owns the facts and checkpoints. The original driver records changes while clients disconnect. [Socket protocol](../../docs/LOCAL-PROTOCOL.md#directory-watch-replay-over-the-same-user-socket)
- An MCP Inspect or Work connection selects one `fs.watch` operation key. The adapter resolves it through `operations.get`, verifies current replay authority, and publishes the exact subject in the `aw_events_read` schema. Rust and MCP can replay from the same application checkpoint. [MCP usage](../../../crates/aw-mcp/README.md#replay-a-directory-watch-with-attached-inspect) · [SQLite consumer](../../../examples/sdk-client/README.md#drain-a-directory-watch-into-sqlite)

### 7 December 2026 — attached directory watch registration

- [x] `b6db55c` — The running Linux owner offers directory-change `fs.watch` under `--server-control-register-watch` and its original native scoped `read` grant. Attached Rust and an independently selected MCP Work client can register a standing watch under an existing Turn of the bound Agent. The original owner arms the watch and commits the Job and starting checkpoint. Both clients can recover that registration with the saved key through `operations.get`. [Socket protocol](../../docs/LOCAL-PROTOCOL.md#register-a-directory-watch-over-the-same-user-socket) · [MCP Work](../../../crates/aw-mcp/README.md#register-a-directory-watch-with-attached-work)
- [x] The [Rust consumer](../../../examples/sdk-client/README.md#drain-a-directory-watch-into-sqlite) can register a recursive whole-tree watch directly on the socket. Its SQLite drain and resume commands remain lookup-only and can consume a registration made by another client.

### 7 December 2026 — standing watch Job lifecycle on the running Linux owner

- [x] `22fda36` — `--server-control-watch-events` admits conditional `jobs.get` for an exact standing directory watch under its original file grant. Selecting `jobs.cancel` on the socket admits keyed retirement. The native owner checks the original registration, current Agent access and writer epoch inside the existing cancellation transaction. After commit it releases the exact watch worker. Committed changes retain their Event subject and checkpoint history. [Local protocol](../../docs/LOCAL-PROTOCOL.md#directory-watch-lifecycle-over-the-same-user-socket)
- [x] An MCP Inspect or Work connection pins the registration key with `--mcp-watch`. Its Jobs schemas include the exact watch and eligible finite roots. Work also needs an explicit cancellation selection. The native v1 upgrade negotiates support for these targets. A legacy client receives the original finite-only Jobs catalog. The Rust consumer supports conditional status and keyed cancellation directly. [MCP usage](../../../crates/aw-mcp/README.md#observe-and-cancel-a-selected-directory-watch) · [Rust usage](../../../examples/sdk-client/README.md#observe-and-retire-a-directory-watch)

### 7 December 2026 — future delivery from a directory watch on the running Linux owner

- [x] `fad4638` — Rust and attached MCP Work can set an exact standing watch’s future delivery to its issuing Agent using keyed `events.subscribe`. The owner and MCP select writes independently. Both the subject and recipient are fixed in the selected MCP tool schema. Use `operations.get` to recover each enable or withdrawal and `events.read` to drain the consumer’s checkpoint. [Socket contract](../../docs/LOCAL-PROTOCOL.md#directory-watch-delivery-over-the-same-user-socket) · [Rust example](../../../examples/sdk-client/README.md#deliver-future-changes-to-the-issuing-agent)
- [x] Eligible changes and their recipient EventInputs commit together through the Store’s original admission and generation rules. A one-shot consumes one occurrence. Each protected input carries the Event identity. File detail stays in authorized replay. A delivery failure preserves the file facts and scan progress for bounded retry while the watch is live. After retirement, the consumer can recover retained changes from its checkpoint. The foreground owner starts no inference Turn for this subscription.

### 7 December 2026 — alarms on the running Linux owner

- [x] `0f0472d` — The Linux socket can select `alarm` registration and alarm status independently. Attach to the issuing Agent, supply an existing Turn and UTC deadline with wake disabled, and recover the original registration through `operations.get`. The original clock settles the Job while the consumer is disconnected. [Socket contract](../../docs/LOCAL-PROTOCOL.md#alarms-on-the-same-user-socket) · [Rust example](../../../examples/sdk-client/README.md#resume-an-alarm-by-its-saved-key)
- [x] Selected MCP Work can register alarms. Inspect and Work can select an existing alarm by its registration key for conditional `jobs.get`. The owner checks the original clock, caller, Agent permission generation and writer epoch before and after waiting. MCP can select an independent directory watch on the same connection. [MCP selection](../../../crates/aw-mcp/README.md#register-and-observe-an-alarm)

### 7 December 2026 — cancel a selected alarm

- [x] `a61c786` — Attached Rust and selected MCP Work can cancel an issued alarm through the original clock. The socket and Work connection each select the existing `jobs.cancel` write. Save its operation key separately from the registration key. A conditional request uses the observed decimal revision. After a lost reply, recover the cancellation with `operations.get` and use the opaque Job version with `jobs.get` to observe settlement. [Rust example](../../../examples/sdk-client/README.md#cancel-the-selected-alarm) · [MCP Work](../../../crates/aw-mcp/README.md#cancel-a-selected-alarm)
- [x] A fresh cancellation checks the issuing principal and Agent, the original clock registration, the current grant generation and the writer epoch. When cancellation wins, the receipt is `applied` and the alarm is `cancelled`. When the deadline wins, an unconditional cancellation is `rejected` and the alarm stays `completed`. A stale revision conflicts before the key is recorded.

### 7 December 2026 — observe an exact Turn on the running Linux owner

- [x] `1ee456e` — The owner opts in with `--server-control-turns`. An attached Rust client can read an exact Turn of the bound Agent through `jobs.get` and compare its saved version after reconnecting. MCP Inspect or Work can select an existing readable Turn with `--mcp-turn TURN_REF`. The Store returns the original status, public result and admission-time harness selection under the caller's current permissions. [Socket contract](../../docs/LOCAL-PROTOCOL.md#observe-a-turn-on-the-same-user-socket) · [Runnable observer](../../../examples/sdk-client/README.md#observe-an-exact-turn-on-the-running-owner)

### 7 December 2026 — cancel an exact foreground Turn on the running Linux owner

- [x] `e665ffd` — Attached Rust and selected MCP Work can use keyed `jobs.cancel` for a Turn of the bound Agent. The journal matches the original foreground request receipt to its active native run before signaling the token captured with that receipt. The Store verifies its process incarnation, writer epoch and the caller's Control grant generation at claim and again at delivery. Foreground prompts keep their existing provider, journal and tool path.
- [x] `operations.get` recovers the original cancellation after reply loss. A committed claim with no final outcome is observable as `unknown` and cannot signal again. `jobs.get` reports the factual Turn status. MCP pins the selected ref and the independent Work write. [Socket contract](../../docs/LOCAL-PROTOCOL.md#cancel-the-exact-running-turn) · [Consumer workflow](../../../examples/sdk-client/README.md#cancel-the-exact-foreground-turn)

### 7 December 2026 — discover a running Turn from its bound Agent

- [x] `8437857` — With `--server-control-agent`, attached Rust can read the exact bound Agent using `jobs.get`. The original Store returns the journaled `active_turn` only while an admitted run and its source are visible. `AgentView::active_turn_ref()` pins the coordinate to its issuing Agent. A conditional comparison can wait across admission or settlement. [Socket contract](../../docs/LOCAL-PROTOCOL.md#discover-the-active-turn-on-the-bound-agent) · [Consumer](../../../examples/sdk-client/README.md#discover-the-active-turn)
- [x] An MCP Inspect or Work attachment selects that Agent with `--mcp-observe-agent`. Inspect also exposes the same snapshot at `aw://origin/job`. Following or cancelling a discovered Turn uses its independent exact-Turn selection and configured grants. [MCP selection](../../../crates/aw-mcp/README.md#discover-the-bound-agents-active-turn)

### 7 December 2026 — page the bound Agent's Turn history

- [x] `05b41cb` — `jobs.list` accepts `scope: "turns"`, the exact bound Agent, a page limit and an optional continuation. The original Store pager proves membership at the first read’s cut and checks current disclosure on each request. The live owner binds the cursor to its registration and writer. Readers can resume on another attachment to that owner. [Socket protocol](../../docs/LOCAL-PROTOCOL.md#page-the-bound-agents-turn-history)
- [x] The owner selects `--server-control-turn-history`. Rust exposes a typed page of canonical Turn refs. MCP Inspect and Work select it independently with `--mcp-turn-history`. A separate exact-Turn selection serves original status, result and admitted harness provenance. A negotiated profile distinguishes timeline and finite listings for old and new clients. [Consumer workflow](../../../examples/sdk-client/README.md#page-the-bound-agents-turn-history)

### 7 December 2026 — admit a specific direct send and recover its Turn

- [x] `31316b1` — An embedded owner can retain a fresh `PreparedAgentSend` through queue acceptance and ask the original Actor Service to admit that specific Input. The ordinary mailbox chooses the eligible head. The claim and execution-root reservation share a Store transaction that verifies the original caller, Store generation, Submit grant generation, writer, locator and untouched payload. The provider runs through the original Agent and journal. [Actor owner](../../../src/actor_owner.rs) · [Queue](../../../crates/aw-store/src/actor_queue.rs)
- [x] Attached Rust checks target-specific Turn observation before submitting a run with a positive read budget. Receipt-only recovery can retain the accepted Input. When the exact Turn is visible, `AgentRun` also retains the harness selection supplied by that Turn’s own snapshot. [Rust client](../../../crates/aw-client/README.md#submit-once-and-follow-the-original-turn)

### 7 December 2026 — submit to the running foreground Agent

- [x] `763537e` — The stock Linux owner accepts keyed `agents.send` for its bound Agent through the original Actor, writer, Store queue and provider selection. A fresh foreground send competes with web prompts and Session changes at the same admission gate. The Store ranks the proposed Input by its ordinary priority, FIFO position and four-urgent fairness rule before accepting it. Replay reads original custody. [Local protocol](../../docs/LOCAL-PROTOCOL.md#submit-text-to-the-bound-foreground-agent)
- [x] Attached Rust and explicitly selected MCP Work can submit with model tools disabled. The MCP schema fixes the target to the attachment’s origin. A confirmed Actor Turn uses its own keyed cancellation and original journal. Browser cancellation stays bound to the original web receipt. Browser and native clients read the same foreground occupancy in the existing Session snapshot. [Worked example](../../../examples/sdk-client/README.md#submit-to-the-running-agent)

### 7 December 2026 — recoverable MCP Tasks on the running Linux owner

- [x] `8e59782` — The existing MCP Tasks projection serves a same-user attachment to its exact foreground Agent. Standalone and attached cancellations verify the direct send's original Queue custody and Actor Input before signaling the exact Turn. The caller can recover its submission by operation key or reopen a permitted Tasks connection with its original handle. [Contract](../../../crates/aw-mcp/README.md#submission-tasks-on-a-running-owner) · [Implementation and verification](../../docs/AW-LIVE-HARNESS-FULL-COMPREHENSIVE-HANDOFF-2026-12-07.md#verification-on-l5)

### Selected auxiliary Prompt — original admission and cancellation

- [x] `9742228` — SQLite confirms the exact open side/title operation before its selected Prompt receives the kind. Fixed Prompt, other callbacks and journals without exact attestation receive no kind. No Tool grant or wire change.
- [x] `01e19d9` — an Agent-captured auxiliary executor retains the bound owner's cancellation alongside the caller's. Before intent: no attempt. After intent: settle once; cancellation after a completed reply withholds text and retains reported usage. No new token, task or ledger.
- Focused locked/offline: core auxiliary 7 passed; native SQLite auxiliary 1 passed (including blocked Prompt cancellation and owner reopen); strict core all-features/all-targets Clippy, scoped rustfmt/diff clean. Earlier admission checks: Store journal integration passed; core all-features lib 147 passed/1 ignored.
- [x] Ordered delivery: before each interested auxiliary Prompt/Step handler, recheck the original source, journal admission, bound owner cancellation and current provider grant. The original dispatcher retains chain timeout and ordering; ordinary Hooks use a static no-op gate. The first After handler revoking Session access prevents the next handler receiving paid text; SQLite retains usage.
- Delivery checks (locked/offline): core all-features lib 147 passed/1 ignored, auxiliary 7 passed; SQLite native auxiliary/reopen 1 passed; default CLI `jobs_list` 15 passed at normal stack size. Full CLI check, all-features host test build, strict all-target core Clippy and scoped rustfmt/diff passed.
- [x] Caller cancellation inside a synchronous Hook reproduced on `e66de07` (second handler entered). Each admitted delivery, provider dispatch and output release now polls the same caller/owner signal and absolute deadline. Begin/finish stay non-cancellable; after-reply cancellation retains usage. Core auxiliary 7, SQLite native/reopen 1, CLI policy 4 and Jobs 15 passed; full CLI check, strict core Clippy and scoped format/diff passed.
- [x] `Agent::run_auxiliary` takes a typed `AuxiliaryPrompt`. Inline `/btw` and `/title-generate` now share one caller/owner window across fixed context projection and the original admitted attempt. Each fixed Prompt rechecks source/provider and has no admitted kind. The requested (not remaining) timeout remains in the input digest. Explicit prepared-input execution remains supported.
- Focused results: core auxiliary 8 passed (including fixed source revocation and pre-intent caller cancellation); SQLite native/reopen 1 passed, with a fresh R2 combined side request reaching the provider and recovery. A restaged R2 Agent paired with still-active R1 correctly refused; historical R1 execution still uses its retained executor. All-features core lib 147 passed/1 ignored, CLI policy 4 passed; full CLI check, host test build and strict core Clippy passed.
- Signed combined CLI/core request: `a5fc7ca` (parent `65680d5`).
- [x] `8c9434c` — Child decisions use ToolContext's invocation/owner cancellation at Actor preflight, policy guardian, child classifier and fresh consumption. `cargo test --locked --offline -p aw-cli --bin aw subagents::tests::` (pinned `AW_BASH`, `AW_GIT`): 17 passed. The causal-only guardian retained its Claimed row without paid intent or Tool dispatch; the participant-funded successor completed.

- [x] `cc229e3` — a stop token does not select the accepted participant's payer. Pre-claim cancellation retains the Accepted Input; a later live drive uses the original provider. `aw-cli --lib actor_owner::tests::`: 49 passed.
- [x] `c2a2103` — forward the child budget journal's identity/segment context calls to the underlying journal. SQLite stable-child regression: legacy Session Submit without a segment previously passed the context gate; now refused. Stable child and whole-graph delegate passed; all-features CLI check passed. No new grant or receipt.
- [x] Move Assistant/Tool entries directly to the original child journal and copy only the completed invocation record needed by both the Turn journal and budget accounting. Whole-graph delegate, recursive budget and stable child passed; full CLI check passed. No benchmark claim.
- [x] Pure SDK: `aw_policy::offer::select` returns one complete host-defined offer; `intersect_limit` also backs existing route ceilings. Neither authorizes spend. Self-pay/sponsor and same-Domain defaults belong to the host. Locked/offline: 14 `aw-policy` unit tests, 2 doctests, 4 `aw-host --lib policy` tests and strict policy Clippy passed.
- [x] `a46c080` — Same-Domain self-pay: owner opt-in grants only the actual child View + Submit. Fresh reservations require its original dispatch, current child access generation and exact model ordinal; no default payer. The policy router settled two participant attempts, one native effect, zero owner calls. Locked/offline: router, 49 actor-owner, graph/recursive/stable children; 4 Store `subagent_` tests (including out-of-Domain rollback and post-admission revocation); explicit-selection core test. Strict core/Store Clippy passed; strict default CLI still hits the pre-existing `DriverCommand` size lint.
- [x] `35df37e` — Directional sponsor preflight: two native Stores must observe independent export/accept leases on the same exact offer and hosted Workspace placements. `cargo test --locked --offline -p aw-store --test resources`: 25 passed; changed budget/terms, reverse use, onward use and revocation refused. Read-only; not spending authority.
- [x] `3c6e8fe` — Bind the peer offer at Input preparation: match the resolved source reference to the destination creation record, both leases, parent Submit and the child writer/ACL. Ordinary acceptance cannot dispatch it. Owner inspection retains the binding after revocation; security metadata omits the funding locators. Locked/offline: Store `--test resources` 25 passed, `--lib actor_admission::` 3 passed, `--test store subagent_` 4 passed; CLI Actor owner 49 passed.
- [x] `950b78b` — Direct-host peer sponsorship: recheck both Domains, child rights and provider selection; reserve the named issuer budget for the original admitted model ordinal. Settle from the journal after expiry/revocation. An uncertain reply retains its hold; proof of non-dispatch can release it. No CLI default or built-in billing backend.
- Locked/offline: Store `--test resources` 29 passed, including shared sibling exhaustion, revocation during reservation and Agent success/lost reply with destination reopen. CLI `--lib actor_owner::tests::` 49 passed; positive self-pay router passed (two participant attempts, one native effect, no owner calls).
- [x] `2a7e2df` — [Onward funding](DESIGN.md#96-who-pays-for-a-fork): one terminal B → C hop, same participant/provider and A’s budget. Both A → B federations must permit re-delegation. B and C lease the exact parent Input, destination and narrower issuer grant; fresh C attempts use that grant’s sublimit and A’s shared remainder. No onward right on C.
- Three-Store regression: C completed one model call; its sibling was refused at the sublimit while B could still reserve. A cancelled Run with a Settled inbox fact cannot fund C; a completed, attached Run can. Widening, parent or grant substitution, revocation during reservation and further delegation refused. Locked/offline: Store resources 33, Actor admission 3, subagent Store regressions 4, public doctests 2; CLI Actor owner 49 and positive self-pay router passed. Strict Store Clippy, warning-free Store docs, all-features CLI check and scoped format/diff passed.

### Bound Agent driver queue

- [x] `Agent::next_turn_id()` reads the conversation counter directly. Queue, controller and child admission no longer clone history for this check. Locked/offline: core control (24), CLI driver (1) and subagents (17) passed; strict affected Clippy passed.

- [x] `e82405c` — Box the activation payload, not the coalesced wake. On `2a7e2df` strict default CLI Clippy reported an inline command of at least 472 bytes. `cargo clippy --locked --offline -p aw-cli -- -D warnings` and all-features CLI check passed.
- [x] Create shared Unix test roots with mode `0700`. Under `umask 022` the old helper created `0755` roots and the driver test stopped at the Store privacy check. Both lib/bin fixture collision tests and the root-driver wake/activation/replay/shutdown test now pass under `022`; the fixture test also passed under `000`. No change to production permission checks.

### `0066a81` — Summary hook delivery and settlement

- [x] Recheck the original Summary journal and selected provider before each interested Before/After hook. Caller and bound Agent-owner cancellation share the operation deadline; neither interrupts begin/finish. No new grant, receipt or Tool port.
- On `2402078`, SQLite delivered focus to the selected hook after source revocation; synchronous caller cancellation also reached the next callback. The regressions now stop both deliveries. With revocation after the paid reply, SQLite retained 7 input / 5 output tokens and no artifact. Cancellation during successful settlement withholds delivery without changing the completed receipt.
- Locked/offline: `aw-agent-core --all-features --lib --test auxiliary --test context_flow --test hardening` (150 + 8 + 23 + 14 passed, 1 ignored); `aw-store --all-features` native Summary/reopen (1), `--test context_flow summary` (3); `aw-store-jsonl --test compaction` (5). Strict core all-target Clippy with no default features and with all features; all-features CLI check and scoped format/diff passed. Planner and Reviewer delivery remain separate.

### `e8d97cf` — Planner hook delivery and settlement

- [x] Planner checks its original journal and selected provider at each Before/After callback through the same Step dispatcher as Summary and routing. Caller and bound Agent-owner cancellation stop further delivery; paid begin and finish are not raced. An empty hook chain does not clone task text or serialize a proposal.
- On `0066a81`, the second SQLite hook received both the task and the paid proposal after the first revoked membership. After the fix: Before revocation starts no attempt; After revocation settles 7 input / 5 output tokens with no tasks. Once access is restored, a fresh native operation delivers both phases in order and records one pending task. Reopen does not replay. Core also covers cancellation between hooks and during finish.
- Locked/offline: core all-features `--lib --test auxiliary --test context_flow --test hardening` (152 + 8 + 23 + 14 passed, 1 ignored); Store native planner/reopen (1), `--test store planner_` (2), routing (10), native Summary (1); JSONL compaction (5), CLI self-pay router (1). Strict core all-target Clippy (minimal, planner-only, all features), warning-free core docs, all-features CLI check and scoped rustfmt/diff passed. Reviewer hook delivery remains open; no new model-facing planner route.

### `10d6f52` — Reviewer hook delivery and settlement

- [x] Guardian Before/After hooks use the shared decision Step checks: original review journal, selected provider, caller and captured Agent-owner cancellation, one deadline. Empty chains do not clone joined evidence or serialize a verdict. Entered journal begin/finish are not interrupted; cancellation during finish withholds the return value, not the receipt.
- On `e8d97cf` the second hook received joined evidence and the paid verdict after the host withdrew membership. SQLite now starts no attempt on Before withdrawal; After withdrawal records one failed attempt and 7 input / 5 output tokens, with no verdict, approval request or release. The separate authorized `needs_human` case still requires an explicit owner decision. No replay on reopen.
- Locked/offline: core all-features `--lib` (154 passed, 1 ignored); reviewer-only `--lib reviewer::tests::` (4 passed); Store `--lib reviews::tests::` (2) and single-owner guardian-ask regression (1); pipeline `--lib guardian_review_` (2); CLI `--bin aw subagents::tests::` (17). Strict core all-target Clippy (minimal, reviewer-only, all features), reviewer SDK docs, all-features CLI check and scoped rustfmt/diff passed. No new guardian route or release authority.

### `044269d` — Hook-free auxiliary result delivery

- [x] Apply the same journal and provider checks to a completed auxiliary reply with or without Step hooks. An empty chain does not clone the answer. Caller or Agent-owner cancellation during `finish` withholds delivery without rewriting a completed receipt. No new selection, grant or retry path.
- On `10d6f52` the default executor returned a policy guardian’s answer after the participant lost Session View while the provider was in flight. SQLite now retains 7 input / 5 output tokens, no answer digest or decision. After reopen and regrant the original claim remains `GuardianUnknown`; resubmission does not call the provider. Core also reproduced the previous late-cancellation delivery.
- Locked/offline: core all-features `--lib --test auxiliary` (154 + 9 passed, 1 ignored); Store `--lib auxiliary::tests::` (2), original auxiliary journal and single-owner guardian-ask integrations (1 each); CLI `--lib policy_runtime::tests::` (4) and `--bin aw subagents::tests::` (17, installed `AW_BASH`/`AW_GIT`). Strict minimal/all-features core all-target and all-features Store library Clippy, core API docs, all-features CLI check and scoped format/diff passed.

### `f9870d3` — Store test lint

- [x] `cargo clippy --locked --offline -p aw-store --all-features --tests -- -D warnings` reproduced nine test-only failures on `044269d`; now passes without suppressions. The singleton assertions still compare complete rows, and the context test still checks ordered artifact IDs and projected text.
- Five affected SQLite tests passed by exact name: host operation authority, direct-child visibility, atomic context subset disposal, paid result across writer epochs, and native authored Read (11 scenarios). Scoped rustfmt and diff checks passed.

### Shared retained Job page rendering

- [x] `ec9d605` — `job_output`, finite `jobs_read` and native reads use `aw_tools::filesystem::job_manager::OutputPage::render`. EOF can fit without a continuation; partial text stops at a lossy UTF-8 boundary. Only the finite delivery owner records the returned raw prefix.
- On `f9870d3`, reading the final 384 bytes as Base64 under a 512-byte budget incorrectly returned a shorter page and continuation. Locked/offline: shared renderer (2) and adapter library (359) tests passed, including the real read/ACK regression. Strict all-features library Clippy passed for both crates.

### Native Jobs history reads

- [x] `80a1bae` — `JobsHistoryRead` requests messages or redacted Tool calls through the existing typed Read port. The wire adapter borrows validated fields until the router needs ownership. No new grants, registration or journal format.
- Locked/offline: `aw-cli --test jobs_list` (15) and `aw-tools-adapter --lib` (359) passed. The SQLite consumer checks persisted sibling arguments, grant revocation and a two-page Agent message read. Strict all-features Clippy for the affected libraries and Jobs integration passed.

- [x] `f671d7a` — Agent-root history keeps the longest whole-record prefix that fits with its cursor; exact Turns return all selected rows or a limit, never an unusable cursor. The existing SQLite test reproduced the one-byte-short failure on `80a1bae`. Locked/offline: CLI library `agent_jobs::tests::` (7), `--test jobs_list` (15) and strict affected Clippy passed.

- [x] `8f1d498` — Latest-result reads borrow the selected Turn's answer after the Store View check; no intermediate JSON row. The same SQLite regression caught a message cursor silently selecting the latest result on `f671d7a`. The 7 router and 15 Jobs tests and strict CLI library/Jobs Clippy passed.

- [x] `174701c` — Wire `jobs_read` refuses byte offsets and Base64 for Agent/Turn history. The journaled Jobs test reproduced an ignored offset on `8f1d498`; CLI Jobs (15), adapter library (359) and strict affected Clippy passed.
- [x] `8f61348` — Jobs routing looks up the stored parent only for `^`. CLI Jobs (15, including a delegated child's parent lookup), router (7) and strict CLI library/Jobs Clippy passed.
- [x] `6d67464` — Agent history pages select borrowed rows before JSON rendering. Original Store provenance checks, redactions and cursor indices are unchanged. All-features CLI router (7), Jobs (15, including named exclusion) and strict library/Jobs Clippy passed.
- [x] `73f8a58` — Core restore validation borrows history for SQLite, JSONL and portable readers. Agent load moves owned history after the same validation. Core lib (154 passed, 1 ignored), context/hardening (37), JSONL (12), portable format (5), SQLite context/import (32 + 1), CLI bounded history (1) and strict affected-library Clippy passed. `d83c44d` fixed the legacy v2 fixture, not the importer.
- [x] `10b84e3` — Paged Jobs history collects view and provenance from the same verified Store nodes. Local/sealed, 128 journaled Turns, 21-read medians (in-memory SQLite, test profile): separate view + attribution 25.4 + 18.7 / 25.0 + 18.2 ms; combined 26.7 / 25.5 ms. Existing Store history (38), CLI router (7), Jobs (15) and strict affected Clippy passed.
- [x] `28d336f` — Long valid filters can resume: history reuses the finite Jobs index codec under its own HMAC scope. On `10b84e3` four 128-byte names exceeded the cursor cap; the same read now resumes with a 48-character token. Locked/offline router (7), Jobs (15), adapter lib (359) and strict affected Clippy passed.

### `414e127` — routing classifier disclosure and settlement

- [x] The classifier uses the original caller/Agent-owner signal and deadline. Before each interested Step, provider dispatch and proposal release, recheck the relevant operation window. Each Step uses the original journal and provider selection. No hooks: no evidence clone or proposal serialization. Cancellation before intent starts no paid attempt; after reply, withhold the proposal and retain usage. Cancellation during finish cannot roll back the selection receipt.
- Reproduced both defects before the fix: the next Step received evidence after immediate cancellation (core) and after the first Step revoked source access (SQLite). After the fix, R2 received neither the revoked input nor paid proposal; SQLite settled 7 input / 5 output tokens and did not replay.
- Locked/offline: core all-features lib 149 passed / 1 ignored; auxiliary integration 8; Store all-features `routing::tests` 10 (including reopen); CLI lib policy 4 and whole-graph delegate 1. Strict core all-target Clippy, all-features CLI check and scoped rustfmt/diff passed. Not participant delegation or live-model qualification.
- [x] `9e32e82` — prepared original Tool: a validator cancelling its causal owner reproduced native entry. Check the original context before validation and again before dispatch. Borrow sealed JSON; keep factual receipts and replay unchanged. Locked/offline: focused Read 1, whole-graph delegate 1, CLI policy 4; all-features CLI check passed.
- [x] `41735a3` — empty slot and disabled local policy check cancellation at native entry without intercepting routed replay. Borrow the original arguments until a prepared executor must retain them. Adapter router 3, host refusal 1, whole-graph delegate 1, policy 4, full CLI check and strict adapter Clippy passed. Scripted real-Tool workflows: 3/3 valid first calls, Read/Graph/Bash 2/2/5 provider rounds; not a vLLM measurement.
- [x] Compute the original request digest once per routed call. Replay lookup and fresh admission share its lowercase hex; Remote Start uses the same bytes. Canonical JSON and domain separators unchanged. Whole-graph delegate 1, remote projection 1, CLI policy 4 and all-features CLI check passed. No throughput claim. Next unresolved authority: participant child Input (above); matched-model feedback needs an explicitly selected endpoint/model.

### `59063c4`, `7f2be5e` — authored Tool observations and typed Read siblings

- [x] Display/wire: headless, terminal, browser and persisted HTTP receipt (`59063c4`).
- [x] Bounded sequential children through original admission/receipt; typed Jobs Get and redacted Jobs consumer (`7f2be5e`). Focused runtime/feature results below under **Typed authored Read request**.

### `746101e` — live programmable harness design and documentation

- [x] Investigate current AW source and establish the complementary AW/ZeroGravity boundary.
- [x] Define canonical API/protocol contracts with simple reusable Rust primitives and focused verification.
- [x] Move the complete declared contract surface and baseline SDK/MCP integration into HP-1–3.
- [x] Separate independent component implementation from shared foundation decisions and versions.
- [x] Rewrite the root README for the requested mature product narrative, with two architecture SVGs and CLI/SDK/MCP examples.
- [x] Specify the bound SDK facade, lightweight public imports and explicit MCP server command behind those examples; runtime delivery remains pending.
- [x] Surface graph-native execution and AI-native tools in the mature README and architecture, with a source-audited compact batch example.

### `22bdf9d` — native Agent-state service

- [x] Extract the real Agent-state subset into opt-in `aw-host/service`: borrowed trusted CallContext, shared Store-backed list/get/edit/admission/access operations, and existing stdio delegation with public projections.
- [x] Revalidate the source baseline and qualify the native consumer, real stdio adapter, existing shared-owner regressions and default/minimal feature cuts.

### `8c198be` — native staged Inputs

- [x] Extract staged Inputs list/add/edit/delete/send with concrete original-owner ports, legacy delegation and original Store receipt/uncertainty semantics; qualify real native/legacy replay and retained-owner rollback.
- [x] Qualify original-owner uncertainty and replay with an external native consumer; compile the durable adapter and pass strict host Clippy.

### `1d43b82` — native Agent creation and close

- [x] Extract native Agent creation and close through the original activation/lifecycle owners, adapt legacy wrappers and qualify failure/replay, current revocation and actual Turn cancellation.

### `d3bad0f` — native direct submission and exact-Turn cancellation

- [x] Implement native direct text submission and exact-Turn cancellation with shared original custody, transactional authority and replay; qualify real execution, stale targets and unresolved controls.

### `d161f14` — shared control and attached stdio

- [x] Extract pure shared identities and bounded four-method control-v2 contracts; bind typed dispatch to existing native owners and expose it through durable stdio and the attached Rust client.

### `7c0db3c` — original-operation lookup

- [x] Add authorized read-only lookup of original send/cancel custody through native, shared v2 and attached Rust, retaining uncertainty and recovery without a live runtime route.

### `aa5c4f8` — exact Turn/result observation

- [x] Read authoritative exact Turn status, attachment, provider uncertainty and bounded retained result through native Jobs, shared jobs.get and attached Rust, preserving original source-access gates without a live runtime route.

### `38172bc` — shared Agent state

- [x] Apply the user-authorized local Git correction to signed `aa5c4f8` with expected-old-ref verification and restore only the 17 owned index entries; working files and unrelated staging are intact.
- [x] Add shared Agent enumeration, title/admission/access CAS operations and attached SDK methods, with current origin/target authority in the original Store transactions.

### `c5c0d8e` — canonical Agent creation

- [x] Add keyed Agent creation through native, shared control-v2 and attached Rust using original construction/publication custody, current authority and trusted activation.
- [x] Qualify focused creation/replay, original host execution and dependency-light builds; strict library Clippy and owned formatting/whitespace pass. Results below.

### `403e477` — minimal MCP over the shared Control

- [x] Add optional shared input schemas and an explicit MCP tools server over the existing bound Control, retaining original authority, operation custody and execution owners.
- [x] Add `aw mcp serve --stdio --mcp-profile authoring` and exercise real modern/legacy MCP clients against original native Agent creation and task execution.
- [x] Complete the final transport, CLI and dependency-cut checks recorded in the checkpoint below.

### `b26a96c` — original root Agent driver

- [x] Move the existing root Agent into its original owner's shared Queue driver, with bounded wake hints, exact-owner attachment/withdrawal and joined shutdown without implicit Agent close.
- [x] Reuse the existing host Tokio runtime through MCP serving and shutdown, preserving attached tool task lifetimes.
- [x] Finish the real MCP/driver lifecycle scenario, original child/close regressions, CLI execution and strict validation recorded below.

### `36aba2c` — repeatable owner-backed observations

- [x] Add original Store Agent/Turn snapshots with immutable equality cursors, current authorization and bounded async watching.
- [x] Expose the same read/watch contract through native Service, shared Control, attached Rust and MCP without execution side effects.
- [x] Qualify repeatability, authority changes, bounded cancellation and transport behavior through focused existing scenarios.

### `c60ab27` — shared Agent close

- [x] Expose revision-checked close through shared Control, attached Rust and MCP using the original bound lifecycle capability.
- [x] Retain origin/target authorization, original close settlement and entered mutation lifetime through transport cancellation.
- [x] Qualify original lifecycle, lost replies, shutdown drain, schemas and dependency cuts; results below.

### `e046cf4` — shared staged Inputs

- [x] Expose bounded Input metadata/text inspection and keyed add/edit/delete/send through native, shared Control, attached Rust and MCP.
- [x] Reuse original receipts and live publication/rollback, with scoped locators and prepared Store/caller authority.
- [x] Qualify shared receipt recovery, bounded payloads, original uncertainty, adapters and dependency cuts; results below.

### `d08cdb3` — normalized composition and frozen native bindings

- [x] Establish bounded shared definition/component contracts, canonical normalization, original Budget validation and semantic diff.
- [x] Resolve exact frozen native descriptors with concrete retained handles, no execution or fallback, and unavailable metadata inspection.
- [x] Qualify public native custody, canonical format, schema bounds, SDK/MCP compatibility and dependency cuts; results below.

### `45920cc` — durable private harness candidates

- [x] Persist bounded immutable normalized definitions in encrypted custody with current creator/Project/origin authority and original keyed publication receipts.
- [x] Expose prepare/get/fork/diff through native Service, shared Control, attached Rust and MCP without code resolution or activation.
- [x] Qualify focused Store, protocol, client, native/MCP/stdio integration and dependency cuts; results below.

### `bc7a28a` — initial native harness adoption and admission

- [x] Bind exact durable/native composition once, apply real instructions/limits and retain original native custody.
- [x] Capture exact identity in original Turn admission with current authority, retry identity and inert restart.
- [x] Expose authorized binding reads through native, shared Control, attached Rust and MCP.
- [x] Qualify focused native/Store/controller/transport behavior, strict checks and dependency cuts; results below.

### `a377bb3` — original pipeline and retry harness constraints

- [x] Preserve exact, explicitly unbound and legacy original-run provenance without backfill.
- [x] Capture original pipeline selection once, bind exact original attempts and associate native runs transactionally.
- [x] Resolve retry constraints from the first admitted run; validate input, destination and current authority before Prompt and final admission.
- [x] Scope transient operation bindings so errors/cancellation cannot contaminate later prompts.
- [x] Qualify migration, workflow/retry integration and affected feature cuts; results below.

### `da2c480` — routing and paid-decision source authority

- [x] Capture original routing source constraints and merge them with workflow pins before working Prompt/admission.
- [x] Revalidate canonical prompt evidence, actual actor and current candidate access through original routing owners.
- [x] Reuse original parent-run provenance for planner/delegation source gates without a duplicate snapshot table.
- [x] Forward child harness gates; preserve provider custody and scoped route cleanup.
- [x] Qualify migration, native routing, planner/delegation and affected feature cuts; results below.

### `3df3c2b` — expected-binding native activation

- [x] Establish canonical activation request/receipt and recover original publication through shared operation lookup.
- [x] Commit keyed expected-binding activation through the original Store while retaining native preparation and actual authority.
- [x] Replace instructions/limits over the same installed composition, preserving original custody and exact restart restoration.
- [x] Qualify real native execution, stale/replayed requests, rollback, original-work quiescence and affected dependency cuts; results below.

### `3bbf770` — original-driver activation across shared APIs

- [x] Bind optional executable activation to the original already-adopted Agent driver, without a second Agent or resolver.
- [x] Reuse installed native custody through a shared service helper and the original admission fence.
- [x] Expose the canonical keyed request/receipt through configured Control, attached Rust and MCP.
- [x] Qualify real driver execution, active-work refusal, replay/response loss, shutdown and affected feature cuts; results below.

### `10f7c98` — atomic native extension publication

- [x] Compose EventType, EventHandler and View definitions under one typed publication root using the existing staging/CAS owner.
- [x] Preserve existing leaf APIs, independent leaf revisions and exact registration identity across unrelated publication.
- [x] Provide extension-scoped typed registration and one coherent owned snapshot, with conservative original View retirement guards.
- [x] Qualify actual typed Event delivery/handler/View execution, failed and competing publication, aborted handles and affected dependency cuts; results below.

### `bcb1dc1` — snapshot-backed native preparation

- [x] Connect coherent typed registry resolution to the existing frozen native harness bundle.
- [x] Check declared registered component identities and retain original snapshot/native custody without assigning portable meaning to publication counters.
- [x] Qualify the public native composition and original Agent adoption/activation paths with affected dependency cuts; results below.

### `484c75ccfd0423397211f28f6edbddc17f3053f8` — registered native Hook revisions (signed)

- [x] Publish exact native Hook revisions atomically through the shared root while preserving original dispatch and retirement owners.
- [x] Resolve declared Hook references against registered implementation revisions and original typed identity.
- [x] Execute an independently authored registered Prompt hook through the original journaled Agent; qualify snapshot/revision/custody behavior and affected cuts; results below.

### `f33c8c29219836ad76092e8ccc7b71d10bfed8f7` — ordered native Hooks, original-driver preparation and exact routing admission (signed)

Pushed to `origin/main` on 2026-11-29; remote exact HEAD verified. The recovery,
resolver and routing checkpoints below preserve their pre-commit dated results.

#### Ordered selected native Hooks

- [x] Preserve schema-1 bytes/digests and add schema-2 explicit ordered exact Hook references, bounded to 32, with versioned digest domains and semantic diffs.
- [x] Resolve selected Hooks from checked native snapshots and stage a replaceable Turn-only suffix after the original fixed host prefix; retain original and current selected custody.
- [x] Reuse original activation CAS/replay for explicitly prepared selected-Hook changes while preserving all nonselected bindings/dependencies, four roots and current authority. Keep `activate_installed` limited to unchanged schema, selection and graph; configured driver resolution supplies exact preparation for changed selections.
- [x] Revalidate the preserved slice: control/schema 14, native preparation 1, original admission/replacement 1 and core SDK 14 pass (30 distinct tests); all 16 modified Rust roots pass edition-2021 formatting. Empty-suffix rollback/replay/restart pass; see the November 29 recovery checkpoint below.
- [x] Gate the service-only `PreparedHarness::ordered_hooks` accessor and complete affected adapter/Store/dependency checks and strict feature-cut Clippy. No full foundation gate is closed by these focused checks.

#### Trusted original-driver native preparation

- [x] Retain checked `PreparedHarness<T>` through an opaque native value and trusted resolver callback; no serialized executable handle, raw constructor or new registry.
- [x] Resolve authorized exact candidates outside the original driver's admission fence; recheck original replay, current authority, expected binding, lifecycle and busy state before enqueue and native installation.
- [x] Keep unchanged composition on the installed path, preserve self-MCP busy refusal, and release candidate/old Hook custody outside the admission mutex.
- [x] Exercise actual attached Rust and MCP changed-selection activation, wrong/missing preparation, competing CAS, compatible instruction updates, replay and busy/stale/stopped bypass in the existing original-driver scenario. Exact results are recorded in the latest checkpoint below.

No Store migration: schema 66, configuration and Sandbox boundaries remain unchanged.
#### Exact routing Hook admission

- [x] Capture the adopted Agent's immutable routing Hook chain, original Agent binding, exact harness pin and native custody; retain explicit fixed-host construction.
- [x] Validate exact original scope through opt-in RoutingJournal ports before Hooks, at original paid admission and around existing authority fences; unsupported journals fail closed.
- [x] Record private native/fixed admission provenance in the original routing transaction and expose an owner-authorized typed read without generic event/sync disclosure.
- [x] Preserve delegation budget forwarding, truthful paid settlement and existing activation quiescence; qualify the actual Store routing scenario and affected cuts in the latest checkpoint.

Other auxiliary selection still requires its own exact admission scope. Overlapping
older closures and continuation/state retirement remain original-owner work; this
slice adds no immediate-retirement guarantee or foundation exit.

### `fa43de26c3f57bad5912e1d1059cd4555182ad02` — exact planner Hook admission (signed)

Exact parent `f33c8c29219836ad76092e8ccc7b71d10bfed8f7`. Commit-only authorization;
this checkpoint is local and has not been pushed.

- [x] Capture the adopted Agent's exact Planner Hook chain, original binding and native custody, sharing only the retained native capture value with routing.
- [x] Validate the original active parent Turn's exact harness scope before Hooks and in the original paid planner transaction; retain explicit fixed-host behavior and fail-closed unsupported journals.
- [x] Record private local admission evidence with the original parent run and model ordinal; inspect under current original-owner/candidate authority without requiring the old Turn to remain active.
- [x] Qualify the existing native SDK/Store planner scenario, paid revocation/settlement, privacy and affected feature cuts without widening activation or CLI workflow claims.

### `dfa016aa9a70d592124dba0f7eb4c30a5e4a9cb9` — exact auxiliary admission and original Hook custody (signed)

Exact parent `fa43de26c3f57bad5912e1d1059cd4555182ad02`. The authorized commit
contains exactly 34 owned paths; its SSH signature was verified against the
configured public signing key. Local only; no push. Original index entries outside
the owned paths were preserved, and the reserved subtree was not inspected.

#### Exact reviewer Hook admission and original review custody

- [x] Capture the adopted parent Agent's exact Guardian Hook chain and native custody using the existing shared capture value; retain fixed-host construction and fail-closed scoped journal defaults.
- [x] Recheck exact original parent/run scope alongside existing policy, objective, joined evidence, root, provider and current-authority fences; record private admission in the original paid begin transaction.
- [x] Inspect exact original review admission under current ownership/Session/candidate authority, including after parent completion; keep human decisions, release and paid settlement in their existing owners.
- [x] Include admitted/started/unknown review operations in both original harness quiescence predicates, while settled verdict/human states do not imply running native Hooks.
- [x] Qualify real joined-source reviewer execution, policy/evidence refusal, revocation/paid usage, ended-parent custody, privacy, existing review flows and affected feature cuts.

#### Exact Summary target admission and original ContextFlow custody

- [x] Capture the original target Agent's native scope and ordered Hooks; preserve fixed execution and fail-closed unsupported journals.
- [x] Establish original managed intent before Hooks, settle cancellation/refusal without fabricated usage, and retain original provider/source/application owners.
- [x] Validate immutable plan-target scope and current selection, record private original admission, and recheck retained candidate authority in final artifact publication.
- [x] Add indexed target/operation quiescence through schema 67, using original started/interrupted process ownership and retaining unknown-usage/no-replay semantics.
- [x] Qualify native source/target/revocation/custody/recovery, migration/query-plan preservation, ContextFlow/JSONL/native regressions and affected feature cuts.

#### Exact side/title Step admission and original auxiliary custody

- [x] Capture the original Agent validator, native scope/custody and fixed-prefix plus selected Hooks; preserve separate fixed Prompt preparation and explicit empty Default behavior.
- [x] Run immutable Side/Title Before/After Steps after original durable begin, retaining source/head/account and current selection fences through cancellation and paid settlement.
- [x] Keep original start/terminal facts as the sole operation owner, with stable actor, exact input/target/provider identity, one-shot settlement and private native inspection.
- [x] Add original auxiliary custody to both harness predicates and indexed lookup through schema 68; recover dead/fenced owners without replay, refusing unowned intent in direct mode.
- [x] Qualify the real native scenario, fixed compatibility, both migration/index paths, legacy recovery, preserved Summary/Reviewer, native activation and affected feature/CLI cuts.

#### Original Hook continuation consumption and custody inspection

- [x] Retain original token/epoch/Turn/deadline through final receiver verification; release only through the existing reservation guard.
- [x] Refuse Actor release with retained pending/resolved Hook reservations; preserve original cancellation, authority and shared-message invalidation.
- [x] Expose exact per-Actor HookCustody through the original writer-fenced controller, without a wire method, cleanup or release grant.
- [x] Forward trusted completion through the original live Service; qualify authentic parked R1, independent R2 preparation, bounded self-MCP refusal and idle capture lifetime.
- [x] Preserve the dated Reviewer, Summary, side/title and 44-test continuation results; all 25 Rust roots and the exact 34-path commit passed formatting/whitespace checks.

### `044d82d575064e0e5b6a45b24578a2cf0a6a69f7` — original close custody diagnostics (signed)

Exact parent `dfa016aa9a70d592124dba0f7eb4c30a5e4a9cb9`. The authorized commit
contains exactly ten owned paths; SSH signature verified against the configured
public signing key. Local only, with unrelated index entries preserved.


- [x] Forward HookCustody through the original live owner under its current durable writer fence, including terminal retained custody.
- [x] Refuse final idle close while original Hook custody remains; preserve Closing/live route and original cleanup/retry semantics.
- [x] Qualify genuine deferred custody, native unresolved/resolved custody, ordinary active cancellation, finite Jobs, independent uncertainty gates and affected feature cuts.
- [x] Gate the private Session binding helper with its sole JSONL caller, resolving the concrete durable-only strict warning without a suppression.

### `f1ad21c2a40a92c1592bc27ae939f2bc73eedb3c` — checked native State declarations and owner handles (signed)

Exact parent `044d82d575064e0e5b6a45b24578a2cf0a6a69f7`. The authorized commit
contains exactly thirteen owned paths; SSH signature and path scope verified.
Local only, with unrelated index entries preserved.

- [x] Publish immutable State declarations and `NativeStateKey<T>` owner keys through the original ExtensionRegistry root and NativeDefinition custody; preserve future value-key/snapshot semantics.
- [x] Resolve exact State registration and expected native contract through coherent host preparation, retaining the original application owner Arc without accessing values; keep component contract and stored schema versions distinct.
- [x] Qualify atomic/aborted publication, exact identity/type/semantic mismatch, required resolution, unchanged dependencies and conservative registered-handle withdrawal. Concrete value/CAS/migration and physical retirement remain open.

### `c36009d031015c3aa643f92ebe0982fe274a0149` — selected native auxiliary Prompt inheritance (signed)

Exact parent `f1ad21c2a40a92c1592bc27ae939f2bc73eedb3c`. The authorized commit
contains exactly ten owned paths; SSH signature and path scope verified.
Local only, with unrelated index entries preserved.

- [x] Capture only the original Agent's selected Hook suffix for side/title Prompt projection after original auxiliary intent; preserve fixed Prompt execution once and independent defaults.
- [x] Preserve original input identity, bounded immutable-context projection, source/provider/native authority, cancellation and factual settlement through existing owners.
- [x] Qualify projected input, private-context refusal and paused Prompt custody in the existing native auxiliary scenario; nine focused tests, strict libraries, default/minimal CLI and scoped formatting pass.

### `d0b1fd5a25843b7bf2970bdd6652c7adb06f912e` — typed native instruction projection (signed)

Exact parent `c36009d031015c3aa643f92ebe0982fe274a0149`. The authorized commit
contains exactly ten owned paths; SSH signature and path scope verified.
Local only, with unrelated index entries preserved.

- [x] Expose borrowed prompt/provenance input and bounded ordered instruction prefixes through a typed native program; preserve accepted context structurally.
- [x] Adapt the program through the original Prompt dispatcher, exact Hook registry/snapshot and native activation path, without a new Context registry or authority route.
- [x] Qualify contribution/residual bounds, empty/non-Prompt behavior and original deadline; independently authored R1/R2 programs preserve inert preparation, provider projection and durable history.

### `ac016eb867112b4249c229fafc6a59b581e552b6` — exact pending-context admission (signed)

Exact parent `d0b1fd5a25843b7bf2970bdd6652c7adb06f912e`. The authorized commit
contains exactly fifteen owned paths; SSH signature and path scope verified.
Local only, with unrelated index entries preserved.

- [x] Retain an explicit owner-issued pending-context capture, including empty, across awaited Prompt work; preserve legacy uncaptured journals and serialized TurnStart.
- [x] Reauthorize and compare the full ordered set in original Store admission before prompt insertion, then consume that same set; forward the contract through BudgetJournal.
- [x] Qualify real add/discard/empty-set races, deliberate retry, once-only consumption and current source revocation in the existing ContextFlow fixture.
- [x] Complete retained owner/legacy/wrapper checks and strict/build validation: 39 distinct focused tests, strict affected libraries, default/minimal CLI and all eight-file formatting pass.

### `dc7dce8db1887997fd617de75c443ce0fdb3124f` — durable original prompt-context order (signed)

Exact parent `ac016eb867112b4249c229fafc6a59b581e552b6`. The authorized commit
contains exactly sixteen owned paths; SSH signature and path scope verified.
Local only, with unrelated index entries preserved.

- [x] Record bounded immutable original order, repeated artifact occurrences and explicit empty through existing ContextFlow admission; retain membership provenance and legacy unknown order.
- [x] Preserve exact evidence through versioned archive remapping and signed Workspace replication, refusing incompatible existing evidence in the original transaction.
- [x] Complete migration, original provider/reopen/archive/replica and retained owner validation: 51 distinct tests, strict Store, default/minimal CLI and eight-file formatting pass; exact commands and initial replica failures below.

### `5ee840e123c73789c845aba665c86ca2ce4c80ba` — executable native Context ordering (signed)

Exact parent `dc7dce8db1887997fd617de75c443ce0fdb3124f`. The authorized commit
contains exactly fourteen owned paths; SSH signature and path scope verified.
Local only, with unrelated index entries preserved.

- [x] Expose fixed native ContextProgram with borrowed authorized input and bounded complete attachment permutation; retain original block contents and provenance.
- [x] Apply selected order before original Prompt, carry capture/projection into original Store admission, and forward through BudgetJournal; retain current authority and legacy refusal/delegation.
- [x] Complete 45 focused core/Store/legacy/wrapper/native-harness tests, strict core/Store feature checks and default/minimal CLI builds; exact results and limits are in the dated checkpoint below.

### `51ce053729da8b50e1f6f09a9dd0e90f88f7df95` — explicit Context selection/discard (signed)

Exact parent `5ee840e123c73789c845aba665c86ca2ce4c80ba`. The authorized commit
contains exactly thirteen owned paths; SSH signature and path scope verified.
Local only, with unrelated index entries preserved.

- [x] Add bounded explicit selected/discarded attachment partitions; preserve complete-order API compatibility and validate the full partition before moving original blocks.
- [x] Reauthorize/compare the original full capture before atomic selected consumption and explicit pending discard through original Store state/audit owners; retain selected-only evidence.
- [x] Complete 41 focused core/ContextFlow/native-harness tests, three strict core/Store feature cuts and default/minimal CLI builds; exact results and corrected compile/fixture failures are recorded in the dated checkpoint below.

### `1a6063bfa57fb7ba786e6b29b0c893e471ce9d0c` — exact native Context prefixes (signed)

Exact parent `51ce053729da8b50e1f6f09a9dd0e90f88f7df95`. The authorized commit
contains exactly eighteen owned paths; SSH signature and path scope verified.
Local only, with unrelated index entries preserved.

- [x] Add bounded exact UTF-8 prefix requests for selected occurrences; validate the full partition and all bounds before movement/truncation, preserving original identity and provenance.
- [x] Record/read canonical per-occurrence bounds under original immutable Store evidence with normal schema 70 migration; retain full-set capture/current authority and legacy full rows.
- [x] Preserve exact prefix evidence through archive v4 and signed replica v5 while retaining legacy full-text representations and original collision/recovery owners.
- [x] Complete 57 distinct core/migration/ContextFlow/replica/identity/native-recovery tests, three strict core/Store feature cuts and default/minimal CLI builds; exact results and the corrected fixture compile error are recorded below.

### `ba2caacaf780c252dd297707d017601aacafbe85` — checked native Context registration and live selection (signed)

Exact parent `1a6063bfa57fb7ba786e6b29b0c893e471ce9d0c`. The authorized commit
contains exactly eighteen owned paths; SSH signature and path scope verified.
Local only, with unrelated index entries preserved.

- [x] Publish typed Context definitions through the original atomic registry and retain exact checked snapshot/native custody.
- [x] Install the selected Context on the original Agent and replace it through existing prepared activation, preserving unchanged handles/dependencies, CAS/replay and current authority.
- [x] Qualify 46 distinct focused core/ContextFlow/native/driver tests, five strict core/host cuts, CLI/kernel builds and dependency cuts; exact results and fixture-only corrections are recorded below.

### `bfcb44277c048c33077f0996fe457eb2cdfead7d` — exact admitted Context across later authority segments (signed)

Exact parent `ba2caacaf780c252dd297707d017601aacafbe85`. The authorized commit
contains exactly thirteen owned paths; SSH signature and path scope verified.
Local only, with unrelated index entries preserved.

- [x] Retain original selected blocks across provider-authority rebuilds without another pending read or Context callback; preserve current Prompt Hooks and authority gates.
- [x] Distinguish original pending preparation from exact admitted Run context in Store, retaining auxiliary and explicit pending source/account checks.
- [x] Complete 38 distinct participant/revocation, ContextFlow and native activation/auxiliary tests, strict core/Store cuts and CLI builds; exact results and corrected failures are recorded below.

### `8e8afc447f08fca3fd04a7fe2d8cd37d2e1a7637` — native loop scheduling Strategy (signed)

Exact parent `bfcb44277c048c33077f0996fe457eb2cdfead7d`. The authorized commit
contains exactly nineteen owned paths; SSH signature and path scope verified.
Local only, with unrelated index entries preserved.

- [x] Publish immutable validated ToolParallelism through exact native Strategy keys in the original ExtensionRegistry; retain original publication/custody/withdrawal owners.
- [x] Resolve declared Strategy roots from coherent native snapshots and stage original ToolPolicyLifecycle validation before binding CAS; rejected/dropped preparation remains inert.
- [x] Activate through the original Agent and adopted driver, preserving unchanged Arc/custody/dependencies, fixed host Hooks, grants, current authority, replay and self-MCP busy refusal.
- [x] Qualify 27 distinct registry/read-wave/native/driver tests, five strict core/host cuts, default/minimal CLI, kernel alloc and exact dependency checks; commands and corrected fixture failures follow below.

### `d3cc03a42a24c44316e7c0451acb62d376182cb5` — checked native Toolset selection (signed)

Exact parent `8e8afc447f08fca3fd04a7fe2d8cd37d2e1a7637`; author time
**2026-11-30 00:30:22 +08:00**. Exactly nineteen owned paths and SSH signature
verified; unrelated index entries preserved. Local only, no fetch or push.

- [x] Capture cached exact registrations and weak original authority from the original ToolRegistry, with no Tool callback, grant snapshot or parallel catalog.
- [x] Stage original-owner/registration validation before binding CAS; preserve unchanged Arc/custody/dependencies and use existing native/shared/attached/MCP activation.
- [x] Intersect model declarations with current authority and refuse complete undeclared provider batches before Tool validation/Hooks/intents/effects.
- [x] Qualify 39 distinct core/wave/host/driver/participant tests, five strict core/host cuts, CLI/kernel/dependency checks and formatting; exact results and the test-only dependency correction are recorded below.

### `d9ee39dd8ce0b320247452573a79fc2403fa9b2d` — same-account native Route selection (signed)

Exact parent `d3cc03a42a24c44316e7c0451acb62d376182cb5`; author time
**2026-11-30 01:27:38 +08:00**. Exactly seventeen owned paths and SSH signature
verified; unrelated index entries preserved. Local only, no fetch or push.

- [x] Stage an already-authorized model from the exact original account/provider, validating both leases and existing AgentOptions before binding CAS without grants or provider calls.
- [x] Resolve exact declared Route refs and retain unchanged selection/custody/dependencies through native/shared/attached/MCP activation.
- [x] Align effective Agent identity/prompt and per-Turn original-driver selection; preserve participant Input captures and original custody/current-authority checks.
- [x] Qualify 33 distinct original account/native/driver/participant/Store tests, five strict core/host feature cuts, CLI/kernel/dependency checks and formatting; exact results and fixture corrections follow below.

### `09e28578038ca82dde1eab6493f304fdb2388fdb` — per-invocation typed Tool declaration evidence (signed)

Exact parent `d9ee39dd8ce0b320247452573a79fc2403fa9b2d`; author time
**2026-11-30 02:08:33 +08:00**. Exactly27 validated owned paths and SSH signature
verified; unrelated index entries preserved opaque. Local only, no fetch or push.

- [x] Capture bounded canonical evidence from the actual ordered ToolSpec vector, preserving legacy unknown versus explicit empty and current Tool authority.
- [x] Retain immutable evidence through original admission, paid intent, factual settlement, recovery and readback.
- [x] Gate evidence-bearing Store/JSONL/archive/portable/replica formats against older readers that cannot preserve it; preserve legacy bytes when absent.
- [x] Qualify 63 distinct focused execution/current-authority/recovery/format/adapter tests, strict feature/dependency boundaries and formatting; actual results are recorded below.

### `e5c25ddee14d43f6e86a03859944221e30165495` — scoped native Prompt Tool inspection (signed)

Exact parent `09e28578038ca82dde1eab6493f304fdb2388fdb`; author time
**2026-11-30 02:41:47 +08:00**. Exactly 21 validated owned paths and SSH signature
verified; unrelated index entries preserved opaque. Local only, no fetch or push.

- [x] Expose a borrowed read-only Tool view only to a Hook with an exact host-supplied original Tool scope; keep other contexts explicitly unavailable.
- [x] Reuse cached registrations and original ToolPolicy/Envelope checks for registered/callable/prospective-visible reads, preserving final post-Hook provider preparation.
- [x] Qualify 13 distinct native scope/Hook/Toolset/activation/driver/participant tests, strict feature/dependency cuts and 14-file formatting; exact results follow below.

### `08970703e95431b8c262431ffa5d11589de02976` — typed instruction Tool inspection (signed)

Exact parent `e5c25ddee14d43f6e86a03859944221e30165495`; author time
**2026-11-30 03:11:26 +08:00**. Exactly 10 validated owned paths and SSH signature
verified; unrelated staging preserved opaque. Local only, no fetch or push.

- [x] Forward optional exact Tool scopes through InstructionProgram/InstructionHook, preserving default absence and original owner checks without another input API.
- [x] Qualify actual bounded provider instructions across A→B→revoked-empty and native R1/R2/empty/rollback/restart; preserve original accepted history, evidence and effects.
- [x] Pass nine focused tests, strict feature/dependency checks and three-file formatting; exact results follow below.

### `cf510a25f01dc11dc2587a932a051582eb5b7e4e` — native Prompt Tool visibility restriction (signed)

Exact parent `08970703e95431b8c262431ffa5d11589de02976`; author time
**2026-11-30 03:39:00 +08:00**. All 21 owned hashes matched the prior 17-test
checkpoint; exact tree, SSH signature and expected-parent publication verified.
Unrelated staging stayed opaque. Local only, no fetch or push.

- [x] Add a distinct original-owner visibility capability and scoped monotone restriction through existing Prompt preparation.
- [x] Preserve original grants, outside-scope Tools, fixed-first restrictions, current authority and final declaration evidence; keep instruction programs read-only.
- [x] Qualify actual hide/restore/revoke behavior, no-effect denial and independent stale-capability restart refusal; pass 17 distinct focused tests, strict cuts and 14-file formatting.

### `9477781d702d843212f96758ccfbcc6ca8508109` — scoped native Tool callback inspection (signed)

Exact parent `cf510a25f01dc11dc2587a932a051582eb5b7e4e`; author time
**2026-11-30 04:12:27 +08:00**. All 13 owned hashes matched the prior 19-test
checkpoint; exact tree, SSH signature and expected-parent publication verified.
Unrelated staging stayed opaque. Local only, no fetch or push.

- [x] Extend explicit read-only inspection to original ToolCall/ToolResult using actual originating invocation declarations and current authority.
- [x] Keep mutation Prompt-only and never probe its getter at Tool callbacks; retain original whole-batch fences, factual receipts and final publication checks.
- [x] Qualify companion-policy refusal, serial/parallel redaction, budget refusal and awaited revocation; pass 19 distinct focused tests, strict cuts and six-file formatting.

### `3486a5affa91b9c6a8b657d1aee9619b68c76faf` — scoped ContextProgram Tool inspection (signed)

Exact parent `9477781d702d843212f96758ccfbcc6ca8508109`; author time
**2026-11-30 04:42:29 +08:00**. All 12 owned hashes matched the prior 12-test
checkpoint; exact tree, SSH signature and expected-parent publication verified.
Unrelated staging stayed opaque. Local only, no fetch or push.

- [x] Supply optional read-only Tool inspection to existing ContextInput under explicit original scope.
- [x] Validate fixed, selected and retained Context before publication and callback entry; preserve original prospective/current-authority and capture/admission boundaries.
- [x] Qualify the metadata-driven recipe, exact prefix evidence, independently stale restart scope and original Store authority; pass 12 distinct tests and strict feature/dependency checks.

### `90c3ff9d23487b6e24e41f96de637799d7bf969b` — finite Job payload-read lifetime (signed)

Exact parent `3486a5affa91b9c6a8b657d1aee9619b68c76faf`; author time
**2026-11-30 08:36:00 +08:00**. All ten owned hashes matched the prior twelve-test
checkpoint; exact tree, SSH signature and expected-parent publication verified.
Unrelated staging stayed opaque. Local only, no fetch or push.

- [x] Retain exact original runtime generation/host/Job and peer binding through canonical finite jobs_read and optional Process status tails.
- [x] Recheck original scope/owner/cancellation, live Actor, producer proof and peer binding; preserve budgets, delivery credit and post-close inspection.
- [x] Demonstrate old-code failures and corrected scope-round-trip/cancellation/regrant refusal without disclosure or ACK proof; twelve focused tests and strict checks passed.

### `9db1145abcce328c48c7ade1f1046509d3d39a13` — typed finite Job read (signed)

Exact parent `90c3ff9d23487b6e24e41f96de637799d7bf969b`; author time
**2026-11-30 09:56:43 +08:00**. All eleven owned hashes matched the prior sixteen-
test checkpoint; exact tree, SSH signature and expected-parent publication
verified. Unrelated staging stayed opaque. Local only, no fetch or push.

- [x] Expose FiniteJobRead and JobRuntime::read_finite with existing result/budget types and original current authority.
- [x] Share original finite rendering/waits/delivery accounting with JobsTool while preserving pre-router host capture and Agent-history routing.
- [x] Qualify a public native consumer through actual Agent admission/ToolStarted, bounded credit, typed bounds and independent peer grants; sixteen focused tests and strict checks passed.

### `99047726b5d48bb209a5922ec57512357d93e86a` — typed unified Jobs List (signed)

- [x] Original finite/Agent listing — all nine source hashes and the previous 16-path checkpoint matched on entry; five native pagination tests rerun. Parent `05ac5f3ef4749d6ac5bd21e5bc79b1110077b92b`.

### `75a33c9`–`b375ea9` — typed Subscribe and work-tree listing (signed)

- [x] `75a33c9` — retain the caller’s original Actor/Envelope evidence across a peer read.
- [x] `3037cd9` — bind finite kind at admission and share metadata-only status and page types.
- [x] `0708a9c` — page original Store publications at one cut; prove delegation, Turn disclosure and all relevant ancestor Views.
- [x] `c8525f5` — share finite Subscribe Control, replay and factual receipts between native and wire callers.
- [x] `5d7b249` — traverse exposed work on original finite hosts; authenticate scope-specific continuations.
- [x] `b375ea9` — route observations through registered Services and fence replacement; exercise journaled native/wire traversal.

## Uncommitted

### Current Jobs follow-ups

- See [Agent-root tree listing](#agent-root-tree-listing) for executed qualification, remaining direct-child authority fences and the separate Turn timeline. Earlier slice descriptions below are dated.

### Typed finite Through-ACK and Finish

- [x] Expose FiniteJobAckThrough and share native/wire Through-ACK through the original Job owner and exact Control grant.
- [x] Fence original namespace/owner/cancellation through commit; preserve logical ACK facts after cleanup or projection failures.
- [x] Qualify actual native Control admission/reconciliation, namespace/cancellation/regrant, factual post-ACK outcomes and original proof/journal/Finish regressions; thirteen distinct tests and strict feature/dependency checks passed.
- [x] Expose typed Finish and share its native/wire owner operation; preserve all-target/known-terminal/writer checks, transition fences, partial physical cleanup facts and original replay. The latest twenty-three-test checkpoint includes seven new Finish scenarios and original ACK/read/Control regressions.
- [ ] Complete generic Tool invocation, callback lifetime, causal limits and wider roles; independent auxiliary selection, admitted overlap, retirement and HP-1–3 remain open.

### Plan and coordination

- [ ] Reconcile implementation ownership and accepted work with the coordinator's DL-200 queue.

### HP-1 — Host and public contracts

See [FOUNDATIONS](FOUNDATIONS.md).

- [ ] Establish all declared public facet request/result/schema contracts, canonical references and capability/version rules.
- [ ] Implement shared CallContext, original mutation/receipt/error semantics, budgets, cancellation and owner-local observation.
- [ ] Extract a real create/send/inspect/cancel path and baseline typed embedded/attached operations through existing owners.
- [ ] Adapt the existing caller and protocol compatibility edges without duplicate admission/runtime ownership; preserve feature cuts.

### HP-2 — Composition and component contracts

- [ ] Implement normalized immutable composition, exact references, metadata prepare/get/fork/diff and native/wire preparation.
- [ ] Establish typed registration/host-port contracts for every planned component family using existing R6 roles and original owners.
- [ ] Define state, provenance, budget, lifecycle and version behavior, including evaluation/report/promotion and optional inference boundaries.
- [ ] Add minimal composition/binding/receipt persistence with honest legacy provenance; component-specific engine tables come with their implementations.
- [ ] Run the default and one independently authored native revision on new instances against the frozen installed set.

### HP-3 — Live runtime and integrated foundation

- [ ] Complete atomic registry publication, expected-binding CAS and next-eligible-admission pinning.
- [ ] Preserve tool/hook/continuation custody, current revocation, compatible state, retirement and original-owner recovery.
- [ ] Deliver the real common path through embedded Rust, attached Rust and minimal MCP: discover/create/send/observe/cancel/prepare/inspect/activate.
- [ ] Prove independent public component authoring without root-private imports, and accurate absence of optional engines.
- [ ] Close the foundation gate using compiled declared contracts plus V1/V2/V7 and the existing native composition scenario.

### Independent component work

HP-4/5/6/7/9 can proceed independently after the foundation. HP-8 requires HP-7.
A particular dynamic evaluator, environment or provider may add an explicit narrow
capability dependency; no lane depends on another merely because of phase numbering.

### HP-4 — Client and transport expansion

See [AUTHORING](AUTHORING.md).

- [x] Portable finite send through the original stdin endpoint. See the [finite Jobs checkpoint](#6-december-2026--portable-finite-jobs) and [executed workflows](#tests-and-verification).
- [x] Portable finite ACK through the original output manager. See the [finite Jobs checkpoint](#6-december-2026--portable-finite-jobs) and [executed workflows](#tests-and-verification).
- [x] Read arbitrary finite output through the binary profile on `jobs.read`. See the [SDK workflow](../../docs/SDK.md#read-binary-output) and [executed workflows](#tests-and-verification).
- [x] Ship the [runnable attached Rust finite-output consumer](../../../examples/sdk-client/README.md#copy-a-finite-output-stream) with bounded paging, restart and original ACK recovery. See the [executed workflow](#tests-and-verification).
- [x] Qualify the [Linux same-user attachment](../../docs/LOCAL-PROTOCOL.md#finite-jobs-over-the-same-user-socket) from direct Rust and the stock CLI to the existing owner and original JobManager.
- [x] Attach stock MCP Inspect to the running Linux owner for authorized finite reads and original receipt lookups. [Usage and tool discovery](../../../crates/aw-mcp/README.md#inspect-a-running-linux-owner-over-stdio)
- [x] Qualify explicit attached MCP Work for credited output delivery and keyed ACK recovery across MCP and Rust through the original consumer and Store. [Consumer example](../../../examples/sdk-client/README.md#copy-a-finite-output-stream)
- [x] Qualify finite cancellation and interactive stdin on the running Linux owner for attached Rust and MCP Work. Save and recover each original operation key and observe settlement through `jobs.get`.
- [x] Replay an existing authorized `fs.watch` subject through `events.read` on the running Linux owner. The [SQLite consumer](../../../examples/sdk-client/examples/durable_changes.rs) resumes after disconnect from its committed checkpoint. Attached MCP Inspect can read the same immutable facts from that checkpoint. [Stock workflow](../../../examples/sdk-client/test_owner_changes.py)
- [x] Register a directory change watch under an exact existing Turn from Rust and selected MCP Work. Recover the original Job and starting checkpoint after a lost reply and replay through the [stock workflow](../../../examples/sdk-client/test_owner_changes.py).
- [x] Inspect and retire a registered standing directory watch through the original owner using conditional `jobs.get` and keyed `jobs.cancel`. Rust and MCP can recover the receipt and replay retained changes after settlement. [Consumer workflow](../../../examples/sdk-client/test_owner_changes.py)
- [x] Deliver future changes from a selected watch to the bound Agent with keyed `events.subscribe`, including one-shot, withdrawal, original receipt recovery and checkpoint catch-up. [Stock workflow](../../../examples/sdk-client/test_owner_changes.py)
- [x] Register a non-waking `alarm` on an existing Turn through the running Linux owner, recover the original registration after reply loss and observe the deadline through conditional `jobs.get`. [Stock Rust and MCP workflow](../../../examples/sdk-client/test_owner_alarm.py)
- [x] Cancel a selected alarm through the original Linux owner from attached Rust and MCP Work. Recover the keyed receipt after reply loss and observe settlement through conditional `jobs.get`. [Stock workflow](../../../examples/sdk-client/test_owner_alarm.py)
- [x] Observe an existing Turn of the bound Agent from attached Rust and selected MCP Inspect, including its running and completed states, reconnect, current disclosure authority and Session replacement. [Stock workflow](../../../examples/sdk-client/test_owner_turn.py)
- [x] Qualify keyed cancellation of the original running foreground Turn across Rust and MCP Work. A delayed request for its predecessor leaves the successor running. [Workflow](../../../examples/sdk-client/test_owner_turn.py)
- [x] Discover and pin the bound Agent’s journaled active Turn from Rust and selected MCP on the running Linux owner. See the [consumer workflow](../../../examples/sdk-client/README.md#discover-the-active-turn).
- [x] Find Turns that settled during a disconnect through the bound Agent's `jobs.list` history page and the existing [Store timeline](TURN_TIMELINE.md#implemented-complete-order-at-a-fresh-cut). The typed finite children call and its wire payload retain their existing shape.
- [x] Qualify exact native admission of a keyed direct send under the bound Agent’s original Actor Service and execution permit. Recover its settled Input and Turn from the same Session. [Run recovery](../../../examples/sdk-client/README.md#recover-a-direct-send)
- [x] Submit from Rust and selected MCP Work to the foreground Agent, return the durable Input receipt during provider work, arbitrate web prompts, recover a lost socket reply and observe the original Turn. [Stock workflow](../../../examples/sdk-client/test_owner_resume_run.py)
- [x] `8e59782` — Qualify the optional MCP Tasks profile on the running owner. The client recovers the same handle across reconnect and a same-Session cold reopen. Cancellation requires the original Input and exact Turn. [Stock workflow](../../../examples/sdk-client/test_owner_resume_run.py)
- [x] `c7207bd` — Create a private, taskless child on the running Linux owner through explicitly selected socket Control and MCP Work. Recover its original publication by parent origin and creation key after reply loss. The binding retains its child workers through disconnect and joins them on Session replacement or owner shutdown. [Runnable consumer](../../../examples/sdk-client/README.md#create-and-recover-a-private-child)
- [x] `ee5ceec` — Create a private child with an optional initial Input under the selected owner and Work writes. Recover its publication and initial Input by creation key. A separate read selection resolves that Input’s settled Turn under current child and result authority on Rust and MCP. [Stock consumer](../../../examples/sdk-client/README.md#recover-a-childs-initial-turn)
- [x] `b5aa2c3` — Run the native parent’s funded `agent` constructor with an explicitly prepared first revision. Preserve the selected account and the original allocation through child dispatch. Replay the constructor against its first admitted Turn, including during a same-text successor. [Stock consumer](../../../examples/sdk-client/README.md#select-a-harness-for-an-owner-funded-child)
- [x] `6e04a10` — Qualify ordinary sibling Inputs across a real workspace write, a graceful owner shutdown and explicit same-key recovery. Keep the creation wake and its Turn receipt tied to the original pending task. [Stock consumer](../../../examples/sdk-client/README.md#recover-siblings-sharing-a-tool-root)
- [x] `8214828` — Prepare a private harness on the running owner and select its exact revision for a private child. Recover the preparation and creation under separate keys and read the first Turn's admitted revision. [Attached Rust and MCP workflow](../../../examples/sdk-client/README.md#select-a-prepared-harness-for-a-private-child)
- [x] `7032a9b` — Send a separately keyed follow-up Input to the published private child on its live worker. Recover the send receipt at the original parent and observe its settled Turn through an explicitly selected Rust or MCP connection. [Stock consumer](../../../examples/sdk-client/README.md#send-a-follow-up-to-the-same-child)
- [x] `6e99b09` — Read and compare two exact private harness revisions on the running owner. Select the reviewed revision for a child and recover its definition and admitted digest after reconnect. [Stock reviewer](../../../examples/sdk-client/README.md#select-a-prepared-harness-for-a-private-child)
- [x] `cfcf174` — Rediscover the bound parent’s private revisions by digest through attached Rust and MCP Harness. Resume a page after reconnect or a same-Session restart with writes disabled. [Stock workflow](../../../examples/sdk-client/README.md#select-a-prepared-harness-for-a-private-child)
- [x] `2acfd4d` — Activate a compatible replacement revision between Turns on the selected private child’s idle worker. Use the original parent and creation key to select the child. Recover the binding receipt by activation key after reply loss. The two admitted Turns retain their own revisions. [Stock Rust and MCP workflow](../../../examples/sdk-client/README.md#change-the-same-child-between-turns)
- [x] `b1a0e9d` — Read a published private child’s current Agent snapshot by parent and creation key on attached Rust and MCP Inspect. A taskless child can expose its selected binding before the first Input. Conditional reads recheck disclosure, including after reconnection. [Runnable consumer](../../../examples/sdk-client/README.md#observe-a-private-child-agent)
- [x] `d166613` — Observe a private child’s running Turn by its creation key and, for a follow-up, its original send key. The journal records the queued Input when it admits the Run. Rust and MCP Inspect can follow that exact Turn through settlement under current source access. [Stock consumer](../../../examples/sdk-client/test_owner_resume_run.py)
- [x] `aedb14f` — Cancel the initial or follow-up Turn of a private child through its original Actor on attached Rust and selected MCP Work. Recover the cancellation receipt at the parent after reply loss. Replaying it during a later Turn leaves that Turn running. [Stock consumer](../../../examples/sdk-client/README.md#cancel-one-private-child-turn)
- [x] `d4756b8` — Page one published private child’s visible Turn refs by parent and creation key on attached Rust and MCP Inspect. Resume the same listing after disconnect through the original Store pager and live child registration. [Stock consumer](../../../examples/sdk-client/README.md#page-a-private-childs-turn-history)
- [x] `b9484e2` — Process a bounded number of parent or private-child Turn-history pages on attached Rust. Save the continuation with the application’s processed refs and resume after reconnect using the same `jobs.list`. [SDK and checkpoint semantics](../../docs/SDK.md#process-a-bounded-number-of-turn-history-pages)
- [ ] Improve attached/native client ergonomics and expand qualified export profiles over established operations.
- [ ] Add selected transport/authentication/Tasks capabilities with the same receipt, observation and cancellation behavior.
- [ ] Ship examples for each supported expansion; keep lightweight clients and kernel dependency cuts intact.

### HP-5 — Richer context and strategy implementations

- [ ] Implement useful projections and context recipes through established provenance, ordering and budget contracts.
  - [x] Explain each occurrence in the native pinned-context recipe during its actual selection pass. The consumer checks its decisions against fixture delivery and the settled Turn's authorized evidence. [SDK recipe](../../docs/SDK.md#explain-which-one-shot-attachments-a-turn-used)
  - [x] Let the application retain literal UTF-8 prefixes of pinned notes under its body budget. Repeated occurrences can retain different lengths and keep the original evidence refs. [Native comparison](../../../examples/sdk-context/examples/recent_pinned.rs)
- [ ] Exercise application-authored plan/work/review and delegation through the ordinary Agent and pipeline interfaces.
  - [x] Run a caller-configured planner and reviewer through the same child constructor. Recover the admitted revision and funded result in Rust and MCP. [Stock consumer](../../../examples/sdk-client/README.md#select-a-harness-for-an-owner-funded-child)
  - [x] `d991fad` — Retire production planner, team-template orchestration, joined-result review and paid policy guardian execution. The earlier specialist join and human approval checks remain recorded at signed `444ce3f` and `242db12`.
  - [x] `fe85c51` — Qualified a private child's native filesystem readers, empty Toolset and original host tools across Turn changes, lost replies and cold reopen.
  - [x] `f416198` — Express that choice as an optional list of model tool names in the definition. The application owns collections such as “read-only”. The same Toolset can run with any subset allowed by the host, with zero tools, or with its original declarations. Read existing pinned policies and receipts. [Rust and MCP consumer](../../../examples/sdk-client/README.md#choose-the-childs-tools)
  - [x] `9a1f663` — Select one owner-offered registered Skill by name when deriving a private child's revision. The owner resolves its local file at startup. The published revision captures the instruction text. Rust and MCP recover the same receipt after withdrawal. [Stock consumer](../../../examples/sdk-client/README.md#select-a-registered-skill-for-one-child)
  - [x] Select an external MCP tool through the ordinary `tools` list. The Linux owner binds its explicit server grants to one child creation key. A sibling can use the same revision with its own grants. [Stock workflow](../../../examples/sdk-client/README.md#give-one-child-an-external-mcp-tool)
  - [x] `1ba0464` — Recover an application-owned handoff from one private child's settled Turn to another child's keyed Input. The application saves its decision before submission and uses the existing parent receipt and child Turn readers after reply loss. [Stock workflow](../../../examples/sdk-client/README.md#recover-a-handoff-between-two-children)
  - [x] Resume the same handoff after the parent owner also restarts. Replay the saved taskless creation on the write-enabled reopen and recover settled work on a read-only reopen.
  - [x] Inspect an accepted follow-up that survives owner shutdown before Turn admission. A separately planned reviewer Input wakes the restored worker. Recover each ordered Turn with its own send key. [Stock workflow](../../../examples/sdk-client/README.md#recover-a-handoff-between-two-children)
  - [x] On the restored private child, explicitly drive one accepted follow-up by its original creation key, send key and request. Attached Rust and MCP use the original worker, queue ordering and send receipt. [Stock workflow](../../../examples/sdk-client/README.md#recover-a-handoff-between-two-children)
  - [x] Bind the application's saved review decision to the destination snapshot. The owner checks the Agent revision at submission and the coordinator checks the original Turn’s admitted binding before releasing its result. [Stock workflow](../../../examples/sdk-client/README.md#recover-a-handoff-between-two-children)
  - [x] Preserve a complete settled answer across the different text and byte bounds for a direct send and a child’s initial task. The application checkpoints the exact destination text or refuses an oversized handoff before submission. [Stock coordinator](../../../examples/sdk-client/test_owner_join.py)
  - [x] Create the destination with a settled child’s answer as its initial task. Recover the pending Input by replaying the saved creation after owner shutdown. [Stock sibling workflow](../../../examples/sdk-client/README.md#recover-siblings-sharing-a-tool-root)
- [ ] Demonstrate compatible state coexistence and original cancellation; add a deeper round policy only for a concrete unmet consumer.

### HP-6 — Dynamic Process runtime and TS/JS authoring

- [x] [Integrated TS review package](../../../examples/process-extension-ts/README.md#run-one-installed-review-package):
  Tool, veto, View, typed State and Handler through one real ABI 3 peer.
  Timeout after commit and exact-offer recovery passed.
- [x] [Native live reload](../../docs/SDK.md#reload-a-configured-live-abi-3-package):
  change explicitly pinned implementations under the same contracts.
  The review host refuses bound Tools, retained selections, active Handlers
  and incompatible State. Fresh grants, stale handles and receipt retention
  checked across two Turns.
- [x] [Original Actor drain](../../docs/SDK.md#fence-a-package-used-by-one-durable-actor):
  the configured single-Actor path also checks parked native continuations,
  detached Jobs and layout workers before launch and through publication.
- [x] [Configured local withdrawal](../../docs/SDK.md#withdraw-a-configured-live-abi-3-package):
  remove one live offer atomically, retaining durable values and receipts.
  Reject stale Tool epochs across reinstall.
- [x] [Shared local package](../../docs/SDK.md#fence-a-package-shared-by-durable-actors):
  both original Services on one Store fenced reload and withdrawal in
  either drain order. A reservation during describe blocked publication.
  Known native pins block candidate launch. After shared loss, a detached
  Job and a weak Action pin each blocked exact restart without replay.
  Guarded restart and reload now retain the original Services in place;
  fresh reservations blocked maintenance of the successor.
  [Checks and limits](../harness-trial-foundations-2026-12-20/TODO.md#tests-and-verification).
  No automatic discovery, remote operation keys or foreign compatibility.
- [ ] Implement the established successor ABI/ctx contracts and existing ABI-2 compatibility in the original Process owner.
- [ ] Adapt the sealed dynamic subset into the existing atomic registry with configured reload/withdraw and native-only exclusions.
- [ ] Qualify bounded calls, poison, drain and recovery using a real process; ship the TS/JS example and SDK.

### HP-7 — Experiment implementation

See [LEARNING_AND_DELIVERY](LEARNING_AND_DELIVERY.md).

- [ ] Implement comparison/scoring/report operations over foundation-defined contracts and original Agents/Jobs/pipelines.
- [ ] Isolate mutable trial state, share budgets and preserve full coverage plus honest incomplete usage.
- [ ] Add bounded experiment projections and minimal component-owned storage; recover/cancel through original execution custody.

### HP-8 — Bounded improvement

- [ ] Implement an ordinary controller with explicit edit space, stopping rules and total budget using HP-7.
- [ ] Apply independent evaluator/case-set/promotion policy through the foundation's activation validation boundary.
- [ ] Keep expensive validation outside the lock; recheck current fences at commit and support compatible future rollback.

### HP-9 — Richer inference integration

- [ ] Implement optional capability/exact-revision/continuation support over the foundation's Provider and reference contracts.
- [ ] Preserve actual target identity, uncertainty, usage and original receipt custody.
- [ ] Demonstrate staged AW/inference composition; qualify a live ZeroGravity endpoint only when available and authorized.

### HP-10 — Incremental migration and delivery

Owner priority refresh (2026-12-10): the remaining live harness is paused until Workspace views and DL-200 are addressed, after the completed Toolset/shared-runtime closeouts. See the [current execution order](../../docs/AW-LIVE-HARNESS-FULL-COMPREHENSIVE-HANDOFF-2026-12-10.md#10-current-implementation-order--workspace-views-first). Preserve the [Codex-style daily coding delivery plan](CODEX_PARITY.md), including unanswered required-question recovery, for resumption. Shared DL-200 prerequisites may advance through their existing owners; do not duplicate HP-6 and DL-200 Phase 5–6.

- [x] Recover an ambiguous submission in the Solid workspace by the original key and reopen its saved Session after switching Agents.
- [x] Bind Stop in the Conversation and Review composers to the observed run and owner instance. A stale click is refused across owner replacement even when the numeric run ID is reused.
- [x] Carry a validated static PNG and strict final JSON Schema through a stock memory-only Responses Turn, including a real Tool round and a typed result.
- [x] Steer one journaled browser Turn on an eligible private Linux owner. Recover the original Input and the accepted/applied steering receipts under current authority.
- [x] Queue a distinct browser follow-up on an eligible private Linux owner, disconnect and recover its exact subsequent Turn in the browser and over MCP.
- [x] Publish optional Agent questions during a private Linux web Turn. Restore them on browser reconnect and deliver a single free-text or suggested answer while independent work continues.
- [x] Hold the next decision of a live private web Turn for a required answer while a previously launched Process continues. Reconnect to the original question. Answer, skip, stop and expiry each recover their own terminal outcome. [Stock workflow](../../../examples/sdk-client/test_web_question.py)
- [x] Ask a tool-free side question on a live private web Turn and recover its reply on that owner while a foreground Process runs. Side attempts have separate journaled usage and the main transcript stays unchanged. [Stock workflow](../../../examples/sdk-client/test_web_side.py)
- [x] Approve one original native text write before it starts on a private Linux web owner. The [stock coding workflow](../../../examples/sdk-client/test_web_approval.py) repaired a failing test, declined a revert and recovered both decisions after restart. Five loopback provider requests.
- [x] Review the original and proposed text on the browser approval card. After the approved edit passes its repository test, open its Git Review and recover that snapshot by ID after another editor changes the file.
- [x] `d8a4cde` — Qualify explicit recovery of an accepted unstarted private text Input on the original native receipt/Turn anchor with fresh admission and exact retained client payload; reject changed identity and a second recovery attempt. [Executed workflow](CODEX_PARITY.md#explicit-recovery-of-an-unstarted-direct-text-input)
- [ ] Resume still-unanswered required work after owner loss under fresh authority; qualify remaining direct-prompt recovery profiles and browser/IDE recovery gestures.
- [x] Attach or paste media on the private browser Actor, recover its original Turn after a lost response, and download the same bytes after owner restart. [Stock check](../../../examples/sdk-client/test_web_attachments.py)
- [x] Pin a caller-selected final schema to the private Actor Input. Recover the original validated value or validation failure and all reported usage after owner restart through the browser and the attached Rust client. [Executed workflow](../../../examples/sdk-client/test_web_structured.py)
- [ ] Qualify image-only understanding on a live vision model.
- [x] `0f7dba0` — Qualify the stock Linux CLI’s isolated repository command, cancellation of its observed descendant and inspection after loss of the running owner. [Executed workflows and recovery limits](CODEX_PARITY.md#isolated-bash-cancellation-and-owner-loss-9-december-2026)
- [x] `38227a3` — Select a Bash sandbox on a private Linux Agent or standalone web owner. Recover the original result after restart and keep the pinned shell scoped to its owner. [Guest and private-child runs](CODEX_PARITY.md#isolated-bash-on-private-linux-owners-9-december-2026)
- [x] `3d455d2` — Review the exact Bash command before launch. On the private Linux web owner, one decision released one Process. Declining the next command ended the same Turn. A fresh owner recovered both decisions. [Executed workflow](CODEX_PARITY.md#review-a-bash-command-before-launch)
- [x] `ca438f5` — Submit and recover a strict replacement for one unsaved editor range through the stock native owner. Exercise the thin Node consumer with a versioned editor-port fixture. [Executed selection workflow](CODEX_PARITY.md#initial-ide-selection-review)
- [x] `74981fc` — Qualify the real VS Code extension host, exact diff preview and version-checked buffer edit. [Executed desktop workflow](CODEX_PARITY.md#real-ide-selection-review)
- [x] `1a72a15` — Review two unsaved ranges in distinct files on one original Turn, apply one versioned WorkspaceEdit, and refuse both changes when one document becomes stale. [Executed Node and desktop workflows](CODEX_PARITY.md#multi-file-ide-review)
- [x] `913acb0` — Implement and qualify the explicit Git handoff primitive preserving base, staged and working trees plus selected untracked files without rewriting the original. [Real Git workflow](CODEX_PARITY.md#reviewed-dirty-source-handoff-primitive)
- [x] `d1a674f` — Bind the existing Git Review set to the exact handoff delta and verify cold inspection using a serialized descriptor after dropping the live plan. [Real Git workflow](CODEX_PARITY.md#exact-review-and-cold-handoff-inspection)
- [x] `662de13` — Bind explicitly reviewed derivation to the existing Sandbox Prepared custody and cold inspection/publication path. [Native host workflow](CODEX_PARITY.md#owner-managed-reviewed-derivation)
- [x] `84b2e7f` — Qualify the stock offline CLI's exact reviewed preview, confirmation, stale refusal, materialization and original receipt replay. [Stock executable workflow](CODEX_PARITY.md#stock-cli-reviewed-derivation)
- [x] Expose and qualify the reviewed disk-state handoff in the real VS Code consumer, including dirty-buffer/stale refusal and original-key recovery. [Desktop workflow](CODEX_PARITY.md#real-ide-worktree-handoff)
- [x] `35de7ee` (shared SDK/CLI) — Observe an exact ordinary saved Input in the SDK, stock CLI and real editor; qualify live SSE, detach and exact-result recovery after owner restart. [Executed workflow](CODEX_PARITY.md#live-ide-message-observation)
- [x] Browse the exact saved ancestry without retargeting, and qualify original-Turn steering in the shared browser/native command path and real VS Code. [Executed workflow](CODEX_PARITY.md#read-only-ide-history-and-same-turn-steering)
- [x] Expose and qualify native/real-editor queued follow-ups and exact question decisions; native cold resume and original receipt recovery. [Executed workflows](CODEX_PARITY.md#ide-queued-follow-ups-and-question-decisions)
- [x] Expose the existing exact native tool approval decisions in the SDK/CLI and real editor; qualify write repair, decline, stale conditional write, trusted Bash and cold receipt lookup. [Executed workflows](CODEX_PARITY.md#native-and-ide-tool-approval)
- [x] Qualify typed IDE Turn/Process/Graph observation, finite output inspection, keyed stdin/EOF/cancellation, admitted follow-up Turn and cold operation recovery. [Executed workflows](CODEX_PARITY.md#typed-ide-job-observation-and-control)
- [x] `63ad532` — Qualify an operator-provisioned pinned isolated repository worker, real failing/passing tests, original Input/Turn recovery and matching Git Review after settled restart. [Executed workflow](CODEX_PARITY.md#pinned-isolated-repository-worker)
- [x] `4fbdbe7` — Qualify explicit application-side draft publication from an independently reviewed/published head, original task and approval digest, decline, lost response and exact original PR lookup without replay on the disposable Git/HTTP service. [Executed workflow](CODEX_PARITY.md#explicit-reviewed-draft-publication)
- [x] `4fbdbe7` / `c4fc33b` — Qualify hard worker loss during the isolated repair: live short output, original interrupted Input/Turn and journaled logs, descendant retirement, inspectable Git result, new submission/publication refusal and no replay. [Executed workflow](CODEX_PARITY.md#hard-worker-loss-recovery-during-the-isolated-repair)
- [ ] Qualify the selected live repository connector, external head publication and actual hosted deployment.

- [ ] Migrate remaining callers and legacy data incrementally; preserve the working foundation default and normal startup.
- [ ] Apply actual component migrations/adapters through their existing owners and shared compatibility rules.
- [ ] Ship public examples/docs and qualify each declared product subset without waiting for all optional components.
- [ ] Remove proven duplicate paths and record actual implementation results/commits; publication is separately authorized.

## Tests and verification

- [x] [Bash command review](CODEX_PARITY.md#review-a-bash-command-before-launch) passed in the unprivileged guest and Chrome 158. The Agent core passed 150 tests with one ignored, the tools adapter passed 363, and the direct Process regression passed with stdin and a parallel hint. All 203 frontend tests passed. The Rust web suite passed 176 with two ignored and the pre-existing sidebar-width assertion excluded.

- [x] `75e8f17` — Unprivileged L5 Linux guest, stock CLI, SQLite and `--memory-only`. Each run made two loopback provider requests and one marker write. Fresh readers recovered the exact settled SQLite Turn and tool output. The memory run left the AW state directory absent. Six Rust libraries passed 991 tests with one ignored, all three CLI taxonomy tests and 203 web tests passed, and strict affected Clippy passed. [Commands, feature cuts and remaining checks](../../docs/AW-LIVE-HARNESS-FULL-COMPREHENSIVE-HANDOFF-2026-12-09.md#last-phase-and-its-revalidation)

- [x] On L5, `python3 examples/sdk-client/test_web_approval.py --aw target/debug/aw` ran a failing test, reviewed and approved the matching conditional repair, passed the same test and opened the unstaged Git Review. Declining an unconditional revert preserved the repair. A later conditional approval after an external edit failed its write precondition and preserved the editor’s bytes. Another client recovered the original Git Review by ID after that edit. All three decision replies were discarded. A restarted owner recovered all three decisions with seven fixture-provider requests across the run. Shipping Chromium exercised the same repair, opened its unstaged Git Review after refreshing the navigator, declined the observed revert and recovered the matching preview after a stale-file warning. In earlier runs, shutdown with a pending decision produced zero writes and fresh single-user web approved its first write.
- [x] L5 Linux. Headless Chrome recovered both a lost submission and a lost acceptance response, preserved a separate draft and reopened the exact saved result after switching Agents. One actual file write and two loopback model requests. The stock [Responses check](../../../examples/sdk-client/test_responses_input.py) received the original PNG bytes on both sides of a real file read, accepted a typed object, rejected an invalid result with usage recorded, and rejected corrupt media and an unsupported adapter before dispatch. [Checkpoint and next admission work](CODEX_PARITY.md#l5-implementation-checkpoint)
- [x] The [stock web steering check](../../../examples/sdk-client/test_web_steer.py) ran one real Process and delivered one steer during that Process. The exact request replayed, a changed request and stale targets were rejected, and a new owner read the original applied receipt. A read-only MCP attachment observed that same Turn running and then read its final answer. Two loopback model requests, one workspace marker, one journaled Turn.
- [x] The [stock question workflow](../../../examples/sdk-client/test_web_question.py) recovered two pending questions during one real Process. A dropped answer response, exact replay and changed-text conflict led to a single answer on the original Turn. Cold inspection recovered an applied answer and a closed unanswered question. MCP read the final result. Chrome preserved the separate composer and question drafts. Four fixture model requests.
- [x] The [browser follow-up check](../../../examples/sdk-client/test_web_followup.py) ran both with every client disconnected and with Stop, owner restart, explicit effect inspection and Resume. The original send receipt linked its own distinct second Turn. MCP observed it running and read its final answer. The follow-up shell ran once in each scenario. Four and three loopback requests respectively.
- [x] Stock SQLite owner and trusted shell in a disposable task. One Turn ran a failing test, read the faulty source, made one native edit and reran the identical test to a pass. Five fixture requests. The schema-qualified repeat used a sixth memory-only request; same-Turn durable schema and Process composition is open.
- [x] L5 Linux. The stock CLI ran with native tools off and only two granted stdio MCP tools. A loopback provider chose search then open-page and returned the fetched per-run marker with its source URL. Two tool calls, one HTTP page read, three fixture model requests. [Product scope and test](CODEX_PARITY.md#search-and-opening-pages)

- [x] L5 Linux. The stock CLI and Rust observer built with plain `cargo` locked/offline. The [direct handoff](../../../examples/sdk-client/test_owner_join.py) recovered CRLF and C1 text through `--restart-owner` (two fixture calls) and `--restart-pending --drive-pending` (three). The [sibling handoff](../../../examples/sdk-client/test_owner_siblings.py) recovered the literal initial task in four calls. A 65,536-byte initial task containing Greek text, CRLF and NEL survived restart. A same-size source answer requiring direct-send escaping was refused before the SQLite decision or destination submission. An embedded NUL and its suffix survived labelled encoding. The same-owner and separately planned verification runs passed in two and four calls. The reviewer-binding regression passed in three calls. The [roadmap and parity review](../../docs/AW-ROADMAP-AND-CODEX-PI-PARITY-2026-12-08.md) records the separate browser checks.

- [x] On L5 Linux, built the stock CLI and Rust observer with plain `cargo` (locked/offline) and ran the [reviewer binding workflow](../../../examples/sdk-client/test_owner_join_binding.py). One accepted Input waited while a second coordinator saved a fresh decision and the reviewer switched away and back. The second send returned `conflict/unknown`. Its key had no receipt and only the first Input was queued. The first coordinator refused an explicit drive after the switch. On release of the shared root, the original Input ran under binding 3. Rust and MCP recovered its complete answer. The coordinator withheld the review selected at binding 1. Three loopback calls. All four existing handoff modes passed (2, 2, 4 and 3 calls). In a separate read-only reopen, a Turn admitted at binding 1 remained releasable after binding 2 was activated. An older application checkpoint could inspect that Input’s receipt. The Store’s `child_activation_keeps_parent_receipt_and_original_worker` test passed.

- [x] L5 Linux, locked/offline. Built the stock CLI and Rust observer and ran the [two-child workflow](../../../examples/sdk-client/test_owner_join.py) with `--restart-pending --drive-pending`. A read-only reopen recovered the accepted send. The restored worker ran its original text once under the application's selected revision. Changed text and a different key were refused. Repeating the explicit call after settlement returned the same receipt. Three loopback calls covered the source, the source's blocking follow-up and the review. The other handoff modes passed with 2, 2 and 4 calls. A separate two-pending-input run refused the later key with `conflict/not_started`, ran the first alone and recovered the second still pending on a read-only reopen. The Store authority regression rejected a same-text queue edit and a different receiver identity. The root driver's wake and shutdown test, 19 client Control tests, 28 MCP library tests, seven MCP schema tests and strict Clippy for the CLI, Store, Host, client and MCP passed. The reduced `web,client` CLI check passed with its existing dead-code warnings.

- [x] On L5 Linux, ran the [native pinned-context example](../../../examples/sdk-context/examples/recent_pinned.rs) and its test with plain `cargo` (`--locked --offline`). Baseline delivered seven occurrences. Under the same 23-byte budget, whole-note mode delivered 21 bytes and prefix mode delivered 23. The fixture saw a 3-byte check mark, a 7-byte status heading and the full 13-byte status in capture order. Saved Turn evidence recorded the two strict byte bounds and original source refs and digests. Six fixture calls in each execution covered setup and three comparison Turns. All seven core context-program tests, the Store's `context_subset_disposal_is_atomic_and_preserves_selected_evidence` test and strict Clippy for core and example passed.

- [x] L5 Linux: built the stock CLI and Rust observer with `cargo build --locked --offline -p aw-cli --bin aw -p aw-owner-client-example --example observe_turn`. In the [sibling workflow](../../../examples/sdk-client/test_owner_siblings.py), the writer wrote a file and returned a per-run answer. The application saved that answer and the editor’s keyed creation in SQLite, lost the MCP creation reply, and recovered the pending initial Input on a read-only reopen. Replaying the saved creation on the same parent delivered the exact answer to the editor once with its pinned harness and empty tool list. Rust and MCP agreed on all three Turns after shutdown. Four loopback provider requests. The separate two-child send workflow passed in its running-owner, `--restart-owner` and `--restart-pending` modes (2, 2 and 4 requests).

- [x] L5 Linux: rebuilt the stock CLI and Rust observer with `cargo build --locked --offline -p aw-cli --bin aw -p aw-owner-client-example --example observe_turn`. The [two-child consumer](../../../examples/sdk-client/test_owner_join.py) passed with `--restart-pending`. After shutdown, read-only inspection recovered the accepted request ID, still pending with no Turn. Restoring the taskless child and replaying the send returned the same receipt. A separately checkpointed verification request woke the worker. Rust and MCP agreed on both reviewer Turns, their order, answers and pinned revision after another read-only reopen. Four loopback model calls. The running-owner and `--restart-owner` cases also passed with two calls each.

- [x] L5 Linux: ran `recent_pinned` and its integration test through plain `cargo` (`--locked --offline`). Of seven occurrences, the pinned recipe selected three bodies (21 of 23 bytes), discarded two for size and two for source mismatch. The fixture received the selected messages in capture order, including a repeated artifact. Reading the saved plan by ID recovered the admitted texts and exact source references. All six core context-program tests, the Store's `context_subset_disposal_is_atomic_and_preserves_selected_evidence` test and strict Clippy for the core library and example passed.

- [x] L5 Linux: the [two-child consumer](../../../examples/sdk-client/test_owner_join.py) passed with and without `--restart-owner`. The cold run reopened before the keyed send, lost its MCP reply, waited for settlement, then reopened with Control writes disabled. Rust and MCP recovered the original Inputs, Turns and admitted revisions. Each run used two loopback model calls.

- [x] L5 Linux: built the stock CLI and Rust observer with `cargo build --locked --offline -p aw-cli --bin aw -p aw-owner-client-example --example observe_turn`. The [two-child consumer](../../../examples/sdk-client/test_owner_join.py) restarted after committing its SQLite decision, recovered the same key on a repeated checkpoint, and lost the MCP send reply. A fresh coordinator recovered the accepted Input. Rust and MCP agreed on both original Turns and their admitted revisions. Two loopback model requests, one per child, with the complete first answer as the second prompt.

- [x] On L5 Linux, the [stock harness consumer](../../../examples/sdk-client/test_owner_harness.py) started a separate stdio MCP server. The owner's designated child called the selected remote tool. A second granted tool was omitted from the revision, and a requested ungranted tool was absent. A sibling with the same revision received only native `read`. The external process exited on Session replacement while the owner and a stale attachment were still alive. On cold reopen, Rust and MCP recovered the original receipts and reselecting the old revision respected the withdrawn grant. Six explicit Turns, nine loopback provider requests, one external tool call.
- [x] A separate owner run with native tools off called the selected external tool and released the stdio peer on graceful shutdown. The taskless creation/Tasks and funded delegation consumers passed. The 28 MCP library tests, seven schema tests and three native lifecycle tests passed through plain `cargo`. Strict Clippy passed for the CLI and MCP library/binary targets, and the reduced `web,client` build passed with its existing warnings.

- [x] On L5 Linux, the [stock harness consumer](../../../examples/sdk-client/test_owner_harness.py) lost the MCP Skill preparation reply and recovered the same revision and digest over MCP and attached Rust. One child received the selected text once on its first Turn, omitted it on two Turns using the base, then recovered the original text on the fourth Turn after the file changed and the owner withdrew its name. Fresh requests for unoffered names left no receipt. All six loopback calls belonged to the explicit Turns.
- [x] The CLI Skill tests (7), Control wire/schema tests (36), Store harness tests (2), native host admission and service tests (8), and MCP server and schema tests (28 and 7) passed through plain `cargo`. The Store recovered the original receipt with a changed or empty catalog and used the updated text for a fresh key. Strict Clippy passed for the default CLI and affected crates. The reduced `web,client` build passed with its existing dead-code warnings. The taskless creation/Tasks and independently funded child consumers passed on the rebuilt binary.

- [x] On L5, the [stock consumer](../../../examples/sdk-client/test_owner_harness.py) selected only `read` from `ls,read,write` on the same Toolset. It rejected an undeclared write, switched to `[]`, recovered the same child and empty policy after restart, then restored all three tools with `changes.tools: null`. Four Turns, six loopback calls. Attached Rust and MCP reported changes to instructions and tool names with no component changes. The separately funded model-only child received no tools when its definition listed `read`.
- [x] A rebuilt owner reopened a Store created by the `fe85c51` binary. Both old component pins, original revision digests, create and activation receipts and admitted Turns remained readable. Same-key replay used the same child. No Store migration.
- [x] Control passed all 66 tests and MCP passed seven schema tests. The Store recovered the original preparation receipt after the same key was retried with reordered names. Core passed 144 library and 25 parallel-read integration tests, with one existing library test ignored. A policy could narrow a checked native Toolset, survive a base replacement and honor grant revocation. The 14 native host integration tests and 14 CLI Control/execution tests passed, as did strict Clippy and the reduced `web,client` build with its existing warnings. The original taskless creation workflow again used zero provider calls.

- [x] The [attached harness consumer](../../../examples/sdk-client/test_owner_harness.py) ran four explicit Turns on one private child. With `read,write` granted by the host, the first Turn received only `read`, read the seeded file and rejected an undeclared write. The next two Turns had zero declarations, including after same-key wake on a new owner. The fourth recovered the original read and write tools. Rust and MCP agreed on the receipts and admitted bindings. All six loopback calls belonged to those Turns.
- [x] The [funded consumer](../../../examples/sdk-client/test_owner_delegation.py) selected native readers for a child with a positive tool-call limit and `--subagent-tools off`. Its provider received zero tools. Each application role still used one funded child attempt. The [original taskless workflow](../../../examples/sdk-client/test_owner_resume_run.py) recovered its child with zero provider calls.
- [x] On L5, locked/offline tests through plain `cargo` passed all 34 `parallel_read_waves`, `harness` and `harness_admission` tests with native host service and harness support, plus all 13 CLI `host_control` tests. The focused funded-constructor and root-driver regressions passed. Unknown Toolset revisions and foreign component owners were refused before funding or a provider call. Strict Clippy passed for the core, host and CLI library/binary targets. The reduced `web,client` build passed with its existing warnings. The stock siblings and finite-copy consumers also passed.

- [x] On the running Linux owner, attached Rust and MCP recovered the same private taskless child after a lost create reply. One worker, zero provider calls. Activating a different instruction revision on a child, replaying its receipt and observing its Turns also added zero calls.
- [x] The funded child consumer ran separately with user-authored reviewer and planner instructions. Each Store recorded one child, one child Turn, zero child tool calls and one child provider attempt with six input and four output tokens. Rust and MCP read the same admitted revision and answer. The three parent calls per run remain on the parent Turn.

- [x] The Store cold-open regression seeded the historical SQLite rows, reopened twice, checked original read authority and confirmed interrupted work, unknown provider outcomes and preserved usage. Legacy defaults were restored and malformed archived fields and tags were rejected. The real device protocol refused all four historical requests before a provider call and accepted four ordinary or non-reserved auxiliary requests.
- [x] The 36 native host tests with `service,harness,pipeline-strategy` and all six `aw-pipeline` tests passed. The reduced `web,client` CLI compiled with its existing warnings. The default Linux CLI exposes historical `review` and `team-template` list/show commands. The retired decision and template-definition verbs are unavailable.

- [x] The core and device suites passed with minimal and all features (372 and 377 tests). The final device build passed all 55 tests, including the archived policy identity. With `pipelines,routing`, all 356 Store library tests and all 32 Context integration tests passed. Strict Clippy passed for the CLI, Store, host and pipeline libraries and binaries. All 34 changed Rust files passed scoped rustfmt.

- [x] The Linux human-review consumer at `242db12` ran approval and denial in separate private Stores. It discarded the decision reply, recovered the deciding user and time through `review show`, then discarded a successful release reply and recovered the identical receipt and matching evidence digest. Pending, denied, wrong-Session and wrong-branch releases returned no evidence. Each Store retained one child, one parent Turn and the original three fixture calls (nine input tokens, six output).
- [x] The pending approval query located the original review behind 1,024 newer decided reviews, returned 32 waiting cards and reported overflow at 33. A read-only Session member saw no owner decisions.
- [x] A planner specialist consumed a note shared by another owner. Only the permitted guardian account could receive the join. Withdrawing the source after release preserved the receipt and withheld the evidence on retry. In a team review, withdrawal after admission and before guardian entry kept the review admitted and consumed zero provider attempts. All 133 Store integration tests and 32 Context tests passed with `pipelines,routing`.
- [x] With locked/offline plain `cargo`, all 362 Store library tests and five CLI guardian tests passed. Strict Clippy covered the Store, CLI, specialist example and both integration targets. The individual Store feature builds passed, as did the reduced `web,client` CLI check with its existing dead-code warnings. The automatic and interactive specialist examples, attached taskless creation and separately funded child workflow passed on L5.

- [x] On L5 Linux, the native specialist example at `444ce3f` paused with one child, two settled fixture calls and zero reviews. Two fresh trusted-local processes returned the same passing review. The parent released the original join. The delegation root recorded one child, three settled calls and known usage of nine input and six output tokens. A wrong join digest, a finished parent and an abruptly stopped parent after lease expiry each refused review admission. The stopped run retained its original two calls. Two peers racing the valid join also left exactly one guardian call and one release.
- [x] Locked/offline plain `cargo` checks passed on L5. With `pipelines,routing`, all 362 Store library tests and 132 Store integration tests passed. A short UTF-8 import through both planner and team kept the child-only suffix private. Writer transfer, a fenced Process and a missing or substituted parent harness blocked review. The 17 CLI subagent tests and both attached creation and funded delegation workflows passed. Strict CLI and example Clippy passed, as did the individual Store feature builds and the reduced `web,client` CLI check with its existing dead-code warnings.

- [x] The Linux [parent workflow](../../../examples/sdk-client/test_owner_turn.py) delivered two one-Turn pages. The consumer saved only the first continuation. After `t:3` was admitted, a fresh Rust process resumed with a larger page size and returned the unprocessed `t:1`. MCP returned the same page. The [child workflow](../../../examples/sdk-client/test_owner_resume_run.py) stopped after `t:3` and `t:2` and passed the last processed cursor to MCP for `t:1`. Saved cursors from before `t:3` still excluded it. The parent and child fixtures used their existing five and eleven loopback provider calls. Paging added zero.
- [x] Locked/offline `cargo test -p aw-client -p aw-control --all-features` passed all 124 tests. The pager tests cover zero budget, empty pages with a continuation, early end, a refused continuation and dropping a pending read. Strict all-target Clippy on `aw-client` and `aw-owner-client-example` passed. The reduced `aw-cli` build with `web,client` passed with its existing dead-code warnings.

- [x] On L5 Linux and SQLite, the [stock consumer](../../../examples/sdk-client/test_owner_resume_run.py) listed an empty taskless child. For another child, Rust took the first page at `t:2`. After admission of `t:3`, reconnected MCP Inspect resumed at `t:1` and reached the end. A fresh listing returned `t:3`, `t:2`, `t:1`. A sibling with the same Turn numbers rejected the saved cursor. Its own cursor worked from MCP to Rust. The workers stayed the same. The workflow used 11 loopback provider calls for its Inputs and zero for listing.
- [x] After a cold reopen, the read left the worker stopped. Replaying the original creation under separate write authority reactivated the same child. A fresh listing succeeded and the old cursor was refused. A separate live probe with two taskless siblings rejected forced finite listing, sibling listing, `jobs.get` and `jobs.cancel` on the history connection. The attempted cancellation left no receipt. Session replacement retired both child workers and the open MCP reader returned `unavailable`. The probe made zero provider calls.
- [x] The Store regression kept the route and Turns readable while removing the original creation locator. Both a fresh private listing and a private continuation then failed. The ordinary routed pager and the private listing each rejected the other’s cursor.
- [x] Locked/offline checks through plain `cargo` passed on L5. All 332 default Store library tests, 122 all-feature client and Control tests, 28 MCP library tests, seven schema tests, 14 native Control/execution tests and the exact Store/Service/registration routing regression passed. Strict Clippy passed. The reduced `web,client` build passed with its existing dead-code warnings. The rebuilt owner also passed the stock foreground Turn, sibling, harness, funded delegation and finite-copy workflows.

- [x] On L5 Linux with SQLite, the [stock consumer](../../../examples/sdk-client/test_owner_resume_run.py) closed the MCP reply pipe before cancelling the initial Turn. Rust and MCP recovered the same applied receipt at the parent. Rust cancelled the follow-up. Replaying each key on both transports while the next Turn was running returned the original receipt. The third Turn completed normally on the same worker. The three Inputs used three loopback provider calls. Cancellation and recovery added zero.
- [x] A writes-disabled same-Session reopen returned the complete original cancellation receipt. A cancellation-only reopen replayed it with child Turn observation disabled and the worker stopped. A fresh late key, a different target and a send key crossed with a sibling’s creation key all failed without leaving receipts.
- [x] With both parent and child Turn reads disabled, a fresh MCP cancellation still reached the original child Actor. Discovery offered only `system.describe`, parent `operations.get` and `jobs.cancel` with one exact target. After Session replacement, the open connection returned `unavailable/not_started` and the original worker exited. The single explicit Input accounted for the one loopback provider call.
- [x] The Store refused stale Control authority at the Actor write, a different dispatching Input, and an unresolved cancellation key. Revoking read access to the Turn’s source blocked observation while independently authorized cancellation still succeeded. Legacy Runs without journal admission proof kept their settled read behavior. Native Control refused pending, same-text edited and cross-Project child selections.
- [x] Locked/offline verification through plain `cargo` passed on Rust 1.95.0. All 331 default Store library tests and the guarded-cancellation integration test passed. Client and Control passed 121 all-feature tests. MCP passed 28 library and seven schema tests. Native Control and execution passed 14 integration tests, plus the socket’s exact-target regression. Strict Clippy and the reduced `web,client` build passed, the latter with its existing dead-code warnings. The rebuilt stock CLI passed the creation/Tasks, foreground Turn, sibling, harness and funded-delegation workflows.

- [x] On L5 Linux and SQLite, the [stock consumer](../../../examples/sdk-client/test_owner_resume_run.py) parked the initial and follow-up provider calls on one private child. For each Input, Rust and MCP Inspect returned the same running Turn and admitted harness. An open MCP conditional read observed the change, and reconnected Rust returned the same settled receipt and answer. The two submitted Inputs used two loopback calls. Observation used zero. A read of the initial key during the follow-up still returned the first Turn.
- [x] With parent Turn observation disabled, Rust read the running writer by its creation key. Both transports refused to select a Turn for its queued sibling, whose pending receipt remained available. Agent-only observation could read activity but could not select the child’s running Turn. A same-text edit kept the Queue ID and digest while replacing its original payload. The original send key could not select the replacement during execution or after settlement.
- [x] The [Store tests](../../../crates/aw-store/src/queue_execution_tests.rs) distinguished Queue acceptance from journal admission and rejected an unrelated Run with the same Turn number and prompt. Withdrawing the Turn’s source grant denied a pending conditional read and a fresh keyed selection, while the original creation receipt remained available. The local admission record was absent from the public commit feed.
- [x] Locked/offline checks through plain `cargo` passed on Rust 1.95.0. All 330 default-feature Store library tests, the guarded-cancellation regression, 121 client/Control tests, 28 MCP library tests, seven MCP schema tests and 14 native Control/execution tests passed. Strict Clippy passed for the affected Rust packages and observer. The reduced `web,client` build passed with its existing dead-code warnings. The stock creation/Tasks, reviewer, sibling, foreground Turn and funded-delegation workflows passed.

- [x] HP-4 current private child snapshot on L5 Linux with SQLite. The [stock reviewer](../../../examples/sdk-client/test_owner_harness.py) read binding 1 through the child Agent while child Turn reads were disabled. A waiting MCP `jobs.get` observed binding 2 after the lost activation reply. Rust compared the same version and returned `unchanged`, then observed active Turn 2 during the follow-up. A writes-disabled reopen returned the selected binding and the two separately authorized historical Turn records. The two explicit Inputs accounted for both provider calls.
- [x] Two taskless siblings exercised bound and unbound reads before any Input. A client used the first child’s observed binding revision to activate its replacement. The sibling’s snapshot and version stayed identical. A cursor crossed between siblings returned `stale`. The reader refused parent, sibling and Turn targets and forced writes. Replacing the Session withdrew a 15-second wait. A writes-disabled cold owner returned both selections, compared a saved version as `unchanged` and started zero child workers. The run made zero provider calls.
- [x] The Store regression withdrew private harness access during a pending comparison. The old version returned `stale`. A fresh Agent snapshot reported `selected_harness: unavailable` under retained View. The pending activation was denied at publication. The [creation and Tasks workflow](../../../examples/sdk-client/test_owner_resume_run.py) also observed the original taskless child after restart without starting a worker.
- [x] Locked/offline plain `cargo` checks passed on Rust 1.95.0. Client and Control passed 120 tests, MCP passed 28 library and seven schema tests, and the native CLI passed 13 `host_control` tests and the `host_execution` regression. Six Store observation and binding tests and both host service tests passed. Strict Clippy passed on the affected packages and observer. The reduced `web,client` build passed with existing dead-code warnings. The stock reviewer, creation/Tasks, foreground Turn, sibling and funded delegation consumers passed.

- [x] HP-4 private child activation on L5 Linux with SQLite. The [stock reviewer](../../../examples/sdk-client/test_owner_harness.py) dropped the MCP activation reply between two Inputs. Rust recovered the parent’s binding-2 receipt and replayed it on the selected child. The follow-up saw the replacement instructions and the first answer. After restart, Rust and MCP returned the original answers and admitted revision at each Turn. One child, two loopback provider calls. Activation, replay and observation added zero calls.
- [x] With the stock socket, a fresh request on a busy or cold child produced no receipt. A cold same-key replay recovered the existing binding. Explicit replay of the original creation restored the same child. The worker refused a 32-round candidate, then accepted a two-round candidate under the unused activation key. A separate taskless run refused an incompatible Actor depth, rolled back at binding 3, replayed the historic binding-2 receipt, then advanced from 3 to 4. Zero provider calls.
- [x] Two attached MCP clients raced to activate one of two taskless siblings at expected binding 1. One succeeded and the losing key remained absent. Reusing the successful key for the sibling conflicted. The sibling activated independently. Raw socket probes refused parent and sibling targets, unadopted children, and activation on the parent, child-send or Turn attachment. The old attachment returned unavailable after Session replacement.
- [x] Locked/offline checks with plain `cargo` on Rust 1.95.0 passed. The five Store binding tests include a revoked membership between preparation and commit, a mismatched worker, and parent-only receipt custody. All six host harness-admission tests, the root-driver regression, 13 `host_control` cases and the `host_execution` case passed. Client and Control passed 120 tests. MCP passed 28 library and seven schema tests. Strict Clippy passed for the affected Rust packages and observer. The reduced `web,client` build passed with its existing dead-code warnings. The stock reviewer, creation/Tasks, sibling, funded delegation and Turn consumers passed.

- [x] HP-4 private candidate inventory on L5 Linux with SQLite. The [stock reviewer](../../../examples/sdk-client/test_owner_harness.py) obtained the first summary in Rust, continued in MCP, selected the discovered revision by digest and verified it on both child Turns. A list-only cold owner returned the same pages with writes disabled. All three child upgrades refused listing. The reviewer used one child and two explicit Inputs. Listing and reconnects used zero provider calls.
- [x] An isolated stock MCP run published 132 distinct revisions. A 128-row page ended at exactly 128 candidates and yielded a continuation after more were published. Reusing the saved cursor included new higher digests. A fresh scan included the lower insertions. A new preparation key for the same definition returned the same candidate. Zero provider calls. The raw parent socket returned identical pages for omitted, null and exact parent scope, refused a visible child and returned `unavailable` on the old attachment after Session replacement.
- [x] Locked/offline verification via plain `cargo` on Rust 1.95.0. Client and Control passed 120 tests, MCP passed 28 library and seven result-schema tests, and CLI passed 13 `host_control` tests. The Store private-candidate regression passed, including pagination with the vault unavailable and revocation between pages. Strict Clippy passed for the CLI, Control, MCP and Rust observer. The reduced `web,client` build passed with its existing dead-code warnings. Scoped rustfmt and whitespace checks passed. The stock reviewer, creation/Tasks, siblings, funded delegation and Turn observer workflows passed.

- [x] HP-4 attached candidate review on L5 Linux with SQLite. The [stock reviewer](../../../examples/sdk-client/test_owner_harness.py) recovered a lost preparation reply and read the base and derived definitions through Rust and a writes-disabled MCP Harness connection. Both read the same scope, revision and digest, and both identified only `instructions` as changed. The child ran the reviewed revision on both Turns. A same-Session reopen with all writes disabled returned the same definitions and diff. Review and recovery used zero provider calls. The two explicit Inputs used two loopback calls.
- [x] The private-candidate Store regression revoked View on one publishing Agent while the bound sibling remained visible. Get, both diff orderings and a self-diff of the revoked revision were refused. The visible revision remained readable. The stock socket also refused raw get/diff on all three child upgrades, and attached MCP Inspect, Work and Tasks excluded both tools.
- [x] A separate read-only run recovered complete 80,000-byte and 131,060-byte definitions in attached Rust. MCP returned the smaller definition in full through `structuredContent` and reported `limit_exceeded/not_started` for the larger one. Their semantic diff still succeeded. The old MCP reader returned `unavailable` after Session replacement. The fixture recorded zero provider calls.
- [x] The rebuilt CLI passed the reviewer, creation/Tasks, sibling and funded delegation consumers. All 120 client/Control tests, 27 MCP server tests, seven result-schema tests, 13 host Control tests and the direct execution regression passed. Strict Clippy passed for the CLI, MCP server and Rust observer. The reduced `web,client` build passed with its existing dead-code warnings.

- [x] HP-4 private child follow-up on L5 Linux with SQLite. The [stock reviewer](../../../examples/sdk-client/test_owner_harness.py) lost the MCP send reply. Rust replayed the same send during the live provider call and a changed-text retry conflicted. After a writes-disabled reopen, Rust and MCP recovered the original task at `t:1` and its follow-up at `t:2`, with different answers and the same admitted harness. The second provider request included the first answer. One child and two loopback calls were recorded. Replays and reads added zero calls. A parent Work connection could not send to the child, and the child writer could not target the parent or read a Turn.
- [x] Two taskless private siblings each received one identical-text Input, one through Rust and one through MCP. Both settled at `t:1` on their own Agent. Both answers matched their send keys. Crossed keys and raw socket sends to the sibling were refused. A separate cold reopen left a taskless child idle after receipt reads and refused a fresh send without recording its key. Explicit replay of the original creation restored one worker for that child. A subsequent fresh send ran once.
- [x] Native concurrency and reply-loss qualification. `host_execution` forced two same-key sends past preflight before either could accept. Both returned the same receipt for one Queue row. The original runtime received one wake request. All 13 `host_control` tests passed, including an owner that accepted, lost the reply, and returned `unavailable/unknown`. The original parent recovered that receipt after detaching the receiver. The settled replacement from a same-text edit was inaccessible through the original send key.
- [x] Client and Control passed 120 tests. MCP passed 27 server tests and seven result-schema tests. Strict Clippy passed for the default CLI and affected libraries. The reduced `web,client` build passed. The CLI library emitted 16 dead-code warnings and the binary emitted two. The rebuilt CLI passed the stock reviewer, creation/Tasks, sibling handoff and funded delegation workflows.
- [x] The Store suite passed all 328 library tests and 127 integration tests. The native `host_execution` and `host_control` cases above exercise the Store’s fresh-acceptance decision and exact child Turn selection through their public callers.
  Reproduce the native cases with `cargo test --locked --offline -p aw-cli --test host_execution --test host_control`. Run the four stock consumers against `target/debug/aw` and `target/debug/examples/observe_turn` as documented in the [SDK example](../../../examples/sdk-client/README.md).

- [x] HP-4 attached harness preparation and child selection on L5 Linux with SQLite. The [stock consumer](../../../examples/sdk-client/test_owner_harness.py) dropped both MCP replies, recovered the full candidate and child by their original keys in Rust, and checked a derived revision. The child received the chosen instruction on its first Turn. One child and one loopback provider call were recorded. Changing the revision on a same-key create returned a conflict. After reopening with writes disabled, Rust and MCP returned the same preparation receipt, answer and admitted revision and digest. Denied writes left their keys absent. A separate taskless run recovered both an idle selected child and an applied publication whose native route was unavailable, with zero provider calls across create and replay.
- [x] The client and Control suites passed 120 tests. All 27 MCP server tests, seven result-schema tests, 12 host Control tests and the Store private-candidate custody regression passed. Strict Clippy passed for the default CLI and affected libraries. The reduced `web,client` build passed with its existing dead-code warnings. The stock sibling, taskless creation, Tasks and funded delegation workflows passed on the rebuilt CLI.

- [x] HP-4 sibling handoff on L5 Linux with SQLite. At `b5aa2c3` a child created during a sibling’s live write could reach `accepted` and never dispatch. The [stock sibling workflow](../../../examples/sdk-client/test_owner_siblings.py) now recovers the writer after reply loss, verifies its actual file write and lets the reviewer finish on its original worker. On graceful shutdown the queued editor’s worker exits while the reviewer’s call is still admitted. A read-only reopen returns the unchanged pending receipt. Explicit replay on the original parent runs the editor once. Attached Rust and MCP recover the three distinct answers and Turns. The Project contains three child publications. The loopback provider recorded four calls, two for the writer and one each for the reviewer and editor. All observation and receipt reads added zero calls.
- [x] The Store integration suite passed all 127 tests, including live root contention and interrupted write inspection. All three execution-root tests and the original keyed publication regression passed, including an identical-text Queue edit. The native child creation regression replayed a published child with a different Input first in its queue, then with an edited initial task. Both workers retired without dispatching either Input. All four native lifecycle tests passed, including restoration of the original harness pin for an already authorized queued send. All 12 host Control tests and the direct execution test passed. Client and Control passed 120 tests. Strict Clippy passed for the default CLI, Control and Store. The reduced `web,client` build passed with its existing dead-code warnings. The stock creation/Tasks and native funded delegation consumers also passed on the rebuilt CLI.

- [x] HP-4 owner-funded first selection on L5 Linux with SQLite. The [stock delegation workflow](../../../examples/sdk-client/test_owner_delegation.py) used the native model tools `harness` and `agent`. Three parent calls and one child call reached the loopback provider. The child received the prepared instruction, recorded 6 input and 4 output tokens against its single allocation, and settled its first Turn. Parent MCP Inspect and Rust on the read-only reopened child returned the same answer, revision and digest with zero further calls. The forked native regression replayed the original constructor during and after a same-text successor and returned the original `t:2` both times. The Store suite passed all 127 tests, including duplicate dispatch, sibling continuation isolation and deadline exhaustion with zero charges. All 33 resource tests passed, including sponsor and onward funding controls. The native constructor, allowlist and host Control suites passed 17, 3 and 12 tests. Strict Clippy passed on the default CLI and affected libraries. The reduced `web,client` build passed with its existing dead-code warnings. The existing stock creation/Tasks, Turn, copy, alarm and directory-change workflows passed on the rebuilt binary.

- [x] HP-4 private child initial Input on L5 Linux with SQLite. `python3 -B examples/sdk-client/test_owner_resume_run.py --aw target/debug/aw --observer target/debug/examples/observe_turn` discarded the MCP Work create reply. The original Queue receipt was readable during provider work, and exact Turn attachment was refused until settlement. Same-key Rust replay returned the original receipt and reused the live worker. Changed task text with the same key returned `Conflict`. After a read-only reopen with parent Turn observation disabled, Rust and MCP Inspect returned the same child Turn, answer and admission-time harness selection. The native socket refused child cancellation and left its key absent. The fixture recorded one publication and one provider call for the task-bearing child, zero for the taskless child, and seven calls in the full workflow. The `host_control` regression withdrew the caller’s View of the parent during a conditional read, while the child remained visible. The pending read returned `PermissionDenied`. All 12 full `host_control` tests, the Control, client and MCP suites, the Store conditional-read regression, strict Clippy and the stock Turn-history and finite-copy workflows passed. [Runnable consumer](../../../examples/sdk-client/README.md#recover-a-childs-initial-turn)

- [x] HP-4 taskless creation on L5 Linux with SQLite. `python3 -B examples/sdk-client/test_owner_resume_run.py --aw target/debug/aw --observer target/debug/examples/observe_turn` discarded the MCP create reply. Attached Rust and MCP recovered the same applied receipt. Warm replay reused the worker, Session replacement retired it, and read-only cold lookup left it stopped. An explicitly selected replay reopened a worker for the same Agent before graceful shutdown. Project listing found one publication. Child creation and recovery added zero fixture provider calls. The native socket and MCP refused task-bearing creation. Targeted plain `cargo` runs passed 120 client/Control tests, 27 MCP library tests, seven result-schema tests, 12 host Control tests and the native creation regression. The full CLI build, web/client build without MCP, and strict Clippy on the affected libraries and full CLI passed.

- [x] `8e59782` — On L5 Linux the stock Actor/web/Tasks workflow passed with six fixture provider calls, including guarded cancellation, binding retirement, read-only and Tasks-capable reopen, and shutdown with the relay input pipe open. Standalone Rust Tasks passed both delivered/lost-reply runs. Store guard 1, host Control 12, MCP library 27, public result schema 7, client and Control 120 passed. Full CLI build, web/client build without MCP, targeted strict Clippy, changed-file rustfmt, and the stock exact-Turn and finite copy workflows passed. [Commands, results and qualification limits](../../docs/AW-LIVE-HARNESS-FULL-COMPREHENSIVE-HANDOFF-2026-12-07.md#verification-on-l5)

- [x] HP-4 foreground send on Linux x86_64 with SQLite. The [stock workflow](../../../examples/sdk-client/test_owner_resume_run.py) exercised fresh Rust and MCP Work sends, competing web and Actor prompts, a stale browser cancellation, and an exact Actor cancellation observed as cancelled. A raw socket closed its read half before sending. Replaying its key and cold Rust/MCP recovery returned the original Turn, answer and unbound selection. A live Actor snapshot reported busy without a web run ID. The server refused a concurrent Session reset, then retired the old Work connection on a successful reset after settlement. Five admitted prompts/Inputs made five provider calls across the entire workflow.
- [x] The existing host execution, guarded cancellation/restore, four-urgent fairness and three execution-root tests passed with plain `cargo` locked/offline. The 13 native socket tests, seven persistent browser tests, 52 client tests, three client doctests and two MCP catalog/profile tests passed. The embedded browser bundle rebuilt and 124 browser model/workspace/parity checks passed. Strict Clippy passed for the changed CLI, host, Store, client, MCP server and observer targets.

- [x] HP-4 direct send on Linux x86_64 with SQLite. The [stock workflow](../../../examples/sdk-client/test_owner_resume_run.py) discarded the standalone MCP Work send reply, let the original queue driver settle and reopened the Session with socket writes disabled. Rust and MCP Inspect recovered the same receipt, exact Turn, public answer and unbound harness selection. The provider received one call. The existing child-Agent integration also recovered the original bound harness after a successor Turn.
- [x] The [native workflow](../../../tests/host_execution.rs) kept an earlier Input first, drove the eligible keyed Input through the original permit, cancelled its exact Turn and observed settlement by the saved key. A repeat admission remained idle and an edited Input stayed pending. Store authorization checks passed withdrawal, regrant and physical restore. The existing queue fairness and execution-root reservation regressions passed. `aw-client` passed 52 tests and three doctests. Strict Clippy passed for the changed Store, CLI, client and observer targets.

- [x] HP-4 bound Agent Turn history, Linux x86_64 with SQLite. The [stock Rust/MCP workflow](../../../examples/sdk-client/test_owner_turn.py) saved the first page after two Turns settled, admitted a third Turn while disconnected, and resumed through MCP. The old continuation returned only the first Turn and EOF. A fresh request returned all three newest first. A separately selected exact-Turn read recovered the second Turn’s original answer. After a cold reopen the old continuation was refused and a fresh page returned the three refs. The [finite consumer](../../../examples/sdk-client/test_owner_copy.py) also passed its 32,771-byte binary copy, stdin, cancellation and receipt recovery workflow.
- [x] The published `8437857` MCP adapter on a history-only owner with tools off offered neither finite listing nor finite Get. The new MCP adapter on that older owner refused explicit history and could list and inspect a real background Process. The published adapter could also list and inspect a Process on the new owner. Bare and `job_targets` upgrades rejected raw history requests. The timeline profile rejected a request for a foreign Agent. Each denial reported `unsupported/not_started`.

- [x] Locked/offline with plain `cargo`. Schema-enabled `aw-control` passed 65 tests. `aw-client` passed 51 tests and three doctests. MCP passed 27 server tests and seven result-schema tests, including finite-only, history-only and combined tool schemas. All four Store `turn_pages_` tests passed, covering fixed membership, late attachments, group withdrawal and regrant, and coverage limits. All 13 native socket tests passed.
- [x] The router regression generated two real Turns with all model tool grants withdrawn. Re-registering the same Service and finite manager invalidated its saved continuation. A fresh page succeeded. A manager-less origin could discover a visible foreign finite publisher, while an unrelated principal could not. The CLI passed 12 host Control integrations, the original host Send/Cancel execution integration and 22 Jobs integrations. One existing opt-in example test was ignored by the Jobs suite. Its stock finite-copy workflow ran separately.
- [x] The web-only and MCP-server-only CLI checks passed with their existing unused-code warnings. Strict all-target Clippy passed for the Control, client and MCP packages. The default CLI library and binary and the Rust observer example also passed Clippy with `-D warnings`. Scoped rustfmt, Python syntax and Git whitespace checks passed.

- [x] The [stock Rust and MCP workflow](../../../examples/sdk-client/test_owner_turn.py) parked an Agent comparison while idle. When the journal admitted the Turn, the wait woke and both clients pinned the same ref. Inspect read the same snapshot from `aw://origin/job`. Settlement woke a second comparison and removed `active_turn`. Replacing the Session retired both the Agent and Turn comparisons and the old resource. Work could discover the Turn with Agent selection alone. Cancelling that Turn required a separate selection. The same five-prompt workflow passed receipt recovery, successor completion and read-only reopen.
- [x] Locked/offline with plain `cargo`. The Store conditional-observation regression passed admission, source revocation during a pending read, a fresh Agent snapshot with the hidden fields omitted, and rejection of its old version after regrant. The writer-transfer/paid-result and foreground-cancellation integrations passed. The Rust client passed 51 tests and three doctests, schema-enabled Control passed 64 tests, and MCP passed 27 server and seven result-schema tests. All 12 CLI host Control tests and the host execution integration passed. The web-only and MCP-server-only CLI checks passed with their existing unused-code warnings.
- [x] Strict Clippy passed for the default CLI and Store, the observer example, and the client, Control and MCP packages (`--all-targets --no-deps`). The enum-size lint exception is scoped to the Store’s bounded native snapshot, which holds its Agent value inline. Scoped rustfmt, Python syntax and whitespace checks passed.
- [x] Against the published `e665ffd` owner, the current MCP adapter attached normally and declined an explicit Agent read selection. Its predecessor on the new owner kept its previous tool scope. A raw Job-target request could read the exact Agent on an Agent-only owner. That owner refused a sibling Agent, an exact Turn, and an Agent read on the bare upgrade. A Turn-only owner also refused the Agent read. These checks used tools off with no provider calls.
- [x] The persistent Store regression refused the wrong web receipt, a revoked and regranted Control lease, and a stale writer before delivery. A successful signal left the journal running until its owner settled it. Injecting failure in the outcome write left a recoverable `unknown` claim. A duplicate prepared before acceptance recovered the original receipt after losing Control, with no live token.
- [x] Locked/offline with plain `cargo`: 51 Rust client tests, 64 schema-enabled Control tests, 27 MCP server tests and seven MCP schema tests passed. On the final source, both focused Store regressions, 13 native socket tests, 12 host Control integrations, the host execution integration and the rebuilt stock Turn workflow passed. Clippy passed for the CLI, client, Control, MCP and observer example. Store and host libraries passed Clippy with the recorded `large_enum_variant` allowance. The web-only and MCP-server-only CLI checks passed with unused-code warnings. Scoped rustfmt, Python syntax and whitespace checks passed.
- [x] In the [stock Turn workflow](../../../examples/sdk-client/test_owner_turn.py), the web request sequence differed from the native Turn ID. MCP lost the cancellation reply. Fresh Rust and MCP connections recovered the same applied receipt and observed the Turn cancelled. While the successor ran, an old-key replay returned the first receipt and a fresh request against the predecessor left no receipt. The successor completed with its public answer. Rust cancelled a third Turn. Both clients recovered their receipts after the owner reopened the Session with writes disabled. The fixture served exactly five explicit provider requests with tools off.
- [x] The current MCP adapter on the `1ee456e` owner and the `1ee456e` adapter on the current owner both preserved Turn reads and refused unnegotiated cancellation before recording a key. Bare v1 on the writable owner refused a forged Turn cancellation while applying a listed Process cancellation and serving its settlement. A target-aware connection on the read-only owner observed its Turn running and completed.
- [x] The [stock Turn workflow](../../../examples/sdk-client/test_owner_turn.py) held a provider request open while Rust and MCP read the same running Turn. Both read the completed public answer from that Turn's journal and its `unbound` admission. A fresh connection using the saved version returned `unchanged`. Session replacement interrupted the pending MCP read and retired the original binding. The provider received exactly the two explicit prompts with model tools off.
- [x] A Unix-owned Agent admitted a Turn through its original Actor and provider with binding revision 1. Native activation then selected a different candidate at binding revision 2. On cold reopen, the stock Linux owner served the original immutable revision, digest, binding revision and retained answer to both the Rust observer and MCP Inspect. A conditional read of the saved version returned `unchanged`. The bare v1 Control upgrade refused the historical Turn. An attempt to reopen a separately owned child under the Unix Actor also failed the existing Session owner check.
- [x] Revoking either the Agent ACL through the native Session/branch API or membership of the Turn's original source woke an outstanding 30-second comparison. Both reads returned a denial within the five-second test bound. Regranting access made the saved version stale. The Store's existing admission/reopen regression and original Queue driver regression passed, including observing the old Turn after activating a different revision for later work.
- [x] Against the published `a61c786` owner, the new adapter declined Turn selection. The published adapter on the new owner continued to expose its selected alarm and refused Turn reads and cancellation. The current owner without the Turn flag refused a raw read of its own Turn. With a Turn and alarm selected on an enabled owner, the two exact refs were readable, only the alarm was cancellable, and a forged Turn cancellation left no receipt.
- [x] Locked/offline with plain `cargo`. Passed 64 schema-enabled Control tests, 54 Rust client checks including doctests, 27 MCP server and seven result-schema tests, 12 CLI host Control integrations and 13 native socket tests. The Store membership integration passed. The stock alarm and 32,771-byte finite Process/Graph workflows passed on the rebuilt owner. Strict Clippy passed for the full CLI, client, Control, MCP and observer example. Store library Clippy passed with the previously recorded `large_enum_variant` lint allowed. Web-only and MCP-server-only CLI builds checked with their existing unused-code warnings. CLI schema comparison found exactly the two new flags across the same 264 commands (1,792 flags). Scoped rustfmt and whitespace checks passed.

- [x] The [stock alarm workflow](../../../examples/sdk-client/test_owner_alarm.py) exercised both settlement orders. MCP cancelled a waiting alarm, Rust recovered and replayed the identical receipt, and conditional Rust and MCP reads observed `cancelled`. For a completed alarm, an old revision conflicted without consuming the key. The current revision yielded a durable rejection, and the Job stayed `completed`. The provider ran once for the parent Turn. A private relay then dropped a committed native cancel reply before MCP could read it. MCP reported `unknown_outcome/unknown` and recovered the identical receipt on the same session. The relay counted one native submission for that lost reply.
- [x] With model tools off, cold observation-only reopen recovered the cancellation receipt and both alarms' states. A socket offering only watch lifecycle refused an alarm cancellation. The original native upgrade refused source cancellation. A current Work connection selected both a watch and an alarm, cancelled each under a separate key and observed both terminal states. A real sibling stayed waiting after an unsupported call with no receipt. With `0f0472d` as either the adapter or the owner, MCP exposed only the targets supported by both ends. Its owner also read the saved cancellation receipt and terminal state after downgrade.
- [x] All six Store source tests passed. The due tick and cancellation raced on a barrier, leaving one settlement Event, revision 2 and a receipt matching the winner. Fresh cancellations failed under revoked or reissued Control and a stale writer. An exact replay retained its receipt under View. The foreground clock regression covered retirement and reattachment. The original Queue driver also settled an alarm while its provider was parked.
- [x] Locked/offline with plain `cargo`. Passed 54 Rust client tests including doctests, 27 MCP server and seven result-schema tests, 19 all-feature host library tests, two host Service integrations, 12 CLI host Control integrations and 13 native socket tests. The stock directory watch workflow and the 32,771-byte finite copy with Process/Graph stdin, cancellation and reply loss passed. Strict Clippy passed for the full CLI library and binary, all-feature host library, Rust client, MCP and the alarm example. Store library Clippy reported the existing `large_enum_variant` in `ObservationValue` and passed with that lint allowed. Web-only and MCP-server-only CLI library and binary checks passed with existing unused-code warnings. Scoped rustfmt and Git whitespace checks passed.

- [x] In the [stock alarm workflow](../../../examples/sdk-client/test_owner_alarm.py) Rust and MCP recovered a registration after the MCP reply pipe closed. Both waited on the same version and observed the original clock change the Job from `waiting` to `completed`. A replaced Session retired an outstanding wait. The fixture provider ran once for the explicit parent Turn. A foreign Turn, a missing Turn and `wake: true` failed without a receipt. MCP refused an unselected sibling and a directory watch as alarm targets.
- [x] A private Unix relay dropped the successful native registration response before MCP received it. Exactly one registration reached the owner. MCP reported `unknown_outcome/unknown` and recovered the identical receipt through `aw_operations_get` on the same connection. On `0f0472d`, a mixed selection allowed observation of both the alarm and directory watch and cancellation of the watch.
- [x] With model tools off, a registration-only stock owner issued an alarm and refused its status. Reopening the same Session with observation alone recovered the original receipt and the clock’s completed state. The original v1 upgrade refused alarm status. On a mixed-source attachment, moving the granted file root left alarm status readable. The published `fad4638` adapter omitted the new constructor on the current owner. The current adapter on the `fad4638` owner omitted registration, refused alarm status selection and could recover the saved receipt.

- [x] SQLite rejected status after the registering caller lost Control, after that grant was reissued and after writer epoch turnover. View still permitted original receipt lookup. The [finite consumer](../../../examples/sdk-client/test_owner_copy.py) copied 32,771 bytes and exercised Process/Graph stdin, cancellation and lost replies. The [directory consumer](../../../examples/sdk-client/test_owner_changes.py) passed registration, delivery, withdrawal, conditional status and retained replay.

- [x] Locked/offline with plain `cargo`. Six Store source tests, two host Service tests, the parked foreground clock regression, 64 schema-enabled Control tests, 54 Rust client tests including doctests, 27 MCP server tests and seven result-schema tests passed. The full CLI passed all 12 host Control integrations, 13 native socket tests and the Linux inventory check (264 commands and 1,790 flags). Strict Clippy passed for the full CLI library and binary, the Rust client, Control and MCP libraries and tests, and the alarm example. Web-only and MCP-server-only CLI builds checked successfully with their existing unused-code warnings. Changed Rust files passed rustfmt and the patch passed Git whitespace checks.

- [x] The [stock Linux workflow](../../../examples/sdk-client/test_owner_changes.py) lost the selected MCP Work enable reply, recovered the applied generation from another connection and matched the real create Event ID to one recipient EventInput with no path payload. Rust withdrew delivery, then replayed the original enable key without rearming. A disconnected SQLite consumer caught up on the rename from its saved checkpoint. A sibling one-shot admitted one occurrence. The fixture provider saw only `read` and ran once for the original Turn.
- [x] A private Unix relay dropped the committed native replies for both enable and withdrawal. It observed one dispatch per key. On the same MCP session, Work reported `unknown_outcome/unknown`, recovered both original updates and replayed a subsequent create. The published `22fda36` owner with the new adapter, and its adapter with the new owner, retained watch replay and omitted the new write from their MCP catalogs.
- [x] Cold reopening the issuing Session with socket writes disabled retained the original receipt and delivered the rearm coverage marker and a subsequent change once each. Removing the native read grant withheld protected replay and denied a fresh subscription without consuming its key. The socket refused a wildcard, a guessed source, a foreign recipient and reuse of an accepted key with changed parameters. On a cold downgrade, the `22fda36` owner could still read the newly written subscription receipt.

- [x] The Store regression interrupted the second recipient input in one batch. The partial admission rolled back and the file facts remained available. Reopening recovered both inputs once under the original grant. A generic scheduler could not run the watch-owned rule. Reusing a key or taking over an active generation across different delivery owners conflicted. A quiet subscription advanced past unrelated Events. All five source-owner tests passed, including stale-writer rejection on an empty retry tail. Five existing keyed Event, legacy delivery and placement regressions passed.
- [x] Locked/offline with plain `cargo`: 64 schema-enabled Control tests, 54 Rust client tests including doctests, 27 MCP server tests and seven result-schema tests passed. The CLI passed 12 host Control, 23 Jobs, 13 native socket and five MCP Inspect/resource/Tasks tests. Its Linux inventory checked 264 commands and 1,786 flags. Web-only and MCP-server-only binary checks passed with the existing unused-code warnings. The native watcher rearm, original Queue-driven subscriber and SQLite consumer interruption regressions also passed. Strict Clippy passed for Control, client and MCP (all targets), host, the full CLI library and binary, and the Rust consumer example. The Store library passed with its existing `large_enum_variant` on `ObservationValue` allowed. Changed Rust lines passed rustfmt and the patch passed Git whitespace checks.

- [x] On the running Linux owner, the [Rust and MCP workflow](../../../examples/sdk-client/test_owner_changes.py) compared an unchanged watch, waited on its version and lost the MCP Work cancellation reply. Lookup recovered the applied receipt. Independent Rust and MCP reads observed the same cancelled Job. A second watch kept recording until Rust retired it. Both readers could replay the first watch’s earlier rename, including a SQLite consumer reconnecting after cancellation. Replacing the Session fenced pending status and Event reads on the old attachments.
- [x] A private socket relay dropped the owner’s successful reply to `jobs.cancel` before MCP received it. Exactly one cancellation reached the owner. Work reported `unknown_outcome/unknown`, then recovered the original receipt through `operations.get`. The idle owner’s inotify descriptors returned to baseline within five seconds. A stale revision left its key absent. Reopening the same Session recovered the cancelled Job, receipt and earlier create Event. After removal of the native read grant the socket refused status and fresh cancellation, withheld protected replay and still allowed lookup of the committed receipt. The Store regression also refused cancellation under a replaced writer epoch.
- [x] The watch socket refused `jobs.get` and fresh `jobs.cancel` for a real alarm and one-shot file condition on the same Turn. Both cancellation keys stayed absent. The [finite workflow](../../../examples/sdk-client/test_owner_copy.py) copied 32,771 bytes and exercised Process and Graph input, cancellation and ACK after lost replies. Using the published `b6db55c` owner with the new adapter preserved finite cancellation and directory replay.

- [x] Mixed-version negotiation on the rebuilt owner. Original v1 `attach_control` kept Event replay and omitted cancellation on the watch-only owner. A submitted watch cancellation was refused before starting and left its key unused. The target-aware MCP Work attachment to that same owner could cancel and observe the selected watch. With the native greeting’s new capability omitted, the current SDK selected `attach_control` and replayed the retained create.
- [x] plain `cargo` with `--locked --offline` passed the 64 schema-enabled Control tests, 54 Rust client tests including doctests, 27 MCP server tests and seven result-schema tests. The CLI passed 12 host Control and 23 Jobs integration tests, 13 native socket tests, five MCP Inspect/resource/Tasks tests and the Linux inventory (264 commands, 1,786 flags). The native watch rearm and SQLite consumer interruption regressions passed. Strict Clippy passed for Control, MCP, the Rust client, the host library, the full CLI library/binary and the consumer example. Both reduced CLI builds (web only and MCP server only) passed with existing unused-code warnings. Strict Store Clippy reported the existing `large_enum_variant` on `ObservationValue` in `observation.rs`. The Store passed with that lint allowed. Scoped rustfmt and Git whitespace checks passed.

- [x] Attached directory watch registration on Linux x86_64. In the [stock workflow](../../../examples/sdk-client/test_owner_changes.py), the provider saw only the selected native `read` tool. Rust registered a recursive watch on the existing Turn, repeated the same key and recovered the same Job and checkpoint. MCP Work registered a second watch with finite writes disabled and its reply pipe closed. Independent lookup and keyed replay agreed. SQLite and MCP Inspect consumed the same rename. A missing or foreign Turn, a one-shot predicate and a wake request left no registration receipt.
- [x] A private socket relay forwarded exactly one registration to the stock owner and dropped the successful native reply before MCP received it. Work reported `unknown_outcome/unknown`. On reconnect, `operations.get` returned the full original Job, Turn, condition, subject and starting checkpoint. After a cold restart with replay alone, the same receipt led to `rescan_required`. Removing the native read grant removed constructor discovery and denied a fresh key without a receipt. The prior model-created watch workflow and the finite [32,771-byte copy, send, cancel and ACK workflow](../../../examples/sdk-client/test_owner_copy.py) also passed.

- [x] plain `cargo` with `--locked --offline` passed 64 schema-enabled Control tests, 27 MCP server tests and seven MCP result-schema tests. The original native watch rearm and SQLite interrupted-page regressions passed. The CLI passed 12 host Control integrations, five MCP Inspect/resource/Tasks tests, the native read allowlist regression and its inventory check (264 commands, 1,786 Linux flags). Strict Clippy passed for Control and MCP with all targets, the full CLI library and binary, and the Rust consumer example. The web-only and MCP-server-only CLI builds passed with existing unused-code warnings. Scoped rustfmt and Git whitespace checks passed.

- [x] HP-4 directory watch replay on Linux x86_64. The [stock workflow](../../../examples/sdk-client/test_owner_changes.py) registered two directory watches on one original Turn. The Rust SQLite consumer disconnected, resumed, and committed both ends of a rename with its checkpoint. MCP Inspect replayed the identical immutable rename from that checkpoint and completed receipt lookup during a bounded read. The socket refused a wildcard and a guessed source. A checkpoint from the second watch returned `checkpoint_stale`. The selected MCP connection refused that second watch even with its own valid checkpoint. Replacing the Session fenced an outstanding 15-second read within the fixture’s five-second deadline, and the application database retained its last committed state. The consumer reports an empty page even when the owner reseals its cursor with a fresh token.
- [x] A separate stock run confirmed that the default socket omits and refuses watch replay for a registered watch. Restarting with the original Session and read grant returned the same registration and `rescan_required` from its registration checkpoint. Attached Work with writes disabled read that same gap. Replacing the tool root at the same path left the registration visible through `operations.get`, but the baseline was denied, a saved checkpoint returned `authorization_unavailable`, and MCP declined to select the stream. The existing finite [stock workflow](../../../examples/sdk-client/test_owner_copy.py) also passed, including the 32,771-byte binary copy, keyed stdin, cancellation and lost replies.

- [x] Rust/Cargo 1.95.0, locked/offline with plain `cargo`. Control passed 64 schema-enabled tests and MCP passed 27 server tests and seven result-schema tests. The SQLite consumer’s interruption/replay regression passed, as did the two focused Store tests for scoped checkpoints and protected directory changes. The full CLI passed 12 host Control and 23 Jobs integrations (including ignored cases with the real binary copy), 13 native socket tests and five MCP Inspect/resource/Tasks tests. The inventory passed with 264 commands and 1,784 flags. Strict all-targets Clippy passed for Control and MCP, and strict Clippy passed for the full CLI library and binary. The changed Rust files passed scoped rustfmt and the patch passed Git whitespace checks. All-feature Store/host library Clippy passed with `clippy::large_enum_variant` allowed. Enforcing that lint reported the existing `ObservationValue` in `crates/aw-store/src/observation.rs`. The web-only and MCP-server-only CLI builds checked successfully with existing unused-code warnings.

- [x] On Linux x86_64, the [stock owner workflow](../../../examples/sdk-client/test_owner_copy.py) ran separate stdin-only, cancellation-only and default ACK-only MCP Work clients against one fully enabled owner. A Process and Graph node each consumed exactly one UTF-8 line and EOF. The Graph echoed its line and an EOF marker through `jobs.read`. After the MCP client lost its stdin, cancellation and ACK replies, the saved keys recovered the original receipts. Conditional `jobs.get` observed Process completion and Graph cancellation. The Rust output copy matched all 32,771 bytes. A Session reset fenced fresh writes on a previously attached Work client.
- [x] Two external Rust runs attached directly with `Client::into_control`, wrote text and EOF, recovered equal typed receipts and observed cancellation settle on a Process root and a Graph root. A transient private socket dropped successful native stdin and cancellation replies before MCP received them. MCP returned `unknown_outcome/unknown`, the original receipts were `applied`, the child consumed the exact text, and the trace contained one write and one stop. A pending write to a non-reading child retained `unknown` through owner shutdown.
- [x] With native Bash and `process.input` granted, stock socket discovery exposed ACK alone by default and only stdin under `--server-control-writes jobs.send`. Guessed writes and unselected credited reads were refused before dispatch. Rejected operation keys remained absent. The socket refused Turn/source cancellation and Queue input. The stock CLI refused unknown and duplicate write selections.
- [x] Rust/Cargo 1.95.0, locked and offline with plain `cargo`. The Control suite passed 64 tests, the Rust client 54 including doctests, and the MCP server 34 including result schemas. The CLI passed 23 Jobs integration tests including the real copy executable, 12 host Control tests, 13 native owner tests, five MCP Inspect/resource/Tasks tests and the CLI inventory test (264 commands, 1,782 flags). Strict Clippy passed for the Control, client and MCP targets and the full CLI library/binary. Web-only and MCP-server-only CLI builds checked successfully. The web-only cut emitted unused-code warnings in `web/delegation.rs`, and both cuts warned about `Host.config_path` and `Service::authorize_decision`. Scoped rustfmt and Git whitespace checks passed.

- [x] HP-4 attached MCP Work on Linux x86_64. The [stock owner workflow](../../../examples/sdk-client/test_owner_copy.py) copied 16,384 bytes over the CLI bridge. Work then received 128 UTF-8 bytes and 129 base64-encoded raw bytes on the same Process stdout stream. The application committed those bytes and its ACK key to SQLite, closed its MCP reply pipe and sent a keyed ACK through byte 16,641. Inspect recovered the original applied receipt. Direct Rust resumed with an ordinary lookup, verified the key, node, stream and boundary, and copied the remaining 16,130 bytes. The offline export matched all 32,771 bytes. After a Session reset, a previously attached Work client received `unavailable/not_started` for a new ACK.
- [x] A separate stock run dropped the owner’s successful reply to a credited read and to a keyed ACK before the adapter received either. MCP reported `unknown_outcome/unknown` in both cases. Explicitly repeating the same 17-byte range returned the original bytes. The owner received exactly one ACK, and `aw_operations_get` recovered it as applied. With tools off, a real MCP 2026-07-28 Work connection advertised four inspection tools. Guessed output reads, ACK, send and cancel calls were refused.
- [x] Using plain `cargo` with `--locked --offline` and the existing cache, all 34 `aw-mcp` server tests passed. All 23 `jobs_list` integration cases passed with the real copy executable and ignored tests enabled. The five CLI Inspect/resource/Tasks tests and the full CLI inventory regression passed (264 commands, 1,780 flags). Strict Clippy passed for the MCP server library/tests and full CLI library/binary. Durable-only and MCP-server-only binary checks passed with two existing unused-code warnings. Scoped rustfmt and Git whitespace checks passed.

- [x] HP-4 attached MCP Inspect on Linux x86_64. `python3 examples/sdk-client/test_owner_copy.py --aw target/debug/aw --copy target/debug/examples/copy_finite` passed. On one MCP 2025-11-25 connection, a finite Job listing completed while a conditional `jobs.get` awaited Process progress. Rust acknowledged 16 KiB, MCP recovered that original receipt and read the next 257 bytes. Inspect refused `for_ack` and a guessed ACK. The owner also refused to acknowledge the inspected bytes. The final export matched all 32,771 bytes. Resetting the shared Session fenced both existing and fresh attachments to the retired Agent.
- [x] Separate stock checks verified MCP 2026-07-28 discovery on a tools-off owner (four tools, guessed output reads refused), and owner replacement at the same socket, Store and Agent ref. A held MCP session refused the restarted owner on two successive reads, while a new MCP session using the saved Agent ref succeeded.
- [x] `cargo test --locked --offline` passed all 64 `aw-control --features schema` cases and 34 `aw-mcp --features server` cases. The full CLI passed all five `mcp_cli::inspect_tests` (including resources and Tasks) and the CLI inventory/stack regression. Corrected the embedded Router fixture’s expected `jobs.list` and the Linux CLI inventory (264 commands, 1,779 flags). Strict Clippy passed for Control, MCP library/tests and the full CLI library/binary. Durable-only and MCP-server-only CLI checks passed with the two existing unused-code warnings. The optional Linux `aw-client` dependency stays out of client-only MCP and the kernel. Scoped rustfmt and Git whitespace checks passed.

- [x] HP-4 same-user attachment on Linux x86_64. The [stock owner workflow](../../../examples/sdk-client/test_owner_copy.py) started a real Process, listed it under its Turn, and observed settlement with conditional `jobs.get`. Direct Rust read and acknowledged the first 16 KiB. The stock `aw attach` bridge resumed the same copy and its offline export matched all 32,771 bytes. Partial export was refused. A raw `jobs.cancel` received `unsupported/not_started` and left its key absent from `operations.get`. Resetting the shared Session invalidated both an open attachment and a fresh request for the previous origin. With `--server-control` omitted, a separate stock owner served v1 snapshots and declined Control discovery and attachment.
- [x] With the existing build cache, the full CLI and `copy_finite` built. The `aw-client` suite passed 54 tests, the native owner suite 13, headless framing 10, and the persistent fork regression passed. The `jobs_list` target passed all 23 with the real copy executable and ignored cases enabled. Strict Clippy passed for the full CLI library and binary, all-feature host library, client library and local client test target, and the copy example. Both web-only and client-only checks succeeded. Strict client-only CLI Clippy still reports the existing unused `Host.config_path`, unused `Service::authorize_decision` and derivable `OwnerCliArgs::default`. Scoped rustfmt and whitespace checks passed.

- [x] HP-4 resumable finite output on Linux x86_64. The built `copy_finite` executable copied a real Process's 32,775 raw bytes (three pages) through the original stdio Control owner. Losing the first applied ACK reply led to a lookup of its original key. A second invocation used `--pages 2` and resumed at byte 16,384. Losing the last request before dispatch left the final key absent. A normal reconnect refused a fresh mutation, and explicit `--retry-ack` submitted the identical key, node, stream and boundary. After the JobManager exited, the example recovered the final receipt from the reopened Store. Offline export refused the partial copy and reproduced every byte of the complete stream.
- [x] `cargo build --locked --offline -p aw-owner-client-example --example copy_finite` passed. With `AW_COPY_FINITE_EXAMPLE=$PWD/target/debug/examples/copy_finite`, `cargo test --locked --offline -p aw-cli --features client,mcp-server --test jobs_list -- --include-ignored` passed all 23 tests. Strict Clippy (`--no-deps -- -D warnings`) passed for the example and `jobs_list` targets. Scoped rustfmt and Git whitespace checks passed.

- [x] HP-4 binary output on Linux x86_64 with persistent SQLite. Under `cargo test --locked --offline -p aw-cli --features client,mcp-server --test jobs_list`, all 22 Jobs tests passed. A real shell wrote `ff 00 e2 82 ac 80`. Rust read from inside the UTF-8 scalar, ordinary text refused the full range, and MCP Inspect returned all six raw bytes as `/wDigqyA`. Crediting two raw bytes refused an ACK through four. The two clients continued the same prefix across text and base64 and recovered the final ACK after cold reopen.
- [x] The built `aw` executable advertised base64 on a standalone Work MCP reader. Two `aw rpc --agent-stdio` launches bound to that SQLite Session checked discovery. With tools off, the hello disabled base64 and `system.describe` omitted the reader. With Bash selected, both were available. The SDK suite (53, including doctests) passed. With an older greeting, it refused binary locally and completed a text read on the same pipe.
- [x] All-feature Control tests (64) and the native adapter’s `finite_job_ack`, `finite_job_read`, and `job_payloads` targets (8) passed. MCP server (27) and result-schema (7) tests passed. A bound reader limits its advertised input schema to the representations and delivery modes it supports. The CLI `host_control` target passed 12 tests. The default `aw-control` package still has zero normal dependencies under `cargo tree --locked --offline -p aw-control --no-default-features --edges normal`.
- [x] Strict Clippy (`--no-deps -- -D warnings`) passed for the Control, client, MCP, Tools adapter and host libraries and for the CLI library, binary, `jobs_list` and `host_control` targets. All 23 changed Rust files passed scoped rustfmt, and the patch passed Git whitespace checks.

- [x] HP-4 portable ACK on Linux x86_64 with persistent SQLite. The CLI `jobs_list` and `host_control` targets passed 21 and 12 tests under `cargo test --locked --offline -p aw-cli --features client,mcp-server`. The Graph ACK workflow also passed separately after tightening its over-ACK assertion. It exercised an Inspect client that read all six Graph stdout bytes and refused `for_ack: true`. Work delivered the first three and a Through of six returned a failed receipt. Through of three recovered across a broken stdio reply and MCP lookup. Finish discarded unread stderr for that consumer. The native owner retained its own bytes, then released the stream. Fresh attached Rust recovered both receipts after Job retirement and cold Store reopen.
- [x] `cargo test --locked --offline -p aw-control --all-features -p aw-client` passed 116 tests including doctests. MCP server library and result-schema tests passed 27 and 7. These cover exact-node and receipt correlation and the connection-specific read schema.
- [x] A standalone Work MCP server drove a real shell Process with UTF-8 stdout. Inspection earned zero credit. Replaying a credited page, acknowledging its four bytes, looking up the key, terminal Finish and replaying the native producer’s output all passed.
- [x] The all-feature native manager consumer regression passed, including rejection of a staged delivery or ACK after the original Job id was reused. The native `finish` filter passed 11 tests. The adapter’s `finite_read` filter passed its independent read/ACK grant regression, and `--test finite_job_ack` passed all 5 native control tests. Strict Clippy passed for Control, client, MCP, native Tools and adapter libraries, as well as the CLI library, binary and Jobs/host integration targets. Scoped rustfmt passed for all 32 changed Rust files.
- [x] Three focused SQLite Store tests passed for ACK, send and cancel. Changing the writer after an ACK claim prevented dispatch and left its outcome unknown on lookup. Both published finite-send outcome encodings passed a separate persisted-format regression. All-feature Store and host checks passed. Strict library Clippy reported only the existing `ObservationValue` at `crates/aw-store/src/observation.rs:24`; the run with `-A clippy::large_enum_variant` passed.

- [x] HP-4 portable finite send on Linux x86_64, Rust 1.95, persistent SQLite. `cargo test --locked --offline -p aw-cli --features client,mcp-server --test jobs_list --test host_control` passed 20 Jobs and 12 host tests. Real Process and Graph-node writers received UTF-8 exactly once, then EOF. An attached client lost the write response, MCP recovered it, a changed payload conflicted, and withdrawing `process.input` denied fresh input. `jobs.get` and `jobs.read` observed settlement and exact output. After retirement and cold Store reopen a fresh attached client recovered both the send and cancellation receipts.
- [x] The native adapter passed the `finite_send` (5), `finite_cancel` (8) and `finite_job_ack` (5) workflows. Dropping the reader executor after enqueue preserved the writer's original reply on the Process executor. The standalone Work MCP binary with a local provider and disposable Store passed stale revision, exact-key recovery, separately keyed EOF, settlement and exact output. Discovery omitted the send tool with Bash and no stdin grant, and with the grant and no shell producer.
- [x] Focused SQLite Store tests `interrupted_graph_node_input_reopens_without_redelivery_or_stored_stdin` and `host_turn_children_recheck_origin_target_and_publication_before_disclosure` passed (2/2). Revoking and regranting either Control or the original Turn's disclosure while waiting denied a fresh claim and left its key unused. An unconfirmed claim survived reopen, and the database contained neither the raw input nor the caller's raw key. Withdrawing original Turn View while retaining Agent View denied exact replay, changed-input replay and reuse of the key by another method.
- [x] Control and attached client tests passed (115 including doctests), as did MCP's server (27) and result-schema tests (7). The full CLI taxonomy test passed with the new opt-in. Strict library Clippy passed for Control, client, MCP, Agent core and Tools adapter, and for the CLI library, binary and consumer test targets. All-feature host and Store Clippy passed with `-A clippy::large_enum_variant`. With that lint enforced, the sole diagnostic was the pre-existing `ObservationValue` at `crates/aw-store/src/observation.rs:24`. Scoped rustfmt passed on all 41 changed Rust files present at this checkpoint, and the patch passed `git diff --check`.

- [x] HP-4 portable finite cancellation on Linux x86_64 with persistent SQLite (Rust 1.95). `cargo test --locked --offline -p aw-cli --features client,mcp-server --test jobs_list --test host_control` passed 19 Jobs and 12 host tests. The attached client lost a Process cancellation reply, recovered it through MCP and replayed the same receipt. A live Graph denied a fresh request after `jobs_cancel` withdrawal, then accepted it through MCP after regrant. Conditional `jobs.get` observed settlement for both. Both receipts survived Job retirement and cold Store reopen.
- [x] `cargo test --locked --offline` passed for `-p aw-control --all-features -p aw-client` (114 including doctests), `-p aw-mcp --features server --lib --test control_result_schema` (27 library, 7 schema), the adapter’s `finite_cancel` library filter (8) and `finite_job_ack` integration (5). The Store’s `host_turn_children_recheck_origin_target_and_publication_before_disclosure` passed, including writer loss and return and interrupted cancellation returning `unknown` without redelivery.
- [x] The standalone `aw mcp serve --stdio --mcp-profile work` binary used a disposable SQLite Session and local synthetic provider to start a real shell Process. A stale sequence produced the same rejected receipt on replay. A fresh key returned `applied`, `aw_operations_get` recovered it, and `aw_jobs_get` reported `settled: true` with state `cancelled`.
- [x] Strict library Clippy passed for Control, client, MCP, Agent core and Tools adapter. The CLI library and the `jobs_list` and `host_control` integration targets passed with `--features client,mcp-server --no-deps -- -D warnings`. All 25 changed Rust files passed scoped rustfmt and the patch passed `git diff --check`.
- [ ] All-features Store/host strict library Clippy stops at the pre-existing `large_enum_variant` on `ObservationValue` in `crates/aw-store/src/observation.rs:24`. The same command with `-- -D warnings -A clippy::large_enum_variant` passed. The enum and its payloads match the December 6 handoff.

The HP-1 native operations, attached stdio, original-operation lookup and exact
Turn/result observation have focused runtime coverage below. Full foundation runtime gates remain open; these checks
do not establish complete SDK/MCP parity or live revision activation.
The foundation reuses V1/V2/V7 plus the existing native composition scenario in V3.
V4–V6 qualify later implementations when present; no separate evidence framework.

- [x] **V1 Shared operations (exact Turn), `6fc77fa`:** `cargo test --locked --offline -p aw-cli --all-features --test host_control` passed. MCP cancelled a running Turn; stdio and the attached SDK replayed the same receipt, including after route withdrawal. Native, stdio, attached and MCP observed the same cancelled Turn with provider uncertainty; one Control was recorded. Strict fixture Clippy passed. This does not qualify finite Jobs or the full HP-3 create/activate path.
- On `6fc77fa`, MCP returned a limit error for a 20 KiB newline-only Turn answer that fit its complete result budget. The shared fitter now distinguishes escaped payload from block metadata and counts serialized sizes without a temporary payload buffer. Locked/offline MCP (23), protocol (12), CLI `host_control` and strict affected library Clippy passed. External dotlink opt-ins were not run.
- `59a5401` — Historical binding: `harnesses.for_turn` exposes the original authorized admission without reading the answer or inferring a pin for legacy Turns. Attached Rust saw R1 after R2 activation; MCP saw the active fourth Turn’s generation 9. Locked/offline: CLI `original_root_driver` and `host_control`, Store `harness_binding::tests` (4), Control all features (16), strict affected library Clippy and minimal Control check passed.
- `f947f98` — Candidate discovery: `harnesses.list` pages the caller's revision/digest pairs at one authorized Agent. The existing SQLite custody test passed with the vault unavailable and refused continuation after membership revocation. Locked/offline `aw-control --all-features` (16), attached `control` (6), MCP server lib (23) and CLI `host_control` (1) passed. No schema change or new activation path.
- [ ] **V2 Live revision lifecycle:** R1/R2, stale CAS, exact custody, revocation and restart/unavailable dependency.
  - `8e45068` — On `1487ea8`, restoring SQLite during native Strategy validation let the stale receiver publish the first State-bearing binding. The binding transaction now checks the prepared receiver’s Process and binding generation. The existing Host State scenario leaves both Store and receiver unbound, then reopens and runs the fresh counter. Locked/offline: Host `harness`/`harness_admission` (4), Store `--all-features --lib harness` (9), CLI `original_root_driver` (1), strict affected Clippy and no-default Store/Host checks passed. No durable State recovery or schema change.
  - `0f16a14` — In-place SQLite restore: on `042d644` the pre-restore Agent claimed a Pending Input under its unchanged pin. Native Turn admission, Queue claim and receiver setup now require the journal’s original Store Process. Reloading the old installation with a fresh journal refused; the Input stayed Pending and its private State stayed at 101. Locked/offline: Host `harness_admission` (2), Store `--lib harness` (9) and `--test store queue_` (8), Core lib (155 passed, one ignored), CLI root driver and subagents (18), strict affected Clippy and minimal Core/Store check passed. No durable value or schema change.
  - `ac803bd` — Fixed side/title Prompt projection also uses the journal’s captured Process: `0f16a14` still allowed the old receiver to project context before auxiliary intent. SQLite now checks this at original context reads and Turn admission, including fixed hosts, without changing settlement. Locked/offline: Host `harness_admission`, Store `native_`, `context_flow` and `queue_`, CLI Actor owner and root driver (104 passed); strict Store test/CLI library Clippy and minimal Store check passed.
  - `25e200d` — Cold State recovery: a fresh allocation under the same durable graph no longer makes a receiver ready. After SQLite reopen the original Input stayed Pending; the binding and both values were unchanged. Stateless restore and warm activation still passed. Locked/offline Host harness/admission (3), Store harness (9), CLI lifecycle (4) and strict affected Clippy passed. No durable value recovery yet.
  - `544b589` — The Store checks the receiver’s installed harness in the Queue claim transaction. A journal-only reload leaves the Input pending for the prepared owner. Locked/offline: CLI root-driver regression, 49 Actor owner tests and Host `harness_admission` (reopen and account revocation) passed; strict Store/CLI library Clippy passed. This is not active revision overlap.
  - `97db11d` — Driver startup checks the installed pin before attaching a wake or publishing an owner. Missing preparation returns `Unavailable`; the same pending Input runs on the prepared receiver. Locked/offline: `aw-cli --lib agent_lifecycle::` (4), Host `harness_admission` (1), strict Store/CLI library Clippy passed.
  - `9f2914d` — Current admission reads the selected revision and generation once. Historical reads resolve their recorded selection, not today's default. `da66c63` corrected the schema 62–66 migration fixtures. Store `--all-features --lib harness` (8), native reopen, root driver and strict Store test Clippy passed.
  - `f0f2f5d`, `a71cc57` — Side/title work pins its admitted source branch, head and revision even if the original journal advances its own cursor. Stale output is withheld; paid usage settles. Side/title and Summary now share the current native-scope check. Store `--all-features --lib --test store auxiliary` (5), `--lib native_summary_retains` (1) and strict Store test Clippy passed. No change to activation quiescence or recovery.
  - `20ab4fc` — Native side/title calls admitted under R1 may finish on R1 after R2 activates. Fresh calls require the current binding; fixed, legacy and older pending calls still block activation. The existing Store scenario covers successful R1 delivery, revoked R1 output with paid usage, and a fixed call racing the binding commit. Locked/offline Store `auxiliary`, `harness`, `native_summary_retains` and Host `harness_admission` passed; strict Store test Clippy passed. Turn overlap and retirement remain open.
  - `aa98f51` — Native Summaries can span one replacement using their original ContextFlow admission. R1 hooks finished after R2 installation; a fixed call blocked commit and an interrupted call blocked the next replacement until recovery without replay. Locked/offline Store `native_summary_retains`, `quiescence_upgrade`, `harness`, `--test context_flow` and Host `--features service,harness --test harness_admission`: 44 passed; strict Store test Clippy passed. Ordinary Turn overlap and parked Hook retirement remain open.
  - `ba29731` — Turn Prompt delivery rechecks the original harness, context and provider before each interested Hook; a changed pending capture cannot reach a later callback. Reproduced in the existing Core `auxiliary` and Store `context_flow` scenarios; both now reject before Turn admission. Locked/offline Core `--no-default-features --lib` plus `accounts`, `auxiliary`, `context_flow`, `typed_hook_pipeline`, Store `context_flow` and CLI `original_root_driver`: 237 passed, one contention measurement ignored. Strict affected Core/Store Clippy passed. Ordinary Turn activation still requires quiescence; a parked Prompt is not an admitted Run.
    `9f6d9d1` — Store capture, admission and identity-aware reads reuse the pending blocks from the authorization transaction, not a second load or a cache. Store `--all-features --test context_flow` (32), `--lib session_participation` (3), strict affected Clippy and `--no-default-features` check passed.
  - `8573a44` — A fresh Prompt cannot borrow the active Run's pin. Admitted checks use the journal cursor, exact Turn and original writer epoch without reading pending workflow bindings. Locked/offline Store `--lib harness`, Host `harness_admission`, Core `parallel_read_waves`, CLI root-driver and persistent-child scenarios: 36 passed; strict Core/Store library Clippy and minimal Core check passed. This isolates admission; it does not yet publish R2 during a busy Turn.
  - `f4b073f` — Store publication can span one ordinary first attempt on the exact replaced pin, Process and writer epoch. A restored native Turn finished on its old instructions after publication; fresh effect intents recheck candidate access, while an already-started invocation can settle after revocation. Queue and workflow custody still block replacement. Host `harness_admission`, CLI `original_root_driver`, strict Store test Clippy and minimal Store check passed. Full Store lib: 336 passed, 10 migration/version fixture failures also reproduced with the pre-change binary. Busy driver installation and parked Hook retirement remain open.
  - `f1e6668` — Store regression baseline restored: historical v34–38 tests run the actual migration steps; populated v54–60 fixtures share harness-schema cleanup. Current Store opens skip obsolete version probes. Locked/offline all-features Store lib: 346 passed, no exclusions; final ACL/Vault fixture rerun, strict test Clippy and minimal check passed. No schema change.
  - `e227e73` — The idle original driver can explicitly install a compatible, already-published successor before claiming a pending Input. No new handles, publication or replay; parked Inputs refuse. Existing Host admission and CLI root-driver scenarios exercised exact next-Turn instructions, pin and original Hook/Route. Store harness (8), CLI lifecycle (4), Host admission, strict affected Clippy and service-only Host check passed. Publication across an executing queued Input and changed-component catch-up remain open.
  - `1bacb15` — Store publication can span one local owner's queued provider call. The original Dispatching transition supplies a process-local guard; the binding CAS matches it to the accepted Queue claim, Run and journaled Input segment. A parked Prompt or a dropped future cannot publish; no new durable record or replay. CLI `original_root_driver` and `queue_cannot_reissue_a_paid_attempt_after_a_dropped_agent_future` passed, including drop between preflight and commit. Locked/offline: 49 Actor owner tests, root driver, 8 Store harness tests, Host admission and strict Store/CLI Clippy passed. Installation still requires an idle driver.
  - `2ef98cd` — The idle original driver can install a published immediate successor with changed native components through the same checked preparation as activation. In the existing root-driver scenario, absent and mismatched preparations left the Input pending; exact preparation ran it with the new Context and the retained Hook and Route. Locked/offline CLI `--all-features --lib agent_lifecycle::` (4), Host `harness_admission` (1), strict Host/CLI Clippy and service-only Host check passed. Parked Hook retirement remains open.
  - `adeac43` — A parked native Prompt still refuses Hook withdrawal. After the driver closed and preparation handles dropped, the registry retained R1 until another publication on `2ef98cd`. Quiescent withdrawal now releases both publication slots in one generation; ordinary registrations keep one swap. Locked/offline Core lib (154 passed, 1 ignored), CLI lifecycle (4), Host harness admission (1), strict Core/CLI Clippy and minimal Core check passed. Retirement while a successor still holds the original bundle remains open.
  - `23dcdb8` — Direct native hosts can stage Hook dependencies separately from fixed custody. In the existing Store side/title overlap scenario, R1 finished under its original pin, idle captures blocked withdrawal, and releasing them allowed removal while R2 still ran with the fixed base. Core lib/auxiliary, Store native auxiliary and Host harness admission: 165 passed, one ignored; strict Core/Store Clippy passed. Opaque Host preparations still retain their entire installation.
  - `7b0357c` — Hosted adoption, activation and driver preparation share the existing frozen installation `Arc` instead of cloning preparation data for custody. Host `harness` and `harness_admission`, CLI `original_root_driver`, strict Host lib Clippy and service-only check passed. Splitting checked Hook dependencies from opaque host bundles remains open.
  - `28e0709` — `FrozenComponents::from_resolved` keeps exact fixed handles without pinning the registry snapshot. The original registry refused Hook withdrawal while an idle executor retained it; after release, withdrawal succeeded and the next Turn ran on the retained Context and Route. Whole-snapshot preparations are unchanged. Locked/offline Host `harness` and `harness_admission`, CLI `original_root_driver`, strict Host Clippy (harness-only and with service) and API docs passed. General State and recovery custody remain open.
  - `af92ad9` — Declared State on either revision now blocks publication across an admitted target Turn, side/title call or Summary, including work started after preflight. Once it settles, the same key can publish. Idle activation and replay do not read State declarations; this is not a shared-service writer fence or a migration. Locked/offline all-features Store lib (347), Host `harness_admission`, CLI `original_root_driver`, strict Store test Clippy and minimal Store check passed. Next: bind compatible writers and recovery to the original scoped State owner.
  - `35ff762` — A retained Store activation may recover an existing receipt but cannot publish after Store restore or Workspace writer epoch change. A real backup/restore reproduced the stale publication; fresh same-key preparation still succeeded. Locked/offline Store all-features `--lib harness` (9), strict test Clippy and minimal check passed.
  - `0e66ff5` — The bound driver carries that preflight through native resolution and Queue admission. The worker resumes it under the original caller and Store before installing; historical replay installs nothing. Locked/offline CLI `agent_lifecycle::` (4), Host `harness_admission` (1), Store `harness` (9), strict affected Clippy and service-only Host check passed. This fences activation, not mutable State values or migration.
  - `4eabdc8` — Checked single-root selections with no incoming dependencies no longer stay alive solely through another slot's fixed custody. Host `harness_admission` reproduced a replaced Strategy pinned by the unchanged Context; after the fix the next Turn ran with that Context and serial scheduling. Host `harness`, `harness_admission` and strict harness-only / service+harness Clippy passed. Opaque bundles, fixed dependencies and alternative roots remain conservative.
  - `056da2f` — Native Tool Hooks recheck admitted Turn, context, provider and Tool authority at each delivery. In the serial/parallel scenario a second Hook previously received a withdrawn result; it now receives neither that result nor a proposal after provider revocation. Factual receipts remain intact. Core lib/accounts/context_flow/parallel_read_waves/typed_hook_pipeline/tool_loop: 247 passed, one ignored; Host `harness_admission`, Store `native_authored_read`, strict Core Clippy and minimal check passed. No new Hook execution port.
  - `3bb2393` — SQLite checks the admitted pin, writer epoch and current segment/context in one read transaction for provider and Hook disclosure. The budgeted child delegates to its original journal; other journals retain both checks by default. Store harness/ContextFlow, Core parallel reads/typed Hooks, Host admission and recursive child: 80 passed. Core/Store Clippy and minimal checks passed; CLI Clippy passed with its existing large-enum exception. No schema change.
  - `14afbab` — Tool dispatch rechecks admitted Turn access after `ToolStarted`, including each parallel callback and authored Read child. Revoking harness access at the last intent left the expected interrupted receipts and zero effects in serial and parallel execution. Core lib/accounts/context_flow/parallel_read_waves/tool_loop/typed_hook_pipeline: 247 passed, one ignored; Store `native_authored_read`, Host `harness_admission`, strict Core Clippy and minimal Core check passed.
  - `c0e256c` — Captured Tool grant evidence checks its original native issuer. Fresh remote Start refused a second Agent with identical binding fields without creating a receipt; replay after revoke was unchanged. Locked/offline Host all-features lib (16 under `umask 077`), CLI policy (4) and subagents (17), strict Core/Host/CLI library Clippy and minimal CLI check passed. The two source-process fixtures now create private roots: both pass under `umask 022`, as does strict Host test Clippy.
- [ ] **V3 Composition and state:** public native component, provenance, bounded work, shared budget and isolated state.
  - A frozen installation implements `HarnessResolver` for the original driver. Attached Rust activated R2 from an inventory containing both Hook revisions; MCP returned `unavailable` for an absent pin without changing the binding. Locked/offline: CLI all-features `original_root_driver`, Host `harness_admission` (3 passed), strict Host test Clippy and service-only check passed. No new registry or implicit resolver.
  - `661fec4` — One checked installation can prepare two revisions of the same Strategy. On `1cb0640`, the inventory was refused as a duplicate; the existing SQLite scenario now activates parallel then serial scheduling and releases the superseded Strategy after its last capture. Each candidate still requires a single pin. Locked/offline: Control and Host all-features libraries, `harness` and `harness_admission` (36 passed), strict affected Clippy and no-default checks passed. No wire or Store change.
  - `1cb0640` — Checked Route preparation reads the local Provider adapter pin and current grant from one account registration. On `f367c5f` the public composition accepted a relabeled adapter; it now refuses without calling the provider. Locked/offline: Host `harness` + `harness_admission` (4), Core all-features lib + `accounts` (173 passed, one ignored), strict affected Clippy and no-default Core/Host checks passed. This pins the adapter, not a remote model.
  - `f367c5f` — Checked native Toolset dependencies use the selected registration, not just its name. The existing SQLite counter scenario previously accepted a relabeled Tool; now it refuses and the matching pin still needs an explicit Write grant. `3f3c685` shares cached registrations across selections and registry copies. Locked/offline: Host `harness` + `harness_admission` (4), Core all-features lib + `parallel_read_waves` + `tool_loop` (195 passed, 1 ignored), strict Core/Host test Clippy and no-default checks passed. No remote Tool pins or live Tool replacement.
  - `1487ea8` — Checked native Event, EventHandler and View preparation requires the implementation revision recorded at registration, not just a matching schema. A graph relabeling the original View was accepted on `ac803bd`; the public composition now refuses all three mismatches and still runs the pinned event → handler → View. Schema-only direct registrations and durable descriptors are unchanged. Locked/offline: Host `harness` + `harness_admission` (4), Core all-features lib (155 passed, 1 ignored), Store handler delivery/replay/ACK (1), strict affected Clippy and no-default Core/Host check passed.
  - Native driver composition: `9ef156a` publishes all three leaves; `9d19ab8` pins optional implementation/interface versions independently of durable schema and Store maintenance. Checked Host preparation retains the exact Source/Sandbox/Vault implementation; a foreign, unversioned or omitted driver cannot satisfy it. Locked/offline: Host `harness` + `harness_admission` (4), Core lib (155 passed, 1 ignored), Store maintenance/signing (2), Git capture (1), CLI `native_source_rpc` (2 passed, 1 ignored); strict affected Clippy and minimal Core/Host check passed. Fixed dependencies only; no live driver replacement.
  - `cc3834a` — Fixed-host journaled Writes can snapshot and CAS an explicitly bound native State owner. SQLite reopen preserved success or reported an interrupted Write without replay after a lost receipt; withdrawal and journal replacement left the value unchanged. Core and Host share issuer/actor grant capture; replacing an equal-looking registration invalidates the old grant. Locked/offline: Core lib/journal/parallel_read_waves/tool_loop (208 passed, one ignored), Store `native_tool_ports` (2), Host lib/harness/harness_admission (18), CLI `policy_runtime` (4); strict affected Clippy and no-default Core/Host builds passed. No durable State or change to activation quiescence.
  - `6327061` — Adopted native Writes use the same port for a checked, named shared publisher directly required by the installed Toolset. SQLite recorded success, interruption without mutation after activation, then success after inspection and fresh enrollment. An unselected State and a different installation with the same digest were refused. Locked/offline: Host lib/harness/harness_admission (19, pinned `AW_GIT`/`AW_BASH`), Core lib/journal/parallel_read_waves/tool_loop (208, one ignored), Store `native_tool_ports` (2); strict affected Clippy and minimal builds passed. No migration or relaxation of the drain rule.
  - `8c8dc1f` — `Agent::allocate_state` creates a process-local publisher for one bound Agent and journal. Two Agents ran the same Write and declaration with independent values (1 and 101); enrollment refused a foreign allocation and refused it again after reopening the original Agent. The writer retains the registered owner. Locked/offline Host `harness`/`harness_admission` (3), Core lib/journal/tool_loop (183 passed, one ignored), Store `native_tool_ports` (2), strict affected Clippy and minimal checks passed. Durable State, migration and Run/revision allocation remain open.
  - `531b8a5` — Native State owners can CAS from the publisher’s exact snapshot. The public Host harness wrote one decision and refused stale and foreign snapshots; staged definition publication shares that check. Locked/offline Host `harness` + `harness_admission` (2), Core all-features lib (154 passed, one ignored), strict affected Clippy and minimal Core check passed. Process-local only; no State grant, durable values or change to activation’s drain rule.
  - `154ea3f` — Rust forks can repin one exact implementation across roots, ordered Hooks and dependency edges without publishing. Native Host activated the edited graph; attached Rust prepared and diffed its edited copy over stdio. Locked/offline `aw-control --all-features` (15), Host `harness_admission`, CLI `host_control` and strict affected Clippy passed. No wire or schema change.
- [ ] **V4 Extensions:** scoped nested calls, bounded framing, forbidden re-entry, poison/reload and unknown effects.
- [ ] **V5 Evaluation/promotion:** comparable cases, independent scorer, truthful coverage/usage, fresh policy/CAS and future rollback.
- [ ] **V6 Inference:** ordinary provider and optional revisions, factual cancellation/usage/unknown outcomes and staged integration.
- [ ] **V7 Product/efficiency:** compiled declared contracts, feature cuts, ordinary startup, public examples and targeted hot-path checks.
  - Candidate publication and readback hash the same canonical bytes they store or compare, instead of encoding a second copy. Locked/offline Control all features (16), Store `--all-features --lib harness` (9, including two-chunk custody and reopen) and strict library Clippy passed; no format change.
  - Hosted read-wave selection uses the kernel's lazy prefix rule: no suffix `Vec`, no classification for serial reads. Slice API retained. Locked/offline kernel `alloc` (35), Core `parallel_read_waves` (25), embedded lib (7), strict Core/kernel Clippy and no-default kernel with/without `alloc` passed. No timing claim.
  - `6d0b643` — The original driver takes the prepared graph, ordered Hooks and selected handles without deep-copying them. Host `harness`/`harness_admission` (3), CLI `--all-features --lib agent_lifecycle::` (4) and strict Host Clippy (all features, service only, harness only) passed locked/offline. No timing claim or change to admission.

### Documentation verification

Passed on 2026-11-28: the root README and eight plan documents, 136 local Markdown
links, eight JSON examples, fences, whitespace and final newlines. The README's four
Rust excerpts and seven shell blocks passed syntax parsing; both SVGs passed XML
checks and were rendered and visually reviewed. The README intentionally describes
the user-requested mature product; these checks do not compile the target SDK or
qualify runtime behavior. Review reconciled facade imports, original receipt/wait
semantics, MCP startup, component dependencies and native/dynamic port scope.
The graph-native follow-up adds AI-native tools and Graph execution to the README
and overview SVG. Its batch example and `jobs_*` vocabulary were checked against
the current shared schemas, Graph parser and AW adapter; no graph execution was
claimed. The final copy uses the approved “harness you can program live” headline,
links the sealed DL-150 first-principles tool design, and adds the verified
ZeroGravity/dotlink Related projects links. The first FAQ explains live authoring
by people, SDK applications and MCP agents, including iteration between turns and
retained in-flight revisions. The design link explains rationale; current schemas
and the Graph parser remain the authority for exact API spelling.
The original shell-containment note moved to the tools guide. Commit `746101e`
contains design, documentation and SVG assets only. The design base above records
the source revision used for that work.

### Initial HP-1 implementation checkpoint — 2026-11-28

Implemented in `crates/aw-host/{Cargo.toml,src/lib.rs,src/service.rs,tests/service.rs}`,
`src/main_full.rs`, root `Cargo.toml` and `Cargo.lock`. The new feature selects
the existing optional Store dependency; the lockfile adds only the existing
workspace `aw-store-api` development dependency needed by the external fixture.

The native facade delegates all six state operations to the original Store.
Canonical references use the shared ExecutionRef parser. Contexts borrow trusted
identity and current Agent/Project scope; each operation checks live Store
authority, so retained contexts do not preserve revoked access. Stdio keeps
legacy JSON decoding/projections and passes borrowed selectors to the shared
service instead of repeating canonical parsing and allocating target strings.
Checkpoint, Source and Vault ownership stays in its existing composition.

Passed with installed Rust/Cargo **1.95.0**:

| Check | Result |
|---|---|
| `cargo test -p aw-host --no-default-features --features service --offline --test service` | 1 public-consumer test: all six operations, Store agreement, stale revisions, current revocation, scope/cursor and strict reference behavior |
| `cargo test -p aw-cli --bin aw --no-default-features --features durable --locked --offline phase54_cli_tests::stdio_ -- --test-threads=1` | 3 tests: real native/stdio state agreement and public projection; existing configured Vault replay; existing source metadata/Checkpoint authorization |
| `cargo test -p aw-cli --lib --no-default-features --features durable --locked --offline headless::aw_p6_9c_protocol_tests::aw_p6_9c_strict_frame_params_and_no_raw_actor_key_grants -- --exact` | 1 legacy framing/authority-field test |
| `cargo check -p aw-host --no-default-features --locked --offline` | Passed; normal dependency tree also excludes aw-store |
| `cargo check -p aw-cli --bin aw --no-default-features --features minimal --locked --offline` | Passed |

Owned Rust formatting and scoped whitespace checks passed. Existing feature-cut
dead-code warnings remain. The repository pins **1.98.1**; that toolchain was not
available among the installed executables, so these are not pinned-toolchain
results. No new test matrix or per-accessor checks were introduced.

Commit `22bdf9d` records this initial Agent-state checkpoint. Its remaining staged
Inputs work is now covered by the next extraction below; the broader foundation
contracts and runtime gates remain open.

### Staged Inputs checkpoint — 2026-11-28

Baseline: `22bdf9d05df480a1c9fdc9562d5f3890ce18e9ad`. Commit `8c198be` records the staged Inputs extraction.

- Native `Service::inputs(&runtime)` with typed `list/add/edit/delete/send`.
- Concrete associated `InputOwner` retained across prepare/bind/stage/publication
  and rollback; existing Router and Actor service supply the live operations.
- Original Store request identities, authorization, CAS, custody and applied/
  rejected/unknown receipts retained. Exact replay precedes live-owner lookup.
- Legacy `HostAgentInputs` delegates to the facade and preserves denied-reference
  wire errors. Existing stdio parsing/projection remains in its original adapter.
- No new dependency, feature, storage migration, runtime registry or scheduler.
  The native facet borrows its Store/runtime and avoids a temporary site clone.

Owned source: `crates/aw-host/src/{lib.rs,service.rs,service/inputs.rs}`,
`src/agent_lifecycle.rs`, `tests/host_inputs.rs`; this plan records the API and
implementation status. The shared coordinator queue was not edited.

Passed with installed Rust/Cargo **1.95.0**:

| Check | Result |
|---|---|
| `cargo test -p aw-cli --lib --no-default-features --features durable --locked --offline agent_lifecycle::tests:: -- --test-threads=1` | 2 passed: native draft list/add/edit/delete/send, explicit authorized cross-Project target, original queue scope and exact legacy replay; root/child close through existing owners |
| `cargo test -p aw-cli --test host_inputs --no-default-features --features durable --locked --offline uncertain_send_retains_original_owner_and_blocks_replay -- --exact` | 1 passed: actual Store/Agent/Router/controller, route removed after resolution, real staged segment rejected, uncertain withdrawal retained as Unknown, no repeated lookup/stage/wake, authentic cleanup and one provider invocation |
| `cargo check -p aw-cli --bin aw --no-default-features --features durable --locked --offline` | Production adapter compiles |
| `cargo clippy -p aw-host --lib --no-default-features --features service --locked --offline --no-deps -- -D warnings` | Passed |

This adds one focused external failure scenario and extends the existing real
lifecycle scenario; it creates no fixture matrix. Pinned Rust **1.98.1** remains
unqualified. Full/minimal/stateless feature wiring is unchanged by this slice.

The next lifecycle extraction below now shares create/activation and close.
Direct `agents.send(text)` and exact Turn cancellation remain open; direct send is
not hidden `inputs.add` + `inputs.send`. Canonical control-v2 receipts, attached
SDK/MCP, composition and live activation remain open; HP-1 and V1–V7 are not closed.

### Agent creation and close checkpoint — 2026-11-28

Baseline: `8c198bebff543394724c4098c9330af506de7505`. Commit `1d43b82` records native Agent creation and close.

Owned source: `crates/aw-host/src/{service.rs,service/lifecycle.rs}` and
`src/agent_lifecycle.rs`. The original Store, HostAgentActivation, RootAgentClose,
Router and Actor owners still execute the work. The shared coordinator queue and
mature root README were not edited.

- Native `Agents::create` takes the existing request, borrowed trusted execution
  configuration and generic activation port. Store publication precedes original
  host activation; task-bearing same-key replay recovers the published Agent.
  Task-less creation has no new idempotency guarantee.
- Native `Agents::close` composes the original current or routed close owner.
  Exact caller/current-Agent binding is checked before effects. Current close
  waits for settlement; routed close can return `Closing`, with factual
  already-closed replay independent of a surviving routed controller.
- Legacy HostAgentCreator/HostAgentClose delegate to those operations. Live
  current-Agent View is deliberately checked on every create call: a retained
  task-less creator cannot continue after parent-context access is revoked.
- No added dependency, feature, schema, migration, registry, scheduler, boxed
  future or service-owned receipt state machine. The service/config/ports borrow
  handles and use generic dispatch.

Passed with installed Rust/Cargo **1.95.0**:

| Check | Result |
|---|---|
| `cargo test -p aw-cli --lib --no-default-features --features durable --locked --offline agent_lifecycle::tests:: -- --test-threads=1` | 2 passed: native task-bearing creation, post-publication activation failure and exact replay, original staged Inputs, routed close, parent revocation, wrong-caller close refusal and current close cancelling an actual running Turn |
| `cargo check -p aw-cli --bin aw --no-default-features --features durable --locked --offline` | Production adapters compile |
| `cargo clippy -p aw-host --lib --no-default-features --features service --locked --offline --no-deps -- -D warnings` | Passed |

One intermediate run exposed an existing test observation race: an idle-looking
Agent snapshot could precede the queue's terminal receipt. The existing scenario
now waits for the actual `QueueState::Settled` fact; the focused rerun passed.
No new fixture matrix was added. Two read-only reviews found no production
blockers. The configured JobRuntime still participates in the original close path;
active finite-Job cancellation was not separately exercised here.

Existing feature-cut dead-code warnings remain. Pinned Rust **1.98.1** is not
installed and remains unqualified. Feature wiring is unchanged.

Direct submission and exact Turn cancellation are now implemented in the next
checkpoint below; [FOUNDATIONS](FOUNDATIONS.md#direct-submission-and-exact-turn-cancellation--original-custody)
records their original-owner contract. Canonical contracts, attached SDK/MCP,
composition and live revision activation remain open; this checkpoint does not
close HP-1 or V1–V7.

### Direct submission and exact-Turn cancellation checkpoint — 2026-11-28

Baseline: `1d43b82fa9c7bba54600600cc46dc973ff45fed4`. Commit `d3bad0f` records native direct submission and exact-Turn cancellation.

Owned source: `crates/aw-host/src/{service.rs,service/execution.rs}`,
`crates/aw-store/src/{lib.rs,host_operation.rs,actor_queue.rs,actor_control.rs}`,
`src/{actor_owner.rs,agent_lifecycle.rs}` and `tests/host_execution.rs`.
This plan records contracts and results; the coordinator queue and mature README
remain unchanged.

- Native `Agents::send` admits text directly to the original encrypted queue;
  staged drafts and their revision are preserved. Original acceptance survives
  a worker wake failure.
- Native `Jobs::cancel` targets one canonical Agent Turn. Both operations reuse
  the existing InputRuntime and concrete original owner through
  `AgentExecutionOwner`; prepared requests are opaque and Store-bound.
- Stable caller + bound current-Agent Session/branch + key identifies the intent.
  Method, target, original text and CAS are fingerprinted separately. One
  immutable origin locator commits with original queue/control custody, carrying
  no outcome state. Existing receipt namespaces retain their meanings.
- Current View authorizes factual replay before runtime lookup. Fresh acceptance
  rechecks Submit/Control and CAS in the original transaction. Missing or damaged
  custody cannot become permission to repeat an effect.
- Fresh submission retains original binding/uncertainty guards. Exact cancellation
  and delivery share the original state lock; model and close paths reuse the
  strengthened helper. Only freshly Prepared controls are delivered; unresolved
  and inspected receipts continue to block redelivery.
- Locators use the existing Session audit index, with an 8192-origin cap per
  Session and no automatic key eviction. This is a Session scan, not a constant-
  time key index. No new schema migration, dependency, feature, scheduler or
  outcome ledger. The two short-lived cancellation handoff enums stay inline
  with documented local large-variant lint allowances, avoiding extra boxes.

Passed with installed Rust/Cargo **1.95.0**:

| Check | Result |
|---|---|
| `cargo test -p aw-store host_operations_recheck_authority_and_share_one_cross_target_identity --locked --offline` | 1 passed: original transactional Submit/Control revocation, no publication on refusal, concurrent prepared replay, and cross-target/method/text/CAS conflicts |
| `cargo test -p aw-cli --test host_execution --no-default-features --features durable --locked --offline direct_send_and_exact_cancel_keep_original_custody_and_replay -- --exact` | 1 passed: real Store/Agent/Router/queue/controller, untouched drafts, wake failure, replay without route, two provider Turns, stale-target isolation, interrupted Prepared and retained Inspected controls |
| `cargo test -p aw-cli --lib --no-default-features --features durable --locked --offline actor_owner::tests::jobs_ -- --test-threads=1` | 4 passed: original model queue/cancel, same-Turn interrupt and steer |
| `cargo test -p aw-cli --lib --no-default-features --features durable --locked --offline agent_lifecycle::tests:: -- --test-threads=1` | 2 passed: native/legacy creation, staged Inputs and original current/routed close |
| `cargo clippy -p aw-store --lib --locked --offline --no-deps -- -D warnings` | Passed |
| `cargo clippy -p aw-host --lib --no-default-features --features service --locked --offline --no-deps -- -D warnings` | Passed |
| `cargo check -p aw-cli --bin aw --no-default-features --features durable --locked --offline` | Production adapter compiles |

Eight focused tests passed, including two new coherent scenarios. Reviews checked
authority, original custody, exact targeting, lock order and API/doc agreement.
Owned formatting and scoped whitespace checks passed. Existing feature-cut
dead-code warnings remain; pinned Rust **1.98.1** is unavailable and unqualified.
No performance benchmark or attached/MCP parity is claimed.

Next: establish the shared bounded control contracts and adapt the existing
attached transport to these working owner operations. Complete canonical receipt/
error/capability and observation contracts, then the foundation's minimal MCP and
live harness composition paths. The native create/send/inspect/cancel path now works;
HP-1 and V1–V7 remain open.

### Shared control and attached stdio checkpoint — 2026-11-28

Baseline: `d3bad0f1b3b3a2fcca03b30e64f52f3f43842767`. Commit `d161f14` records shared control and attached stdio.

Owned source: new `crates/aw-control`; `crates/aw-tools` parser re-export;
`crates/aw-host/src/service/control.rs`; `crates/aw-client` typed stdio adapter,
tests and README; production `src/{headless.rs,main_full.rs}`;
`tests/host_control.rs`; the relevant manifests/lockfile and this plan.

- Shared canonical identities and strict four-method v2 DTOs are now consumed by
  host and client. The parser move preserves the former public import and its
  unchanged implementation. The default contracts crate has no dependencies;
  optional wire encoding adds serde/serde_json only.
- Checked canonical refs, decimal-string u64 fields, explicit operation keys,
  method/target response correlation, bounded redacted errors and capability
  discovery form one reusable boundary. Future capability names can be advertised
  without breaking an older client; unknown request methods remain rejected.
- The original durable stdio Host captures `aw_host::Control<R>` over its actual
  Router and trusted origin. Its existing reader/output lanes handle raw v2
  requests after the v1 capability greeting, sharing the original ID budget.
  No extra execution owner, scheduler, listener, registry or receipt state.
- The attached `StdioClient` owns caller-supplied trusted pipes, pins the origin,
  and exposes describe/get/send/exact cancel. It never spawns, reconnects or
  retries automatically. Interrupted calls drop both pipes; validated remote
  errors preserve the connection. Origin comparison alone is not authentication.
- The runtime scenario loses a send reply through an actual BrokenPipe after
  original queue acceptance. A new connection reuses the same durable key,
  recovers that entry, refuses a duplicate transport ID before a fresh mutation,
  and cancels the exact provider-blocked Turn through its original controller.
  No new queue entry or executor is created during recovery.

Passed with installed Rust/Cargo **1.95.0**, using the final source:

| Check | Result |
|---|---|
| `cargo test -p aw-control --features wire --locked --offline` | 10 passed: nine relocated parser scenarios and one strict wire/precision/correlation/capability scenario |
| `cargo test -p aw-client --test control --locked --offline` | 3 passed: typed exchange and uncertainty; dropped mutation future; bad correlation/method/bounds/origin |
| `cargo test -p aw-cli --test host_control --no-default-features --features durable --locked --offline` | 1 passed: original Store/Router/Queue/active Turn, real reply loss, reconnect replay and exact cancellation |
| `cargo test -p aw-cli --lib --no-default-features --features durable --locked --offline headless:: -- --test-threads=1` | 8 existing compatibility/bounds/authority/projection tests passed |
| `cargo clippy -p aw-control -p aw-client -p aw-host --lib --features aw-host/service,aw-control/wire --locked --offline --no-deps -- -D warnings` | Passed |
| Durable CLI and minimal CLI checks; default `aw-host` check | Passed |
| Normal dependency trees | Default `aw-control` has no dependencies; default `aw-host` excludes Store; `aw-client` excludes host/core/Store; kernel excludes control/serde/Tokio/Store |

Twenty-two distinct tests passed; five are new coherent scenarios. Existing
feature-cut dead-code warnings remain. Rust **1.98.1** is still unavailable and
unqualified. Owned formatting and scoped whitespace checks passed. No throughput
or latency benchmark was added, and no complete MCP or foundation parity is claimed.

Current limits are explicit: the stdio connection retains its 1024-ID budget;
root Queue work follows its existing original drive policy; child workers retain
their existing wake path. Same-UID Unix IPC v1 still uses its prior web runner
and is not upgraded by this slice. The initial v2 schema rejects unimplemented
deadlines and extra authority fields.

Next: complete shared operation receipt/lookup and owner-local observation,
extend the typed path to native creation/state operations, and expose that same
dispatcher through the foundation's minimal MCP adapter. Then complete the
composition/activation substrate and remaining declared component contracts.
HP-1–3 and V1–V7 remain open.

### Original-operation lookup checkpoint — 2026-11-28

Baseline: `d161f14b2cf9d719c88d25999e6ab90c35e5cb3a`. Commit `7c0db3c` records original-operation lookup.

Owned source: `crates/aw-store/src/{host_operation.rs,lib.rs}`;
`crates/aw-host/src/{lib.rs,service.rs,service/control.rs,service/operations.rs}`;
`crates/aw-control/src/wire.rs`; `crates/aw-client/{src/control.rs,tests/control.rs,README.md}`;
`tests/{host_control.rs,host_execution.rs}`; this plan.

- Native `Service::operations().get(&context, key)`, shared `operations.get`
  and attached `StdioClient::operation(&key)` all read original custody.
  The native facet is borrowed and needs no live runtime capability.
- The original caller/origin/key identity and immutable locator are reused.
  One read transaction authorizes current origin and target View and retrieves
  original Queue/Control state. Identity and receipt helpers are shared with
  mutation replay; unresolved controls remain non-replayable.
- Wire lookup echoes its key and requires an explicit operation or null.
  Method-tagged observations retain original canonical targets and receipt types;
  cancellation target/Turn correlation is checked. Input text, fingerprints and
  internal authority/storage metadata stay private.
- Absence is only absence at that read snapshot. It does not await concurrent
  acceptance or prove no effect. Malformed, duplicate or dangling retained
  custody is an error; read error effect state does not describe the original
  mutation. There is no automatic resubmission or polling.
- No dependencies, migrations, additional outcome ledger, execution owner or
  cursor machinery were added. The existing bounded Session audit reads remain
  linear; no constant-time operation index or benchmark result is claimed.

Passed with installed Rust/Cargo **1.95.0**:

| Check | Result |
|---|---|
| `cargo test -p aw-control --features wire --locked --offline` | 10 passed; existing wire scenario now validates read-key placement, explicit absence, unresolved controls, key/Turn correlation and malformed omitted lookup field |
| `cargo test -p aw-client --test control --locked --offline` | 3 passed; existing typed scenario now observes Pending/Inspected/missing custody before any explicit caller replay |
| `cargo test -p aw-store host_operations_recheck_authority_and_share_one_cross_target_identity --locked --offline` | 1 passed; shared original identity/replay plus pure lookup, scope isolation, current View revocation and malformed/duplicate/dangling custody |
| `cargo test -p aw-cli --test host_control --test host_execution --no-default-features --features durable --locked --offline` | 2 passed; real reply loss, route-independent pending/settled/applied reads and unresolved Prepared/Inspected observations without redelivery |
| `cargo clippy -p aw-control -p aw-client -p aw-host -p aw-store --lib --features aw-host/service,aw-control/wire --locked --offline --no-deps -- -D warnings` | Passed |
| `cargo check -p aw-cli --bin aw --no-default-features --features durable --locked --offline` | Passed |

Sixteen distinct tests passed. Existing coherent scenarios were extended; no
additional test matrix or evidence framework was introduced. Owned formatting,
scoped whitespace and edited documentation checks passed. Existing feature-cut
dead-code warnings remain. Pinned Rust **1.98.1** is unavailable and unqualified;
dependency manifests and feature boundaries are unchanged by this slice.

The following checkpoint adds authoritative Turn/result observation with honest
attachment/uncertainty. Remaining shared creation/state contracts and the minimal
MCP adapter follow.
Full read/watch cursors, generic operation references/receipts and live harness
composition/activation remain open. HP-1–3 and V1–V7 are not complete.


### Exact Turn/result observation checkpoint — 2026-11-28

Commit `aa5c4f8ec6d0de086a86186d3198da9ac133ef66`, based on `7c0db3c78385a449d9dd33d9775f2bf6a887eedd`, records exact Turn/result observation.

Owned source: `crates/aw-store/src/{turn_observation.rs,lib.rs,host_operation.rs}`
and existing Store/context regression tests; `crates/aw-host/src/service.rs`
and `service/{execution.rs,control.rs}`; `crates/aw-control/src/wire.rs`;
`crates/aw-client/{src/control.rs,tests/control.rs,README.md}`;
`tests/host_control.rs`; this plan.

- Native `Service::jobs().get(&context, exact_turn_ref)`, shared `jobs.get` and
  attached `StdioClient::job(&turn_ref)` observe the same original journal.
  Reads require no runtime route, mutation key or execution handoff.
- Current origin/target View and original context disclosure gates run in one
  read transaction. Exact local run uniqueness selects the Turn; retries and
  inherited history cannot silently substitute another execution.
- Original run status, attachment and recorded unknown provider dispatch remain
  separate. Pending or conflicting attachment does not discard a retained paid
  result. Known in-flight provider work is not reported as settled.
- Only the public answer and immutable final reconciliation fact are projected.
  SQL limits answer allocation to 64 KiB, preserving UTF-8 boundaries with an
  explicit truncation flag. The original complete answer is unchanged.
- Wire observations echo the complete Turn ref and require explicit null when
  the observation or final result is absent. Empty retained answers remain
  present results. Neither absence nor a read error proves no prior effect.
- No migration, dependency, feature, scheduler, ledger or automatic polling was
  added. Original reference validation and source-access machinery are reused.

Passed with installed Rust/Cargo **1.95.0**:

| Check | Result |
|---|---|
| `cargo test -p aw-control --features wire --locked --offline` | 10 passed; existing wire scenario covers exact Turn correlation, explicit null, authority-field refusal and bounded result |
| `cargo test -p aw-client --test control --locked --offline` | 3 passed; existing typed scenario now includes retained and absent Turn observations |
| `cargo test -p aw-store --test store --locked --offline paid_result_crossing_workspace_writer_epoch_is_preserved_unattached -- --exact` | 1 passed; original completed result remains readable despite attachment conflict, including a split multibyte truncation boundary |
| `cargo test -p aw-store --test context_flow --locked --offline revocation_gates_imports_answers_and_later_checkpoints -- --exact` | 1 passed; derived answer is visible before source revocation and denied afterward, despite a later checkpoint |
| `cargo test -p aw-cli --test host_control --no-default-features --features durable --locked --offline` | 1 passed; pending submission, running Turn, actual cancellation, retained empty result, provider uncertainty and route-independent native/stdio observation |
| `cargo clippy -p aw-control -p aw-client -p aw-host -p aw-store --lib --features aw-host/service,aw-control/wire --locked --offline --no-deps -- -D warnings` | Passed |
| `cargo check -p aw-cli --bin aw --no-default-features --features durable --locked --offline` | Passed |

Sixteen distinct tests passed. All added coverage extends existing coherent
scenarios. The actual cancellation test exposed SQLite's null slice for an empty
BLOB; the bounded query now preserves a valid empty answer while retaining
independent JSON type, byte-length and original Turn identity checks. The final
cancellation, attachment-conflict and source-revocation rerun passed.

Owned Rust formatting, scoped whitespace checks and documentation checks passed:
10 JSON examples parse and 42 relative links resolve. Source and contract review
found no remaining blocker. Existing durable feature-cut dead-code warnings
remain. Pinned Rust **1.98.1** is unavailable and unqualified. Dependency manifests
and feature wiring are unchanged; no new throughput or latency claim is made.

Next: shared creation/state contracts over the existing native owners, then the
minimal MCP adapter over that same dispatcher. Read/watch cursors, finite-Job
observation, generic operation references/receipts and live composition/activation
remain open. HP-1–3 and V1–V7 are not complete.


### Shared Agent state checkpoint — 2026-11-28

Baseline: `aa5c4f8ec6d0de086a86186d3198da9ac133ef66`.
Commit `38172bcd0be10b471041723331b77c30d2760cbc` records the verified shared Agent-state slice.

Owned source: `crates/aw-control/src/{wire.rs,wire/values.rs}`;
`crates/aw-client/{src/control.rs,tests/control.rs,README.md}`;
`crates/aw-host/src/{service.rs,service/control.rs}`;
`crates/aw-store/src/{agent_host.rs,lib.rs}`; `tests/host_control.rs`;
the four current implementation plan documents.

- Shared and attached `agents.list/edit/admission/access.list/access.set`
  complete the six-operation native state facet alongside `agents.get`.
- CAS-only writes require an expected revision and forbid operation keys.
  Their post-commit current views do not pretend to be immutable keyed receipts.
  Uncertain writes require current-state inspection and deliberate new intent.
- Host-bound native reads check origin and target in one read snapshot; writes
  check origin inside the original transaction with target authority, CAS,
  source checks and effects. Legacy title/ACL paths reuse the same helpers.
- Pages and ACLs use bounded checked Project/Agent/principal refs. Required-null
  revocations/continuations and exact response correlation are shared by host
  and SDK. ACL reads preserve Manage; private authorization generations stay local.
- Active Turns survive hold/open and state edits. No new schema, dependency,
  execution owner, receipt ledger or automatic revision refresh/retry was added.

Passed with installed Rust/Cargo **1.95.0**:

| Check | Result |
|---|---|
| `cargo test -p aw-control --features wire --locked --offline` | 10 passed; existing wire scenario covers all state requests, CAS/key rules, canonical scopes, bounds and result correlation |
| `cargo test -p aw-client --test control --locked --offline` | 3 passed; existing typed scenario includes state calls, bounded pages and grant/revocation |
| `cargo test -p aw-cli --test host_control --no-default-features --features durable --locked --offline` | 1 passed; original provider-blocked Turn, paging, CAS/stale edits, hold/open, real grants/revocation, revoked-origin/target refusal and unchanged execution custody |
| `cargo test -p aw-store --lib --locked --offline agent_host::tests::host_agent_state_shell_creates_reads_edits_and_fences_future_admission -- --exact` | 1 passed; original state, ACL, admission and current Event-subscription close semantics |
| `cargo test -p aw-cli --lib --no-default-features --features durable --locked --offline agent_lifecycle::tests:: -- --test-threads=1` | 2 passed; existing task-bearing creation/activation/replay and actual close composition |
| `cargo clippy -p aw-control -p aw-client -p aw-host -p aw-store --lib --features aw-host/service,aw-control/wire --locked --offline --no-deps -- -D warnings` | Passed |
| `cargo check -p aw-cli --bin aw --no-default-features --features durable --locked --offline` | Passed |

Seventeen distinct tests passed. The initial Store test run reached an obsolete
legacy Job Event subscription constructor already refused at the baseline.
The existing fixture now uses the current Event subscription owner and verifies
recipient close, retained generation, idempotent disable and refused re-enable.
Production Event policy is unchanged. No new fixture family was introduced.

Existing feature-cut dead-code warnings remain; pinned Rust **1.98.1** remains
unavailable and unqualified. Dependency and feature wiring are unchanged.
The native, shared-contract and documentation reviews found no remaining blocker.
Owned Rust formatting and whitespace checks passed against a temporary review
index based on the prepared replacement. Eleven JSON examples parse and 42
relative documentation links resolve.

#### Resolved local Git correction

The first commit attempt produced `39190abd6ee7ec2aa0d9ba4b9cbae179d426e205`
with an empty tree because a temporary index did not persist between connector
calls. The user authorized the concrete correction in the next reply. The
expected-old-ref update installed signed `aa5c4f8ec6d0de086a86186d3198da9ac133ef66`,
with original parent `7c0db3c78385a449d9dd33d9775f2bf6a887eedd` and verified
nonempty tree `59ee79127d0002694d8168736bf81f6928a44632`.

Only the 17 owned index entries were restored. Before/after working-file hashes
matched, unrelated staging was preserved, and no push occurred. Temporary-index
creation, staging and tree writing must happen in one connector call; only Git
object IDs may be carried across calls. Every commit verifies its parent, tree
and exact owned change set before updating the branch.

Next: minimal MCP over the shared control boundary, followed by read/watch
cursors and the remaining foundation contracts. Live composition/activation and
HP-1–3/V1–V7 completion remain open.

### Canonical Agent creation checkpoint — 2026-11-28

Baseline: `38172bcd0be10b471041723331b77c30d2760cbc`.
Signed commit `c5c0d8e1dc6323d5ebf4f4111f86e556eaf4ac69` records the verified canonical Agent-creation slice.

- Shared `agents.create`, typed attached `create(key, request)` and native
  `create_keyed` reuse original Store construction and host activation.
- Canonical history/Project/Sandbox/principal refs share the pure Handle grammar.
  Create selectors contain no trusted binding, execution site or provider fields.
- Task-less creation keeps atomic original publication custody; task-bearing
  creation keeps its original preparation before SecretStore effects. Explicit
  custody kinds forbid a missing task receipt from masquerading as publication.
- Send/cancel/create share stable caller + origin Session/branch + key identity,
  locator bounds and exact-semantic replay. Current origin authority is checked
  again at original publication; published observation also requires target View.
- An Applied receipt proves publication, not worker readiness. Failed activation
  can be inspected and explicitly retried with the same key; the original
  activator reuses the Agent and live owner. Unresolved construction never replays.
- Optional trusted `AgentCreator` binding controls discovery. Legacy and v2
  production adapters share current provider selection and the same activation
  implementation. No new executor, schema, dependency or outcome ledger.
- Reuse existing wire, SDK, lifecycle and Store scenarios; focus on publication
  failure/recovery, changed semantics, cross-method collision and one real initial
  task dispatch. Preserve the original default/minimal/stateless/no_std cuts.

Validation uses installed Rust/Cargo **1.95.0**, locked/offline; pinned
**1.98.1** remains unavailable. No dependency or feature wiring changed.

| Command | Result |
|---|---|
| `cargo test -p aw-control --features wire --locked --offline` | 10 passed; existing contract scenarios extended for canonical creation, capability/key requirements and required-null publication states |
| `cargo test -p aw-client --test control --locked --offline` | 3 passed; typed creation, destination correlation, publication lookup after activation uncertainty and explicit same-key recovery |
| `cargo test -p aw-cli --lib --no-default-features --features durable --locked --offline agent_lifecycle::tests:: -- --test-threads=1` | 2 passed; actual original activation/close, task-less activation failure/recovery, correct creator binding, shared creation/lookup and one initial-task dispatch |
| `cargo test -p aw-cli --test host_control --test host_execution --no-default-features --features durable --locked --offline` | 2 passed; original stdio/native execution recovery retained, unsupported creation has no effects; durable CLI compiled |
| `cargo test -p aw-store --lib --locked --offline agent_host::tests::task_bearing_create_publishes_pending_input_atomically_and_replays_exactly -- --exact` | 1 passed; both creation forms, mutable-state replay, Prepared/Unknown observation, no re-admission and missing-task-custody refusal |
| `cargo test -p aw-store --lib --locked --offline host_operation::tests::host_operations_recheck_authority_and_share_one_cross_target_identity -- --exact` | 1 passed; existing current-authority and cross-target identity scenario now also rejects send-key reuse for create |
| `cargo clippy -p aw-control -p aw-client -p aw-host -p aw-store --lib --features aw-host/service,aw-control/wire --locked --offline --no-deps -- -D warnings` | Passed |

Nineteen distinct focused tests passed. Existing scenarios were extended instead
of adding an accessor-by-accessor matrix. Initial fixture failures were corrected:
the real provider retains its original exact task assertion, and missing-custody
coverage uses a test-only inconsistent locator without disabling immutable audit.
The capacity helper was factored for both original preflight and atomic acceptance.

The final exact native creation scenario passed again after the read-snapshot
refinement. `cargo check -p aw-control --no-default-features --locked --offline`
and the matching `aw-host` command both passed. Existing durable-CLI feature-cut
dead-code warnings remain. Owned formatting/whitespace passed; 12 JSON examples
parse and 40 relative documentation links resolve. No outstanding validation
failure remains within this slice; the unavailable pinned toolchain is unqualified.

Next: minimal MCP over these shared capabilities, then read/watch cursors and
remaining foundation families. HP-1–3 and V1–V7 remain open; physical Sandbox
implementation and release ownership are unchanged.


### Minimal MCP checkpoint — 2026-11-28

Baseline: signed `c5c0d8e1dc6323d5ebf4f4111f86e556eaf4ac69`.
That commit contains exactly the prior 22 owned Agent-creation files, with verified
parent and nonempty tree; working-file hashes were preserved. No push occurred.
Signed commit `403e477cc432d29ba18506658165f8dfc7bbfcb5` records the verified minimal MCP slice below.

- Optional `aw-control/schema` generates input schemas from the existing DTOs;
  `Call::decode_params` shares the original strict typed decoder. Required-null
  access revocation, checked refs, string revisions and closed fields stay intact.
- Optional `aw-mcp/server` projects the bound Control through twelve fixed tools.
  It reuses the official pinned SDK for both supported protocol lifecycles, the
  original host for dispatch and the existing tool-result budget helpers.
- Flat create/send/cancel arguments carry the original operation key; lookup
  retains its own parameter key. No transport ID becomes mutation identity.
  Complete results and factual effect states survive structured/text projection.
- Explicit `aw mcp serve --stdio --mcp-profile authoring` reuses the current Host,
  configured provider/target and durable SQLite state. Default full builds expose
  it; minimal/stateless and MCP-client-only users keep their feature boundaries.
- Frames, native calls, outstanding request IDs and full tool results are bounded.
  A blocked stdout cannot accumulate unbounded SDK replies. Cancelled pre-write
  IDs remain bounded tombstones until disconnect; they count against the 16-ID
  window and cannot be reused. Reconnect after exhausting that window and retain
  original operation keys. Accepted AW work is never implicitly cancelled.
- One existing native fixture now also exercises real modern and legacy clients:
  discovery, keyed child creation, original lookup, malformed key refusal,
  response disconnect and exactly one initial-task dispatch through the original
  worker. Compact catalog/boundary scenarios reuse existing schema admission.

Validation uses installed Rust/Cargo **1.95.0**, locked/offline after one offline
lockfile resolution for the new optional schema/server dependencies. The pinned
**1.98.1** toolchain remains unavailable. No existing dependency version changed.

| Check | Result |
|---|---|
| Shared control tests with `schema` | 10 passed |
| Reduced `mcp-server` native lifecycle fixture | Passed; both protocol versions use one real Control and original worker |
| Reduced CLI parser/schema test | Passed |
| Actual CLI subprocess with private temporary XDG/SQLite state and unreachable fixture provider | Passed: legacy handshake, 12 tools, Control describe, JSON-only stdout and clean EOF; no model call |
| `cargo check -p aw-control --no-default-features` and `--features wire` | Passed, locked/offline |
| `cargo check -p aw-mcp --no-default-features` | Passed, locked/offline |
| `cargo check -p aw-cli --no-default-features --features minimal` | Passed, locked/offline; existing feature-cut dead-code warnings remain |

Final frozen-source verification also passed:

| Command | Result |
|---|---|
| `cargo test -p aw-mcp --features server --locked --offline server::` | 3 passed: catalog/arguments, complete factual projections and bounded blocked/cancelled replies |
| `cargo test -p aw-cli --bin aw --locked --offline r14_full_cli_parses_and_exports_from_small_outer_stack -- --exact` | Passed in the default full product build |
| `cargo test -p aw-cli --lib --no-default-features --features mcp-server --locked --offline agent_lifecycle::tests::task_bearing_host_create_activates_and_dispatches_committed_initial_input_once -- --exact` | Passed again after final transport and text-error changes |
| `cargo clippy -p aw-control -p aw-mcp --lib --features aw-control/schema,aw-mcp/server --locked --offline --no-deps -- -D warnings` | Passed |

Owned Rust formatting and scoped whitespace checks pass. Thirteen JSON examples
parse and 43 relative links resolve across the five changed documentation files.
No outstanding validation failure remains in this slice. The initial full CLI
snapshot expected 1762 flags and 252 command paths; execution reported 1749 and
263. The MCP subtree preserves all eleven parent options, both watch options and
all seven client verbs; Serve adds 43 options. The Linux snapshot was corrected
to the observed totals, with existing platform deltas retained for the unexecuted
non-Linux case. No preexisting inventory discrepancy is attributed to the new MCP
subcommand.

The transport review caught a late-response/reused-ID race in cancellation-based
slot release. Bounded retained cancellation IDs close that race. Notification
filtering forwards initialization and pending cancellation once, preventing an
unbounded stream of ignored notifications from spawning SDK handlers.

Next: original-owner root queue driving/lifecycle and read/watch cursors, then the
remaining shared foundation families and live composition/activation. This adapter
adds no root wake driver; root submissions can remain Pending. Task-bearing child
Agents use their existing workers. EOF drains entered Control calls without
closing Agents or cancelling Turns. No Tasks, HTTP server, resource subscriptions,
complete SDK/MCP parity or HP-1–3/V1–V7 completion is claimed.


### Original root driver checkpoint — 2026-11-28

Baseline: signed `403e477cc432d29ba18506658165f8dfc7bbfcb5`.
That commit records the previous MCP slice's exact 20 owned paths with verified
parent/tree and unchanged working-file hashes. No push occurred. Signed commit
`b26a96c99b0c958c01e6a4228fe7f97d6ed44a42` records the driver slice below.

- `HostAgentClose::start_driver(Agent, ProviderSelection)` moves the existing
  root Agent into `BoundAgentDriver`; its original Actor owner, Runtime, journal,
  ToolRegistry and selected provider remain authoritative. Host-created Agents
  reuse the same worker body and retain their initial-task wake.
- A capacity-one channel coalesces wake hints. Root startup performs no Queue
  claim. Fresh send or explicit native Router wake drains eligible Pending
  inputs; same-key send replay and operation lookup remain observational.
- Exact owner identity uses the existing shared State allocation. Attachment
  cannot replace an owner/driver; rollback checks the exact wake instance;
  withdrawal cannot erase a replacement registration. Registry locks are released
  before user-supplied wake destructors run.
- Driver stop and Queue claim share a short admission guard. Normal shutdown
  stops new claims, lets the admitted Turn settle, withdraws its route and joins.
  Pending input and durable Agent lifecycle/admission remain unchanged. Explicit
  Agent close retains its original cancellation path; Drop only requests stop.
- CLI serving keeps the existing Host Tokio runtime polling through transport
  shutdown and the blocking worker join. Attached MCP/extension tasks remain live
  until the current Turn finishes. No extra provider construction or Agent owner.
- The runtime scenario exposed an existing enqueue/claim race: fresh submission
  could observe transient `claiming` and be rejected as uncertain. One shared
  mutex in the original Service now serializes append with the full claim/ACK
  sequence, before the original state lock. Poison, writer, authority and unknown
  outcome checks are unchanged. No retry, new ledger or weaker guard was added.

Validation uses installed Rust/Cargo **1.95.0**, locked/offline. The pinned
**1.98.1** toolchain remains unavailable. No dependency, feature or storage-schema
change was needed.

| Check | Result |
|---|---|
| `cargo test -p aw-cli --lib --no-default-features --features mcp-server --locked --offline agent_lifecycle::driver_tests:: -- --test-threads=1` | 1 passed: real MCP, original root identity, dormant startup/replay, coalesced Queue draining, continued submission after drain, active-Turn completion on stop, Pending retention and conditional withdrawal |
| Same feature set, exact `agent_lifecycle::tests::task_bearing_host_create_activates_and_dispatches_committed_initial_input_once` | Passed: original child activation, keyed creation/recovery, staged input and both MCP protocol versions through the shared worker |
| Same feature set, exact `agent_lifecycle::tests::root_close_composes_turn_finite_work_and_terminal_store_once` | Passed: explicit close still cancels the original running Turn and reaches factual terminal state |
| `cargo clippy -p aw-cli --lib --locked --offline --no-deps -- -D warnings` | Passed with the default full library feature set |
| `cargo build -p aw-cli --bin aw --no-default-features --features mcp-server --locked --offline` | Passed; existing reduced-feature dead-code warnings remain |
| Actual CLI subprocess, isolated XDG/SQLite state and local HTTP provider fixture | Passed: queued send reached completed Turn and retained answer; replay made no extra provider call; EOF finished the second active Turn and retained the third input Pending; reopening the same Agent preserved Open state and did not replay work |

The CLI scenario made exactly two local fixture provider calls, with no external
model service. Source formatting and scoped whitespace checks pass. Initial
fixture failures were corrected by using the required persistent SecretStore and
preserving observational replay. The subsequent real enqueue/claim failure was
fixed in the original owner and the same scenario passed without retry loops.

Scope: generic ControlServer embeddings own their driver lifecycle. The CLI joins
its selected root driver; child workers retain their original detached ownership.
Unified child/finite-work supervision, read/watch cursors, remaining public
families and live composition/activation remain open. HP-1–3 and V1–V7 are not
closed. Physical Sandbox implementation and release ownership are unchanged.

Next: owner-backed read/watch cursors and the remaining foundation contracts,
followed by composition and next-admission activation.


### Repeatable observation checkpoint — 2026-11-28

Baseline: signed `b26a96c99b0c958c01e6a4228fe7f97d6ed44a42`.
That commit records the previous root-driver slice's exact 12 owned paths with
verified parent/tree and unchanged working-file hashes. No push occurred.
Signed `36aba2cdcea41f7e456bb5dc930de7133871e67b` records the observation slice below.

- Original Store `observation_read/watch` observes canonical Agent roots or
  exact Turns. Shared projection helpers retain current origin, target and
  context-source authorization in one transaction.
- Stateless equality cursors bind Store/restore, caller, origin, target and
  original access/disclosure generations. Reads consume no progress; repeated
  reads after a lost reply return the current difference again. Outcomes are
  snapshot, unchanged and stale; intermediate states may coalesce.
- Source fences include legacy membership/release, optional draft sharing,
  protected ceilings and distinct derivation requesters' security epochs.
  Incidental prompt/final node IDs are excluded from scope.
- Agent metadata and owner-only Turn reads avoid historical security-audit
  scans. Legacy non-owner source paths retain the existing Session audit query;
  its cost can grow with history until an explicitly versioned owner revision
  or supporting index is added. No cache, cursor table or schema change.
- Native `Service::observations()` is borrowed. Shared Control/schema types,
  attached SDK methods and MCP tools reuse that facet. Async dispatch handles
  waits; existing synchronous mutation admission remains unchanged.
- Watch registers the existing Store hint before reading and releases its
  transaction before awaiting. Title/admission/access commits signal that
  channel. The deadline reread covers missed and external-process hints.
- MCP admits eight asynchronous waits alongside the existing bounded dispatch;
  request cancellation, disconnect and serving-future disposal detach only
  observation. Ordered headless stdio lazily reuses one reader runtime; SDK
  deadlines add the requested wait to the normal transport allowance.

Validation uses installed Rust/Cargo **1.95.0**, locked/offline; pinned **1.98.1**
remains unavailable. All checks below passed on the final source.

| Check | Result |
|---|---|
| `cargo test -p aw-control --features schema --locked --offline` | 11 passed: existing identities, strict shared contract, observation correlation and generated schemas |
| `cargo test -p aw-client --test control --locked --offline` | 4 passed: existing recovery/framing, local wait-bound rejection and cancellation without replay |
| `cargo test -p aw-mcp --features server --locked --offline server::` | 3 passed: real catalog/schema admission and existing bounded framing/result behavior |
| `cargo test -p aw-store --features multiplayer --lib --locked --offline observation::tests:: -- --test-threads=1` | 1 integrated scenario passed: state/Turn progression, replay, timeout, current authority, source and requester revoke/regrant, optional draft sharing and restore |
| `cargo test -p aw-cli --no-default-features --features mcp-server,client --locked --offline --test host_control -- --test-threads=1` | Passed: original Store/owner, real headless and attached SDK read/watch, repeatable lost-reply comparison, unchanged execution custody |
| `cargo clippy -p aw-cli -p aw-store -p aw-host -p aw-control -p aw-client -p aw-mcp --lib --locked --offline --no-deps -- -D warnings` | Passed across all six affected crates |
| `cargo test -p aw-cli --lib --no-default-features --features mcp-server --locked --offline agent_lifecycle::driver_tests:: -- --test-threads=1` | Passed: real MCP snapshot/wait, concurrent edit, original running-to-completed Turn, watch detachment on disconnect and retained Pending work |
| `cargo check -p aw-control --no-default-features --locked --offline`; same for `aw-host` | Both passed; dependency-light defaults retained |

The initial strict-decoding scenario caught Serde accepting extra fields on an
internally tagged unit variant. The private decoder now uses a closed empty
struct for stale while preserving the public unit variant and wire shape; the
same regression passes. The native bounded snapshot stays inline to avoid a
per-result heap allocation. Reduced-feature builds retain existing dead-code
warnings; no new dependency or feature was needed. Owned Rust formatting and
scoped whitespace pass; 14 JSON examples parse and 43 relative links resolve
across the five updated documents.

Scope: this is current-state observation, not a lossless Event stream. Finite
Jobs, broader selectors and original Event-page compatibility remain open, as
do shared lifecycle/Input coverage, other declared families, unified child
supervision and composition/activation. HP-1–3 and V1–V7 remain open.
Physical Sandbox and release ownership are unchanged.

Next: complete the remaining shared lifecycle/Input and foundation contracts,
then normalized composition and next-admission activation.

### Shared Agent close checkpoint — 2026-11-28

Baseline: signed `36aba2cdcea41f7e456bb5dc930de7133871e67b`.
That commit records the previous observation slice's exact 25 owned paths with
verified parent/tree and unchanged working-file hashes. No push occurred.
Signed `c60ab272b14cdb7d753d5cd39804c7cdb08306f4` records the close slice below.

- Shared `CloseAgentRequest` requires canonical Agent plus positive expected
  revision; no key. Result validates target and Closing/Closed lifecycle.
- Optional `Control::with_closer` binds the original generic close capability.
  The CLI reuses its existing `HostAgentClose`; no new runtime owner.
- Origin View and target Control/CAS are checked before topology and at routed
  admission. Current close retains original root admission. Disclosure is
  freshly authorized; lifecycle commits wake existing observers.
- MCP retains entered async close under existing dispatch capacity through
  waiter cancellation/disconnect and drains it on normal shutdown. Watches
  remain detachable. Ordered headless stdio reuses its reader runtime.

Validation passed on the final implementation:

```sh
cargo test -p aw-control --features schema --locked --offline
cargo test -p aw-client --test control --locked --offline
cargo test -p aw-store --lib --locked --offline host_agent_state_shell_creates_reads_edits_and_fences_future_admission -- --test-threads=1
cargo test -p aw-mcp --features server --locked --offline server::
cargo test -p aw-cli --no-default-features --features mcp-server,client --locked --offline --test host_control -- --test-threads=1
cargo test -p aw-cli --lib --no-default-features --features mcp-server --locked --offline agent_lifecycle:: -- --test-threads=1
cargo clippy -p aw-cli -p aw-store -p aw-host -p aw-control -p aw-client -p aw-mcp --lib --locked --offline --no-deps -- -D warnings
cargo check -p aw-control --no-default-features --locked --offline
cargo check -p aw-host --no-default-features --locked --offline
```

Results: 11 shared-contract tests, 4 attached-client tests, 1 Store lifecycle
scenario, 3 MCP server tests, 1 real headless/SDK scenario and 3 original
lifecycle scenarios passed. Strict Clippy for six affected crates and both
dependency cuts passed. The integration build also compiled the durable CLI.

Focused coverage includes optional discovery/binding, required revision and
forbidden key, invalid close results, revocation between preflight/admission,
denied post-close disclosure, lifecycle wake hints, stale close, actual original
Turn cancellation, lost headless reply, attached SDK terminal inspection/repeat,
pending Queue retirement and retained MCP close through disconnect/shutdown
drain. The MCP lifetime gate is after real native settlement; active-Turn
cancellation is covered by the existing native lifecycle scenario. No external
model or new process-level CLI execution is claimed.

Toolchain: installed Rust/Cargo 1.95.0; pinned 1.98.1 remains unqualified here.
Reduced-feature builds retain existing dead-code warnings; the strict full
library check passes. Fifteen JSON examples, 43 relative links, all 14 changed
Rust files' formatting and owned whitespace checks passed. Exact 19 owned paths;
no dependency, feature or schema changes.

Next: shared staged Inputs as one bounded family. Reuse original mutation
receipts and canonical operation locators, preserving Prepared/Unknown custody
and replay-before-routing. Add bound origin/caller admission checks. Specify
bounded plan/payload inspection because native plans can exceed shared response
limits. Then complete remaining shared foundation contracts and normalized
composition/next-admission activation. HP-1–3 and V1–V7 remain open.

### Shared staged Input checkpoint — 2026-11-28

Baseline: signed `c60ab272b14cdb7d753d5cd39804c7cdb08306f4`.
That commit records the previous close slice's exact 19 owned paths with verified
parent/tree/signature and unchanged working-file hashes. No push occurred.
Signed `e046cf42890fdf5196d2818831d22541d321880d` records the Input slice below.

- Six shared operations use original Store/Input/Queue/control owners. Metadata
  avoids vault access; text reads are exact-revision UTF-8 chunks up to 16 KiB.
- Canonical keyed writes record existing host-operation locators atomically
  with original mutation custody. Original compact receipts survive later plan
  edits/removal and support read-only operation recovery.
- Shared Send reuses the native generic publication/withdrawal path, preserving
  retained live owners, uncertainty and replay before routing/wake. Prepared
  handoffs are Store/caller bound and reauthorize original admission.
- Bounds run before fingerprint allocation; shared paths reuse their native
  fingerprint. Reads use existing vault custody without master-key creation.

Validation passed:

```sh
cargo check -p aw-host --features service --locked --offline
cargo test -p aw-control --features schema --locked --offline
cargo test -p aw-client --test control --locked --offline
cargo test -p aw-store --lib --locked --offline agent_input_plan::tests:: -- --test-threads=1
cargo test -p aw-mcp --features server --locked --offline server::
cargo test -p aw-cli --no-default-features --features mcp-server,client --locked --offline --test host_control --test host_inputs -- --test-threads=1
cargo test -p aw-cli --lib --no-default-features --features mcp-server --locked --offline agent_lifecycle:: -- --test-threads=1
cargo clippy -p aw-cli -p aw-store -p aw-host -p aw-control -p aw-client -p aw-mcp --lib --locked --offline --no-deps -- -D warnings
cargo check -p aw-control --no-default-features --locked --offline
cargo check -p aw-host --no-default-features --locked --offline
cargo clippy -p aw-control --features schema --lib --locked --offline --no-deps -- -D warnings
```

Results: 12 shared-contract tests, 4 attached-client tests, 1 integrated Store
scenario, 3 MCP server tests, 2 host integration scenarios and 3 original
lifecycle scenarios passed (25 distinct tests). Strict Clippy passed for all
six affected crates and the schema-enabled contract crate; both dependency cuts
passed. The integration build also compiled the durable CLI.

Coverage includes metadata without vault access, bounded multi-byte UTF-8 reads,
stale revisions, receipts after later edits/removal, normalized selection replay,
cross-method keys, wrong Store/caller refusal, competing prepared publication,
lost headless reply recovery and original Prepared/Unknown live-control custody.
The shared host scenario exercises staged Input deletion through an actual MCP
connection, attached SDK reads/replay and original Queue publication. Native lifecycle regressions remain
green. No external model or new process-level CLI execution is claimed.

The final revision/state invariant adjustment was requalified by all 12
schema-enabled contract tests and strict schema-enabled Clippy. Earlier strict
Clippy reported one collapsible-match style issue, fixed with a guarded match
arm and rechecked successfully.

Toolchain: installed Rust/Cargo 1.95.0; pinned 1.98.1 remains unqualified here.
Reduced-feature builds retain existing dead-code warnings; strict full library
Clippy passes. Sixteen JSON examples, 43 relative links, all 18 changed Rust
files' formatting and owned whitespace checks passed. Exact 23 owned paths;
no dependency, feature or storage schema changes.

Next: remaining public foundation contracts, normalized immutable composition
and shared component bindings, then next-admission activation. HP-1–3 and
V1–V7 remain open. Physical Sandbox and separate release ownership are unchanged.

### Normalized composition checkpoint — 2026-11-28

Baseline: signed `e046cf42890fdf5196d2818831d22541d321880d`.
That commit records the previous Input slice's exact 23 owned paths, with verified
parent/tree/signature and unchanged working-file hashes. No push occurred.
Committed as signed `d08cdb3babd5182952d02811849dfef904f57bdf` (13 owned paths),
with verified parent/tree/signature and unchanged working-file hashes. No push occurred.

- Shared definition/component/budget/settings contracts and schemas; one
  normalization/graph validator reused by portable authoring and frozen native
  descriptors. Immutable normalized values support canonical encoding and
  semantic diff.
- Optional Store-free `aw-host/harness` resolves exact metadata without effects,
  hashes once and retains concrete original-owner handles without serde/Clone/
  Any requirements. Unavailable metadata remains inspectable; inconsistent
  same-reference dependency manifests fail.
- The original kernel supplies Budget semantics. Default control remains
  dependency-free; normal host+harness dependencies include neither Store nor
  SQLite. No new external dependency, registry, scheduler or storage schema.

Validation passed on the completed implementation:

```sh
cargo test -p aw-control --features schema --locked --offline
cargo test -p aw-host --features harness --test harness --locked --offline
cargo test -p aw-client --test control --locked --offline
cargo test -p aw-mcp --features server --locked --offline server::
cargo clippy -p aw-control -p aw-host -p aw-client -p aw-mcp --features aw-control/schema,aw-host/harness,aw-host/service,aw-mcp/server --lib --locked --offline --no-deps -- -D warnings
cargo clippy -p aw-control --features schema --all-targets --locked --offline --no-deps -- -D warnings
cargo clippy -p aw-host --features harness --test harness --locked --offline --no-deps -- -D warnings
cargo check -p aw-control --no-default-features --locked --offline
cargo check -p aw-host --no-default-features --locked --offline
cargo check -p aw-agent-kernel --no-default-features --features alloc --locked --offline
```

Results: 13 shared-contract tests, 1 external native composition scenario,
4 attached-client tests and 3 MCP tests passed (21 distinct tests). Strict Clippy
passed for all four affected library surfaces, schema-enabled control targets and
the new native consumer. Dependency-light builds, kernel alloc-only checking and
normal dependency-tree assertions passed.

The two coherent composition scenarios cover deterministic normalization,
instruction order/whitespace, exact pins, graph conflicts/cycles, semantic diff,
duplicate settings, escaped/aggregate byte bounds, original Budget validation,
one fixed schema-1 digest, no-execution preparation, unavailable revisions,
descriptor mismatch, wrong-registry refusal and retained implementation
retirement. The consumer's native state requires neither serialization nor Clone.

The final schema assertion exposed a missing map-cardinality projection:
`schemars(length)` did not generate `maxProperties`. The settings schema now
explicitly supplies that bound and the portable key grammar. All 13 contract
tests and the native consumer were rerun successfully; final strict Clippy passed.
No durable candidate, receipt, first-Turn association or live activation is claimed.

Installed toolchain: Rust/Cargo 1.95.0; pinned 1.98.1 remains unqualified here.
All 6 changed Rust files are formatted; owned whitespace, 15 JSON examples and
41 relative links pass. Exact 13 owned paths (3 new source files); scoped index
is clean. Source review found no outstanding implementation issue in this slice.

Next: persist scoped immutable candidates through the original Store and
operation custody, expose prepare/get/fork/diff through the shared contract,
then bind exact revisions at original admission. Retain the explicit work for
the remaining public facets, typed component ports, atomic root publication and
current-authority activation. HP-1–3 and V1–V7 remain open. Physical Sandbox and
separate release ownership are unchanged.


### Durable candidate checkpoint — 2026-11-28

Baseline: signed `d08cdb3babd5182952d02811849dfef904f57bdf`.
That commit records the normalized composition slice's exact 13 owned paths,
with verified parent/tree/signature and unchanged working-file hashes. No push
occurred. Committed as signed `45920cc6f222e2c159754ef0cc630504871f606d`
(28 owned paths), with verified parent/tree/signature and unchanged working-file
hashes. No push occurred.

- Added the private immutable candidate owner in Store schema 63, using the
  existing leased migration and vault custody. Definitions use at most two
  64 KiB encrypted blobs; SQL stores metadata and opaque refs. Reads verify
  normalized bytes and the shared digest without creating replacement keys.
- Added prepare/get/fork/diff through the borrowed native Service, shared wire
  contract, attached Rust client and optional MCP server. Only prepare mutates.
  Fork returns a local authoring value. Persistent discovery includes all four;
  in-memory hosts omit and refuse them.
- Preparation publishes the candidate, original audit receipt and common locator
  atomically. Replay and original-operation lookup survive a lost reply, closed
  Agent or missing payload key without code resolution or additional execution.
  Content dedup remains private to the same owner and origin.
- Current authority covers creator privacy, the verified Project, active
  membership/principal state and View on both bound and original Agents.
  Fresh writes also require Contribute and the original workspace writer.
  Review caught and fixed the missing explicit Project-membership check behind
  the existing Agent-owner shortcut.
- The SDK rejects direct or recovered prepare receipts for a different attached
  origin and closes that uncertain transport without retry. Authorized reads
  across Agents in the same Project remain supported.
- Canonical hashing moved to the shared normalizer. No new external package,
  registry, runtime, scheduler or generic outcome ledger was added. Stored
  metadata asserts no executable readiness or active binding.

Validation passed on the completed implementation:

```sh
cargo test -p aw-store --lib --locked --offline harness::tests:: -- --test-threads=1
cargo test -p aw-control --features schema --locked --offline
cargo test -p aw-client --test control --locked --offline
cargo test -p aw-mcp --features server --locked --offline server::
cargo test -p aw-host --features harness --test harness --locked --offline
cargo test -p aw-cli --no-default-features --features mcp-server,client --locked --offline --test host_control -- --test-threads=1
cargo clippy -p aw-cli -p aw-store -p aw-host -p aw-control -p aw-client -p aw-mcp --features aw-control/schema,aw-host/harness --lib --locked --offline --no-deps -- -D warnings
cargo check -p aw-control --no-default-features --locked --offline
cargo check -p aw-host --no-default-features --locked --offline
```

Results: 1 integrated Store scenario, 14 shared-contract tests, 5 attached-client
tests, 3 MCP tests, 1 existing native composition scenario and 1 real
stdio/SDK/MCP integration scenario passed (25 distinct tests). Strict library
Clippy and minimal builds passed. Normal dependency-tree assertions confirm
default control has no dependencies and host+harness has no Store or SQLite.

The Store scenario covers populated schema 62 → 63 migration and reopen,
encrypted payloads above 64 KiB, canonical replay/dedup, changed-content and
cross-method key conflicts, immutable rows, fork/diff, restart inertness,
missing-master receipt recovery without key recreation, collaborator isolation
and current ACL/membership revocation. The existing end-to-end scenario exercises
lost prepare replies, native inspection, all four real MCP operations, large
structured-only MCP output, attached SDK recovery and unchanged original
Queue/Control behavior. Frozen native custody retains its fixed schema-1 digest.

The first shared-contract run identified an outdated future-capability fixture
that still used the now-implemented prepare method; it now uses the unsupported
activate method, preserving the original unknown-capability assertion. The
complete remaining queue passed after that fix. Cargo normalized the lockfile's
existing SHA-256 package reference once offline; the final locked runs pass.
No dependency versions changed.

Installed toolchain: Rust/Cargo 1.95.0; pinned 1.98.1 remains unqualified here.
All 19 changed Rust files are formatted. Owned whitespace, 16 JSON examples and
43 relative links pass. Exact 28 owned paths (5 new source/migration files);
scoped index is clean. Independent Store-authority and adapter review found no
outstanding must-fix issue.

Next: connect exact candidate identity to installed native resolution and original
Agent admission, establishing selected-binding custody and first-Turn provenance
before live expected-binding activation. Keep the remaining public facets,
component ports, atomic root publication and current-authority activation gates
explicit; HP-1–3 and V1–V7 remain open. Physical Sandbox and separate release
ownership are unchanged.


### Initial native adoption checkpoint — 2026-11-29

Baseline: signed `45920cc6f222e2c159754ef0cc630504871f606d`.
That commit records the durable candidate slice's exact 28 owned paths, with
verified parent/tree/signature and unchanged working-file hashes. No push
occurred. The initial native adoption slice below was committed as signed
`bc7a28a8b40b6edfe974d6737d59b43ff3ea9324` with its exact 26 owned paths,
verified parent/tree/signature and unchanged working-file hashes; no push.

- `Service::harnesses().bind_native` checks exact durable/native metadata,
  caller, Agent and journal identity. The host attests the installed native
  roots; settings and implementation replacement are unsupported. A validated
  guard borrows the original Agent across synchronous Store publication, then
  installs real system instructions and model/tool/output ceilings infallibly.
  Failure before publication leaves the Agent unchanged.
- Core retains exact provider selection and native lifetime custody. Registration,
  model and frozen policy replacement are refused; current grant revocation
  remains with the same ToolBindingAuthority. No public Any/component invocation
  trait or additional runtime was introduced.
- Hosted child/depth caps are checked by the original Actor Envelope. Direct
  execution requires zero child/depth and no registered Control/Unknown effects.
  Original Agent system/output bounds remain authoritative.
- Schema 64 adds initial binding fields to the original Agent row and immutable
  association with original runs. Initial adoption requires current authority,
  writer ownership, original quiescence and no prior Turn. Existing workflow,
  routing, planner/delegation and subagent custody also blocks adoption, including
  work admitted before the first Agent Turn. Same-binding restoration is
  idempotent; replacement is refused.
- Journal preflight validates actual actor/private candidate access before
  context/Prompt hooks. Final admission rechecks the pin and records it in the
  original transaction. Retry retains its original association. Missing native
  custody refuses even after reopen; historical unbound runs remain unlabelled.
- New native binding/Turn reads and shared `harnesses.binding` expose exact
  selection or explicit absence. Attached Rust and MCP share the checked read
  contract; persistent baseline is 24 methods, with optional creation/close.
  Binding reads make no executable-readiness claim.
- TurnStart/JSONL format, original Agent/Actor/Queue/controller/Run owners,
  physical Sandbox and dependency cuts remain unchanged.

Validation passed:

```sh
cargo test -p aw-store --lib --locked --offline harness -- --test-threads=1
cargo test -p aw-agent-core --lib --locked --offline control::tests::
cargo test -p aw-host --features harness,service --test harness_admission --locked --offline
cargo test -p aw-control --features schema --locked --offline
cargo test -p aw-client --test control --locked --offline
cargo test -p aw-mcp --features server --locked --offline server::
cargo test -p aw-cli --no-default-features --features mcp-server,client --locked --offline --test host_control -- --test-threads=1
cargo clippy -p aw-cli -p aw-agent-core -p aw-store -p aw-host -p aw-control -p aw-client -p aw-mcp --features aw-control/schema,aw-host/harness --lib --locked --offline --no-deps -- -D warnings
cargo clippy -p aw-host -p aw-store --features aw-host/harness,aw-host/service --lib --locked --offline --no-deps -- -D warnings
cargo check -p aw-control --no-default-features --locked --offline
cargo check -p aw-host --no-default-features --locked --offline
cargo check -p aw-agent-kernel --no-default-features --features alloc --locked --offline
```

Results: 2 Store scenarios, 24 existing controller tests, 1 real native admission
scenario, 14 shared-contract tests, 5 attached-client tests, 3 MCP tests and
1 real stdio/SDK/MCP integration scenario passed (50 distinct tests). Strict
library Clippy, default/minimal builds and dependency-tree assertions passed.
The reduced CLI integration build emitted three existing dead-code warnings in
unmodified sessions/main/subagents paths; the full-feature strict library check
passed.

The native scenario proves actual provider-visible instructions, configured
limits, failed replacement preserving state, unjournaled refusal, retained
component lifetime, exact original Turn identity, and inert reopen followed by
same-binding restoration. Store scenarios cover populated 63 → 64 migration,
pre-Turn workflow custody, both authority gates and revocation, held admission,
actual-actor isolation, immutable provenance, retry pins and legacy absence.
The existing controller test additionally exercises live Envelope child/depth
limits. Protocol/client scenarios verify required null and exact target
correlation; real MCP/SDK reads verify legacy absence.

Review caught two concrete boundaries: a bound native Agent must retain its
journal, and pre-Turn workflow custody must prevent initial adoption. Both were
fixed and exercised. The final Store rerun also passed after moving current
Project authorization before an absent-Turn response and extending that same
revocation scenario. Source and adapter review has no outstanding must-fix item.

Installed toolchain: Rust/Cargo 1.95.0; pinned 1.98.1 remains unqualified here.
All 20 changed Rust files are formatted; owned whitespace, 16 JSON examples and
43 relative links pass. Exact 26 owned paths (4 new source/migration files);
scoped index is clean. No Cargo dependency or lockfile changes.

Next: carry explicit harness constraints through the original pipeline/controller
and retry admissions, then add expected-binding activation and exact runtime
installation at the original admission boundary. Live component replacement
still requires atomic root publication and existing continuation/retirement
guards. Remaining public facets/component ports and HP-1–3/V1–V7 exits remain open.


### Original operation constraint checkpoint — 2026-11-29

Baseline: signed `bc7a28a8b40b6edfe974d6737d59b43ff3ea9324`, which committed
the initial native adoption slice's exact 26 paths after verifying parent, tree,
signature and unchanged working-file hashes. No push. The operation-constraint
slice below was committed as signed `a377bb36ee1cf3cc8f0398a1e4d375cb509dc711`
with its exact 13 owned paths and unchanged working-file hashes. Signature
verification reports a cryptographically good key matching the accepted parent;
local signer trust is unknown because the host has no allowed-signers file.

- Schema 65 preserves exact original-run associations, records new explicitly
  unbound admissions and leaves historical absence unchanged. Populated
  predecessor fixtures exercise the normal exclusive migration path.
- Targeted new pipeline admission captures its harness transactionally after
  replay resolution. Untargeted new pipelines capture the first actual Agent
  target once. Later steps retain that target and constraint; legacy pipelines
  never acquire reconstructed defaults.
- Original step rows retain one-time target, effective-prompt digest and native
  run linkage. The journal accepts original run/attempt IDs, checks current
  owner/input/target and associates the native run in the admission transaction.
  Settlement verifies the actual linked original Turn and result.
- Retry constraints come from the first original run, independently of a new
  branch's default. Original actor, head, provider destination, prompt, persisted
  permission and retry ceiling are checked before Prompt and final admission.
  Missing exact native custody refuses; no automatic substitute is installed.
- Active Turns retain their original constraint. Current private-candidate
  authority is rechecked before context/Prompt projection and every provider
  invocation, including later model rounds/retries.
- Scoped operation guards identify each binding instance. Admission captures
  all pending hints before scheduling its blocking worker, so cancellation
  cannot erase lineage or consume a later binding. Dropping an older guard
  cannot clear a replacement binding with the same textual ID.
- CLI pipeline templates render once; original raw input and effective prompt
  remain distinct. Durable retry uses its already-rendered original prompt.
  New pipeline preflight errors settle through the original failure owner.
- No new execution owner, scheduler, universal component trait, dependency,
  control method or MCP tool was added. Routing/planner constraints and live
  activation remain pending; their existing conservative adoption gates remain.

Validation passed:

```sh
cargo test -p aw-store --features pipelines --lib --locked --offline pipelines::tests:: -- --test-threads=1
cargo test -p aw-store --features pipelines --lib --locked --offline harness -- --test-threads=1
cargo test -p aw-store --features pipelines --lib --locked --offline scoped_retry_binding -- --test-threads=1
cargo test -p aw-host --features harness,service --test harness_admission --locked --offline
cargo test -p aw-agent-core --lib --locked --offline control::tests::
cargo clippy -p aw-cli -p aw-agent-core -p aw-store -p aw-host --features aw-host/harness --lib --locked --offline --no-deps -- -D warnings
cargo check -p aw-cli --locked --offline
cargo clippy -p aw-host -p aw-store --features aw-host/harness,aw-host/service --lib --locked --offline --no-deps -- -D warnings
cargo test -p aw-cli --no-default-features --features mcp-server,client --locked --offline --test host_control -- --test-threads=1
```

Results: 38 distinct tests passed: 7 existing pipeline tests, 4 harness scenarios
(including the new pipeline scenario), 1 scoped-binding lifecycle scenario,
1 real native harness scenario, 24 existing controller tests and 1 real
stdio/SDK/MCP scenario. Full CLI compilation and strict library Clippy passed,
including the Store feature cut without pipelines. The final full CLI check
also passed after the last preflight-error ownership fix. The reduced CLI
integration build retains the same three pre-existing dead-code warnings
(`bind_execution_owner`, `config_path`, `authorize_decision`).

The focused new scenarios cover populated 64 → 65 migration, exact/unbound/legacy
provenance after reopen, two steps retaining R1 after a newer desired default,
real admission with raw input different from rendered prompt, forged
settlement/retarget refusal, retry across a fork, current access revoked between
preflight/admission, immutable associations and scoped cleanup. Earlier
candidate/adoption predecessor fixtures were updated for the additive schema;
their final rerun passes. Review found and resolved the queued-worker
cancellation race, effective-template input mismatch and missing repeated
candidate authority check. No reviewed must-fix item remains.

All eight changed Rust roots are formatted; owned whitespace and plan examples
are checked. No Cargo or lockfile changes. Installed toolchain remains
Rust/Cargo 1.95.0; the pinned 1.98.1 toolchain is not qualified here.

Next: complete original routing/planner constraint propagation where required,
then expected-binding activation and exact native installation at eligible
original admission. Atomic component publication, continuation/retirement custody,
remaining public facets and HP-1–3/V1–V7 exits remain open.

### Routing/source checkpoint — 2026-11-29

Baseline: signed `a377bb36ee1cf3cc8f0398a1e4d375cb509dc711`.
Committed as signed `da2c48060a1dbef682e422c5e9559d490779b6e2` with its exact
18 owned paths and unchanged working-file hashes. The signature is
cryptographically good and matches the accepted parent key; local signer trust
remains unknown because the host has no allowed-signers file. No push.

- Schema 66 records immutable original routing source constraints without
  backfilling historical operations. Exact, explicitly unbound and legacy
  constraints remain distinct.
- Bound SessionHandle route admission accepts the complete RoutingInput and
  captures original workflow/active-run/default provenance in the original
  admission transaction. Working admission checks the actual actor, source
  cursor, canonical effective-prompt evidence, selected provider/model and
  current candidate authority before consuming its original receipt.
- Routing uses a scoped binding guard. Working preparation must match the
  retained native constraint; changing a desired default cannot replace it.
  A queued retry cannot acquire an unrelated classifier receipt.
- Classifier and planner calls retain their own fixed tool-free protocols.
  The parent harness supplies source provenance and current access checks;
  it is not represented as their executed native composition.
- Planner and delegation gates reuse the exact original parent Turn's run.
  Child classifier preflight, budget reservation and route consumption also
  require their original reserved allocation and matching parent constraint.
  Revocation prevents new paid work; factual settlement preserves known usage.
- Child journals forward native harness validation/admission. Children retain
  their own composition, and same-account child routing reuses the parent's
  authorized provider custody without replacing its grant.
- `Agent::frozen_provider_selection()` exposes the actual retained selection
  after current validation. Main routing requires matching configured target
  identity and retains that selection instead of registering a replacement.
- No duplicate planner snapshot table, new execution owner, generic component
  trait, dependency, Control method or MCP tool was added.

Validation passed on Rust/Cargo 1.95.0:

```sh
cargo test -p aw-host --features harness,service --test harness_admission --locked --offline
cargo test -p aw-cli --bin aw --locked --offline typed_routing_planner_and_guardian_step_gate_use_same_parent_actor -- --test-threads=1
cargo test -p aw-cli --bin aw --locked --offline stable_agent_survives_initial_turn_continues_and_closes_without_reallocation -- --test-threads=1
cargo test -p aw-store --features routing,pipelines --lib --locked --offline harness -- --test-threads=1
cargo test -p aw-store --features routing,pipelines --lib --locked --offline routing::tests:: -- --test-threads=1
cargo check -p aw-cli --locked --offline
cargo clippy -p aw-cli -p aw-agent-core -p aw-store -p aw-host --features aw-host/harness --lib --locked --offline --no-deps -- -D warnings
cargo clippy -p aw-host -p aw-store --features aw-host/harness,aw-host/service --lib --locked --offline --no-deps -- -D warnings
cargo clippy -p aw-store --features routing --lib --locked --offline --no-deps -- -D warnings
```

Results: 17 distinct tests passed: six harness Store scenarios, eight additional
routing scenarios, one native harness scenario and two extended child runtime
scenarios. Full CLI compilation and strict library Clippy passed, including
host harness/service and routing-only Store feature cuts. The child runtime
tests passed against the CLI binary after correcting their fixture to use the
original SessionHandle. The initial library filter selected zero tests and is
excluded from the count.

The focused scenarios cover populated 65 → 66 migration, reopened exact/
unbound/legacy provenance, workflow → routing → working admission, original
retry lineage, mismatched actor/input/provider/native preparation, current
candidate revocation before paid work, original parent/allocation liveness and
known usage after revocation. Review also resolved a cursor/Store lock-order
risk and the child classifier's missing original-allocation source gate.

All 13 changed Rust roots pass exact-root formatting. Owned whitespace,
15 JSON examples and 34 relative links pass. The slice owns 18 paths;
the scoped index is clean. No Cargo or lockfile changes. The pinned 1.98.1
toolchain remains unqualified here.

Next: expected-binding activation and exact native installation at eligible
original admission. Atomic component publication, continuation/retirement
custody, remaining public facets and HP-1–3/V1–V7 exits remain open.

### Native activation checkpoint — 2026-11-29

Baseline: signed `da2c48060a1dbef682e422c5e9559d490779b6e2`.
Committed as signed `3df3c2bd587f9914e65d98972e7ef1a55287d1ce`; no push.

- Canonical `ActivateHarnessRequest` requires exact Agent/candidate, positive
  expected binding and explicit next-Turn boundary. `HarnessActivationReceipt`
  records original request identity and resulting selection, without conflating
  publication with ongoing readiness.
- Store preflight returns an original receipt or opaque prepared capability.
  Final commit rechecks current authority, writer, lifecycle, exact pins and
  outstanding custody, then commits binding/Agent revision/audit/locator together.
  A new key advances the binding once, including explicit same-candidate
  reselection. No new table, schema version, revision clock or dependency.
- Native activation validates the actual Agent/journal and exact component graph,
  stages instructions/ceilings under exclusive access, then installs only after
  a fresh commit. Original provider selection, component custody, history, tools
  and grants remain with their owners. Settings and component replacement remain
  unsupported; original Actor Envelope checks still own child/depth limits.
- Historical and concurrent key replay return original facts without installing.
  Rollback uses a new key and current expected binding. Restart derives and
  verifies the exact current generation, including A → B → A changes.
  Missing preparation refuses execution.
- Original-work guards cover active/claimed/uncertain execution, live workflows,
  captured targets of initially untargeted pipelines and eligible retry forks.
  The retry predicate includes original/previous attempt branches and
  same-Session branches at the original head. Settled historical worktree and
  delegation metadata do not independently block activation.
- Shared operation lookup projects native activation receipts through Control,
  attached Rust and MCP. Executable shared activation remains unadvertised until
  a trusted installer is bound to the actual live Agent owner.

Validation passed:

```sh
cargo test -p aw-control --features schema --lib --locked --offline
cargo test -p aw-store --features routing,pipelines --lib --locked --offline harness -- --test-threads=1
cargo test -p aw-store --features routing,pipelines --lib --locked --offline pipelines::tests:: -- --test-threads=1
cargo test -p aw-host --features harness,service --test harness_admission --locked --offline
cargo test -p aw-cli --no-default-features --features mcp-server,client --test host_control --locked --offline -- --test-threads=1
cargo clippy -p aw-agent-core --lib --locked --offline --no-deps -- -D warnings
cargo check -p aw-cli --locked --offline
cargo clippy -p aw-cli -p aw-control -p aw-agent-core -p aw-store -p aw-host --features aw-host/harness --lib --locked --offline --no-deps -- -D warnings
cargo clippy -p aw-host -p aw-store --features aw-host/harness,aw-host/service --lib --locked --offline --no-deps -- -D warnings
cargo check -p aw-host --no-default-features --features harness --locked --offline
cargo check -p aw-control --no-default-features --locked --offline
```

Results: 30 distinct tests passed: 14 shared-contract tests, seven Store harness
scenarios, seven additional pipeline scenarios, one real native activation
scenario and one real stdio/SDK/MCP compatibility scenario. Full CLI compilation
and strict library Clippy passed, including the smaller host/service and
Store-free host+harness/default-control feature cuts. The reduced CLI integration
build retains the same three pre-existing dead-code warnings
(`bind_execution_owner`, `config_path`, `authorize_decision`).

The real native scenario runs R1 → R2 → rollback with actual provider messages,
changed limits, original custody and exact Turn associations, then reopens and
restores binding generation three. Store scenarios cover active-Turn races,
revocation after preflight, concurrent same-key replay, competing CAS, changed
key semantics, same-candidate reselection, immutable historical provenance,
untargeted pipeline ownership between steps and eligible fork retry custody.
The first regression run was cancelled after its new test fixture held a Store
connection across a public API call; that guard was released before the final
passing rerun. No production lock change was required. Independent review has
no outstanding must-fix finding.

All 12 changed Rust roots pass formatting, including the corrected test root.
Owned whitespace and plan examples/links pass. There are 16 owned paths, with
one new original-operation module; the scoped index is clean. No Cargo/lockfile
changes. Installed Rust/Cargo is 1.95.0; pinned 1.98.1 remains unqualified here.

Next: bind the trusted native installer to the original live Agent driver and
expose executable activation through shared Control/attached Rust/MCP. Exact
resolution of older retained closures, atomic component publication,
continuation/retirement custody, remaining public facets and HP-1–3/V1–V7 exits
remain open.

### Shared original-driver activation checkpoint — 2026-11-29

Baseline: signed `3df3c2bd587f9914e65d98972e7ef1a55287d1ce`.
Committed as signed `3bbf77029fe6c257769e71ac54270caff8171e7e`; no push.

- Added canonical keyed `harnesses.activate` Call/Method/result/schema, attached
  `StdioClient::harnesses_activate` and MCP `aw_harnesses_activate`. Successful
  responses correlate the exact Agent, candidate and expected next generation.
- Optional `HarnessActivator` binds the trusted caller/origin to persistent
  Control. Discovery advertises activation only when that capability exists;
  absence returns Unsupported/NotStarted without original mutation custody.
- `Harnesses::activate_installed` shares native validation/CAS/installation while
  reusing the Agent's already retained concrete closure. It needs `service`
  alone; generic preparation methods retain their additional `harness` feature.
- The original driver exposes the capability only for an adopted native Agent.
  Its bounded commands share the Queue admission mutex and run before the next
  claim. Preflight rejects active original work before enqueue; a self-MCP call
  cannot wait on its own Turn. Bounded wake draining cannot starve queue claims.
- Key replay precedes availability, including after withdrawal. Existing entered
  mutation work survives response loss. Stop/close reject or release remaining
  waiters. The first adapter targets its own bound Agent; the CLI attaches it
  conditionally. Unadopted hosts continue to omit executable activation.

Validation passed:

```sh
cargo test -p aw-control --features schema --lib --locked --offline
cargo test -p aw-client --test control --locked --offline
cargo test -p aw-mcp --features server --lib --locked --offline
cargo test -p aw-host --features harness,service --test harness_admission --locked --offline
cargo test -p aw-cli --no-default-features --features mcp-server,client --test host_control --locked --offline -- --test-threads=1
cargo test -p aw-cli --lib --no-default-features --features mcp-server,client --locked --offline agent_lifecycle::driver_tests::original_root_driver_coalesces_wakes_and_detaches_without_cancelling_work -- --exact --test-threads=1
cargo check -p aw-cli --locked --offline
cargo check -p aw-host --no-default-features --features service --locked --offline
cargo check -p aw-host --no-default-features --features harness --locked --offline
cargo check -p aw-control --no-default-features --locked --offline
cargo clippy -p aw-cli -p aw-control -p aw-host -p aw-client -p aw-mcp --features aw-host/harness --lib --locked --offline --no-deps -- -D warnings
cargo clippy -p aw-host -p aw-control -p aw-client -p aw-mcp --features aw-host/service,aw-mcp/server --lib --locked --offline --no-deps -- -D warnings
```

Results: 45 distinct tests passed (14 control, five attached client, 23 MCP,
one native activation, one original stdio/SDK/MCP compatibility scenario and
one original-driver scenario). The driver scenario uses the same actual
provider, observes original instructions for the first three Turns and updated
instructions on the fourth, and checks busy rejection plus replay during a Turn
and after shutdown. The attached fixture qualifies precision, uncertain receipt
recovery and malformed replies; it is not claimed as native execution evidence.

The initial driver run exposed an unsupported fixture output ceiling; the
fixture now uses 32 KiB and passes with an Actor Envelope derived from its actual
installed options. No production behavior was relaxed. Full CLI compilation,
strict library Clippy and smaller feature cuts pass. Reduced CLI builds retain
only the three previously recorded dead-code warnings. All 16 changed Rust
roots pass formatting; owned whitespace, 15 JSON examples and 41 relative links
pass. There are 20 owned paths and the scoped index is clean. No dependency,
lockfile or schema change. Rust/Cargo 1.95.0 is qualified here; pinned 1.98.1 is not.

Independent review found no outstanding must-fix. Remaining foundation work:
exact component resolution and atomic composition publication, overlapping old
closures, continuation/state retirement, remaining public facets and HP-1–3
exit qualification. This slice does not make arbitrary component replacement
or in-Turn activation executable.

### Atomic native extension publication checkpoint — 2026-11-29

Baseline: signed `3bbf77029fe6c257769e71ac54270caff8171e7e`.
Committed as signed `10f7c9828913659e83f70bb335111b30e8be832d`; no push.

- Added `ExtensionRegistry`, namespace-scoped `ExtensionRegistration` and owned,
  cheaply cloneable `ExtensionRegistrySnapshot`. One actual typed snapshot holds
  EventType, EventHandler and View definitions, published through the existing
  `StagedRegistry`/`Publisher`; no second inventory or effect owner.
- Atomic registration reuses leaf insertion/validation. A rejected contribution
  aborts the whole candidate even when its callback catches the error. Empty or
  stale registrations publish nothing; a concurrent original leaf mutation wins
  its own publication and makes the staged successor conflict.
- Existing leaf APIs and standalone constructors remain usable. Their revision
  and expected-revision arguments stay leaf-local. Private per-registration
  identities prevent foreign or abandoned-stage handles from matching later
  registrations with identical metadata; unrelated publication preserves handles.
- Root snapshots give coherent typed lookups and deliberately retain exact
  definitions after publisher handles drop. They provide no grants/readiness.
  View removal preserves original owner/reader and implementation Arc/Weak
  quiescence; shared roots also require sibling facades/snapshots to release.
- The existing Store scenario now atomically registers a typed Event, actual
  Indexer and View, publishes through the original authorized Store, decodes
  original delivery, invokes the handler and projects its result through native
  and wire Views before original ACK. Replay/suspend/backlog behavior is preserved.

Validation passed:

```sh
cargo test -p aw-agent-core --lib --locked --offline event_type::tests:: -- --test-threads=1
cargo test -p aw-agent-core --lib --locked --offline event_handler::tests:: -- --test-threads=1
cargo test -p aw-agent-core --lib --locked --offline view::tests:: -- --test-threads=1
cargo test -p aw-agent-core --lib --locked --offline extension_registry::tests:: -- --test-threads=1
cargo test -p aw-store --lib --locked --offline event_handler::tests::handler_receipt_replays_until_ack_and_suspend_preserves_backlog -- --exact --test-threads=1
cargo test -p aw-store --lib --locked --offline agent_job_events::tests::attached_turn_commits_root_and_exact_turn_events_until_exact_ack -- --exact --test-threads=1
cargo test -p aw-host --features harness --test harness --locked --offline
cargo test -p aw-cli --bin aw --locked --offline view_projection::tests::include_errors_and_output_budget_preserve_authoritative_core -- --exact --test-threads=1
cargo check -p aw-agent-core --locked --offline
cargo check -p aw-cli --locked --offline
cargo check -p aw-host --no-default-features --features harness --locked --offline
cargo check -p aw-cli --no-default-features --locked --offline
cargo clippy -p aw-agent-core --lib --locked --offline --no-deps -- -D warnings
cargo clippy -p aw-store --lib --locked --offline --no-deps -- -D warnings
cargo clippy -p aw-cli -p aw-host -p aw-agent-core --features aw-host/harness --lib --locked --offline --no-deps -- -D warnings
```

Results: eight distinct focused scenarios passed, with no failed runtime test.
The complete root scenario was rerun after strengthening failed-stage checks
for all three families and adding snapshot cloning. Full CLI and strict library
checks passed. The minimal CLI check reports two dead-code warnings in unchanged
`configured_agent_options` and `local_provider_account`; the Store-free host
harness cut passes. Six Rust roots, owned whitespace, 15 JSON examples and
41 relative links pass. Ten owned paths include one new core module; the scoped
index is clean. No dependency, lockfile or schema change. Installed Rust/Cargo
1.95.0 is qualified; pinned 1.98.1 remains unqualified here.

Independent review found no outstanding must-fix. This root publishes definitions
for its three supported families; it does not resolve the complete harness
dependency graph, install code through MCP or replace a running Agent's components.
SourceDriver/SandboxDriver/VaultProvider retain their original maintenance owners.
Next foundation work connects exact harness resolution to coherent native
snapshots and adds remaining typed component families with their original
activation/retirement boundaries. HP-1–3 exits remain open.

### Snapshot-backed native preparation checkpoint — 2026-11-29

Baseline: signed `10f7c9828913659e83f70bb335111b30e8be832d`.
Committed as signed `bcb1dc1e346a43ecbe274c8ab932052db2ac5abe`; no push.

- Added `FrozenComponents::from_snapshot` and `SnapshotResolver` in the existing
  optional host harness module. The shared graph normalizer runs before the
  callback; three concrete typed methods resolve Event, EventHandler and View
  registrations from one owned snapshot.
- Exact declared references, private registration membership, role, owner/local
  ID and schema contract must agree. Every declared binding in these three roles
  must resolve. Caught lookup errors still reject construction; a registration
  published later cannot resolve through an earlier snapshot. View namespace comparison
  preserves the original owner/local-ID split.
- `Frozen<T>` retains the coherent snapshot beside the application's concrete
  bundle. Existing `PreparedHarness<T>` and original Agent installation share
  that custody, without serialization, another registry or per-call resolution.
  Stable implementation revisions, dependency declarations and arbitrary `T`
  fields remain trusted-host assertions; publication counters are not code IDs.
- Extended two existing scenarios. Public composition preserves its canonical
  digest fixture, checks the new resolver's failure boundaries, invokes actual
  typed Event/handler/native+wire View paths and preserves original Arc/Weak
  retirement. The journaled Agent scenario independently proves snapshot-only
  definition custody through real Turns, activation, rollback, reopen and exact
  restoration; optional Views are not claimed as new fixed-loop behavior.

Validation passed:

```sh
cargo test -p aw-host --features harness --test harness --locked --offline
cargo test -p aw-host --features harness,service --test harness_admission --locked --offline
cargo check -p aw-host --no-default-features --features harness --locked --offline
cargo check -p aw-cli --locked --offline
cargo clippy -p aw-host --features harness,service --lib --locked --offline --no-deps -- -D warnings
```

Results: both existing integration scenarios passed; no failed runtime test.
The Store-free harness cut, full CLI check and strict host library Clippy passed
without warnings. Four changed Rust roots pass formatting; owned whitespace,
15 JSON examples, 41 relative links and document fences/newlines pass. No new
fixture, dependency, lockfile, schema, wire operation or runtime owner. Installed
Rust/Cargo 1.95.0 is qualified; pinned 1.98.1 remains unqualified here.

Eight owned paths contain this implementation, two integrated test extensions
and four plan updates. Independent production review found no outstanding
must-fix. Further work adds the remaining typed component contracts and their
stable implementation identity, activation and retirement integration; automatic
resolution of arbitrary portable references and executable component replacement
remain open. HP-1–3 exit conditions are unchanged.

### Registered native Hook revisions checkpoint — 2026-11-29

Baseline: signed `bcb1dc1e346a43ecbe274c8ab932052db2ac5abe`.
Committed as signed `484c75ccfd0423397211f28f6edbddc17f3053f8`; no push.

- Added typed `HookRegistry`, `HookRegistryReader`, `HookKey<H>` and
  `HookDescriptor` over the existing native `Extension` contract. Hooks now
  participate in the same `DefinitionSnapshot`, namespace-scoped registration
  and coherent native lookup as Events, EventHandlers and Views.
- Exact `(extension, id, implementation_revision)` registrations are immutable;
  R1/R2 can coexist without a latest alias or code substitution. Stable revision
  tokens are publisher-supplied bounded identifiers, separate from schema,
  registration identity and publication generation. Publishing/looking up a
  Hook calls no implementation method, including its runtime name accessor.
- The leaf reuses original staged publication, native handle storage and
  conservative owner/reader/snapshot/Arc/Weak withdrawal. No Agent, hook dispatcher,
  continuation or retirement owner was added. Native invocation stays on the
  existing selected Arc through the original ordered extension pipeline.
- `SnapshotResolver::hook` checks exact declared reference and typed membership,
  including the recorded implementation revision. Hook declarations join the
  existing complete-coverage and caught-error rejection checks. Other families'
  implementation labels and all dependency manifests retain host attestation.
- The existing journaled Agent scenario now executes a real registered Prompt
  hook. The provider sees its prefix while accepted user/history data stays
  intact. R2 publication and alternative preparation do not retarget installed
  R1; changed hook-graph activation is refused. Compatible activation, rollback,
  exact restoration, current provider revocation and original custody still pass.

Validation passed:

```sh
cargo test -p aw-agent-core --lib --locked --offline hook_registry::tests:: -- --test-threads=1
cargo test -p aw-host --features harness --test harness --locked --offline
cargo test -p aw-host --features harness,service --test harness_admission --locked --offline
cargo test -p aw-agent-core --test sdk --locked --offline
cargo check -p aw-cli --locked --offline
cargo check -p aw-host --no-default-features --features harness --locked --offline
cargo check -p aw-cli --no-default-features --locked --offline
cargo clippy -p aw-agent-core -p aw-host --features aw-host/harness,aw-host/service --lib --locked --offline --no-deps -- -D warnings
```

Results: one new coherent registry scenario, two extended existing harness
scenarios and all 14 existing SDK tests passed (17 total; no failed runtime test).
Full/minimal CLI and the Store-free host harness cut pass. The minimal CLI still
reports the two unchanged dead-code warnings in `configured_agent_options` and
`local_provider_account`; strict changed-library Clippy passes. Six Rust roots,
owned whitespace, 15 JSON examples, 41 relative links and document fences/newlines
pass. No dependency, lockfile, Store schema or wire-operation changes. Installed
Rust/Cargo 1.95.0 is qualified; pinned 1.98.1 remains unqualified here.

Ten owned paths include one new core module, two existing scenario extensions
and four plan updates. Independent review found no outstanding must-fix.
An explicitly ordered hook/context selection and guarded next-Turn replacement
remain the next executable integration boundary: the normalized component graph
is a set, not a dispatch sequence, and existing continuation/admission guards
must remain authoritative. Broader ContextProgram, Strategy and remaining
component-family contracts remain open; HP-1–3 exits are unchanged.

### Ordered native Hook recovery and comprehensive handoff — 2026-11-29

Entry HEAD: `484c75ccfd0423397211f28f6edbddc17f3053f8`, branch `main`.
The interrupted ordered-Hook slice is preserved and uncommitted across 16 Rust
paths and its four original plan documents. No source changes, commits or push
were made in this recovery/documentation turn. The scoped index was empty;
reserved UX staging remained opaque. Local upstream is still `746101e`, 24
commits behind local HEAD; no fetch was performed.

Fresh validation on the preserved source:

```sh
cargo test -p aw-control --features schema --lib --locked --offline
cargo test -p aw-host --features harness --test harness --locked --offline
cargo test -p aw-host --features harness,service --test harness_admission --locked --offline -- --nocapture
cargo test -p aw-agent-core --test sdk --locked --offline
```

Results: **30 distinct tests passed, zero failures** (14 control/schema, one
native preparation, one original Agent admission/activation, 14 core SDK).
All 16 dirty Rust roots pass `rustfmt --check --edition 2021`. An initial
read-only check assumed edition 2024; manifest-confirmed edition 2021 passes,
and no formatting mutation occurred. Installed Rust/Cargo 1.95.0 was used;
pinned 1.98.1 remains unqualified.

The native scenario passes binding generations 1–5: initial selected Hooks,
compatible instructions/limits, exact R2/reordered Hooks, explicit empty managed
suffix, then rollback. Historical replay leaves generation five installed;
missing restart preparation refuses, exact restoration succeeds, and current
provider revocation remains effective. Fixed host Hooks survive throughout;
generated prefixes do not enter accepted history. The former empty-rollback
conflict does not reproduce. Its old intermediate source/log was unavailable,
so no historical root cause or speculative fix is claimed.

Known remaining issue: the harness-only build warns that
`PreparedHarness::ordered_hooks` is unused because its consumer requires
`service`. Review a narrow feature-boundary correction. Final affected
adapter/Store/dependency checks, strict feature-cut Clippy, full CLI/default/
minimal builds and broader platform/pinned toolchain gates were not rerun.
HP-1–3 and V1–V7 stay open. No benchmark or external paid-model claim.

Documentation now links the complete retained context through
[the November 29 comprehensive handoff](../../archive/2026-q4/notes/AW-LIVE-HARNESS-FULL-COMPREHENSIVE-HANDOFF-2026-11-29.md)
and [copy-ready prompt](../../archive/2026-q4/notes/AW-LIVE-HARNESS-NEXT-AGENT-2026-11-29.md).
The handoff records all 25 harness commits, three preceding DL-200 bridge
implementations, the cumulative historical handoffs and direct current paths to
all 143 archived original plan records. Current pointers and narrowly stale
schema/MCP/activation status are reconciled; historical records remain intact.

Next: finish this slice's focused final checks, then supply a trusted native
preparation resolver at the original adopted Agent driver for configured shared/
attached/MCP Hook replacement. Auxiliary exact admission, overlapping older
closures, continuation/state retirement and remaining component/public contracts
remain independent pending foundation work. No new runtime owner or relaxed
authority/CAS boundary is authorized by the handoff.

### Trusted original-driver native preparation checkpoint — 2026-11-29

Entry and checkpoint HEAD: `484c75ccfd0423397211f28f6edbddc17f3053f8`,
branch `main`. L5 only, same worktree. The preserved ordered-Hook work and
this continuation remain uncommitted. No staging, commit, push, tag, release,
deployment or history rewrite. Reserved UX and its staging were not inspected.
The physical Sandbox remains frozen. Product 0.15.0 and Store schema 66 unchanged.

**Preserved-slice completion came first.** The only warning correction is
`#[cfg(feature = "service")]` on the private `PreparedHarness::ordered_hooks`
accessor. Adapter/Store tests, strict affected feature cuts, default/minimal CLI
checks and normal dependency boundaries passed before adding resolver behavior.
The earlier empty-suffix rollback issue still does not reproduce; no speculative
rollback change was made.

**Delivered native boundary:**

- `HarnessResolver` is an optional trusted capability bound when the original
  adopted Agent driver starts. A closure can implement it. It receives only the
  currently authorized immutable candidate, never an Agent/Store/CallContext grant.
- `NativeHarnessPreparation` is opaque, clonable native custody constructed only
  from checked `PreparedHarness<T>`. It retains normalized definition/digest,
  checked ordered Hook handles and original snapshot/native `T`; no serialization,
  raw constructor, downcast or replacement registry is added.
- `Harnesses::activate_prepared` shares the existing native activation helper.
  The direct typed `activate_native` path remains available without an extra
  metadata clone. Service-only compilation does not enable the harness feature.
- `start_driver_with_harness_resolver` / `start_with_harness_resolver` configure
  the existing root driver. Current-authority/replay/busy preflight precedes
  resolution; resolution stays outside Queue admission. Admission and installation
  repeat authoritative checks, including expected binding, exact native candidate,
  unchanged base dependencies, lifecycle and current provider authority.
- Unchanged schema/order/graph uses retained installed handles without resolving.
  Historical replay skips resolution and never reinstalls old behavior. Self-MCP
  during an active Turn fails before enqueue rather than waiting for its caller.
  Existing entered-mutation, response-loss and shutdown custody remain intact.
- `Error::Unavailable` reports missing exact native resources through the existing
  bounded static Control mapping. The existing conservative effect state is
  retained; no false no-effect or retry guarantee is introduced.
- Cold activation retains actual old Hook Arcs plus native custody using the
  core's opaque `retain_harness_hook_custody` guard. Rejected and processed native
  preparations are released after leaving admission, including unwind ordering.
  Ordinary Turn work allocates no retention buffer and clones no Hook chain.
  This adds no new lifetime manager or immediate retirement guarantee.
- The root dev-dependency enables `aw-host/harness` only for real integration
  fixtures. Normal product dependencies and Cargo.lock are unchanged.

The expanded existing original-driver scenario uses checked R1/R2 registrations,
the original provider/journal/Queue/Store and actual shared Control adapters. It
observes host-before-selected order on four real Turns and actual R2 Prompt output.
Missing preparation returns MCP Unavailable; mismatched preparation returns
Conflict, with no binding mutation or operation receipt. While one resolver is
paused, attached Rust through real stdio activates R2; the paused caller then loses
CAS. Rollback, historical replay while the chain differs, instructions-only
activation, and MCP R2 activation finish at binding generation 5 with exactly six
resolver calls. Busy/self-MCP, stale, replay and stopped calls add none. Existing
observation, transport loss, cooperative shutdown and explicit close checks remain.
The fixture's pause has a ten-second failure bound.

**Validation, installed Rust/Cargo 1.95.0, locked/offline:**

| Scope | Command / selection | Result |
|---|---|---|
| Preserved adapters | `cargo test -p aw-client --test control` | 5 passed |
| Preserved MCP adapter | `cargo test -p aw-mcp --features server --lib server::` | 3 passed |
| Preserved Store | `cargo test -p aw-store --features pipelines,routing --lib harness -- --test-threads=1` | 7 passed |
| Preserved pipelines | Same package/features, `pipelines::tests:: -- --test-threads=1` | 8 passed; one overlaps harness filter |
| Preserved root control | `cargo test -p aw-cli --no-default-features --features mcp-server,client --test host_control -- --test-threads=1` | 1 passed |
| Preserved original driver | Root lib, `--no-default-features --features mcp-server`, `agent_lifecycle::driver_tests::` | 1 passed |
| Final native preparation/admission | `cargo test -p aw-host --no-default-features --features harness,service --test harness --test harness_admission -- --test-threads=1` | 2 passed |
| Final control/schema | `cargo test -p aw-control --features schema --lib` | 14 passed |
| Final core SDK | `cargo test -p aw-agent-core --test sdk -- --test-threads=1` | 14 passed |
| Expanded driver with attached Rust + MCP | Root lib, `--no-default-features --features mcp-server,client`, exact existing driver scenario | 1 passed |
| Expanded driver without attached-client feature | Same exact scenario, `--features mcp-server` | 1 passed; before only common pause-timeout cleanup |

All Cargo commands above included `--locked --offline`; the exact driver filter is
`agent_lifecycle::driver_tests::original_root_driver_coalesces_wakes_and_detaches_without_cancelling_work`
with `-- --exact --test-threads=1`. The preserved completion group has **25 test
executions / 24 distinct tests**, separate from the final **30-test** native/schema/
SDK suite. Driver reruns are the same scenario, not additional distinct tests.
The first cold driver run exhausted a sixty-second job deadline after 55.62 seconds
of compilation; subsequent complete runs passed in about 4.4 seconds. No failing
assertion remains. Owned job outputs were inspected and acknowledged.

Strict/check commands also passed:

```sh
cargo clippy -p aw-host --no-default-features --features harness --lib --locked --offline --no-deps -- -D warnings
cargo clippy -p aw-host --no-default-features --features service --lib --locked --offline --no-deps -- -D warnings
cargo clippy -p aw-host --no-default-features --features harness,service --lib --locked --offline --no-deps -- -D warnings
cargo clippy -p aw-cli -p aw-agent-core -p aw-host -p aw-control -p aw-store -p aw-client -p aw-mcp --features aw-host/harness,aw-control/schema,aw-mcp/server --lib --locked --offline --no-deps -- -D warnings
cargo check -p aw-host --no-default-features --locked --offline
cargo check -p aw-control --no-default-features --locked --offline
cargo check -p aw-agent-kernel --no-default-features --features alloc --locked --offline
cargo check -p aw-cli --locked --offline
cargo check -p aw-cli --no-default-features --features minimal --locked --offline
```

Edition-2021 formatting passed for all **23** scoped modified Rust roots, with
`skip_children=true`; scoped `git diff --check` passed. Final normal dependency
trees confirm default aw-control and kernel+alloc remain dependency-free, and
host+harness has no aw-store/rusqlite dependency. Strict libraries are warning-free.
Reduced CLI checks retain pre-existing dead-code warnings: sessions'
`bind_execution_owner`, minimal `configured_agent_options` /
`local_provider_account`, and the earlier reduced binary `config_path` /
`authorize_decision`. They were not changed as unrelated cleanup.

**Review and limits:** the native custody guard/drop ordering received independent
source review. The driver fixture intentionally retains its native catalog, so
it is not a final-destructor probe. Current-authority revocation remains directly
covered by the native admission scenario. Trusted native metadata/resolution is
not a hard wall-clock bound. Pinned Rust 1.98.1, whole-workspace/platform checks,
benchmarks and paid external models remain unqualified.

Checkpoint scope is 23 modified Rust paths, one manifest and eight documentation
paths (30 tracked modifications plus the two existing untracked handoff files).
The scoped index remains empty. No new worktree or normal dependency expansion.

**Next:** exact auxiliary-admission selection and retained older-closure/
continuation custody must be defined and implemented through their existing
owners. Auxiliary executors still use fixed host Hooks. Overlapping closures,
continuation/state retirement, broader ContextProgram/Strategy, remaining typed
component/public facets and HP-1–3/V1–V7 exits remain open. Do not infer these gates
from sequential R1/R2 or selected adapter success.

### Exact routing Hook admission checkpoint — 2026-11-29

Entry and checkpoint HEAD remains `484c75ccfd0423397211f28f6edbddc17f3053f8`,
branch `main`. L5 only, original worktree, all work uncommitted and unstaged.
This continuation changes six Rust paths: core Agent/harness/routing/exports,
the existing Store routing owner and the root delegated-routing journal wrapper.
No schema, migration, dependency, normal manifest or lockfile change this turn.
Product 0.15.0 and Store schema 66 remain unchanged.

**Delivered first auxiliary boundary: routing.** An adopted Agent now captures
its fixed host Hooks followed by its exact selected Hooks, original execution
binding, immutable harness pin and native custody in `routing_executor()`.
The captured executor does not retarget when the Agent later changes. Explicit
`RoutingExecutor::new` retains fixed-host behavior. No new owner or registry is
introduced, and other auxiliary executors remain fixed-host.

`HarnessExecutionScope` is immutable native evidence with no public constructor,
serialization or authority. The original RoutingJournal receives it at all five
existing authorization fences and at paid begin. Unaware journals fail closed
for managed admission; explicit fixed-host calls retain compatibility. Store
checks the original Agent/session/branch and exact retained route constraint,
then repeats those checks in its original immediate begin transaction. The
classifier keeps its own tool-free request, ProviderSelection, limits, cancellation
and proposal protocol. The delegated-routing wrapper forwards the same scope
while preserving original budget reservation and conservative paid settlement.

The original begin transaction also appends a local
`routing.classifier_started` fact linked to the existing operation and attempt.
It is excluded from generic commit pages and semantic export. The typed
`routing_harness_admission` read requires the operation owner and current Session
access, plus current private-candidate authority for managed evidence. It checks
the original local Store/Agent/attempt and exact pin without requiring the old
branch head to remain current. Outer `None` means no captured fact; inner `None`
means explicitly fixed-host; a binding means exact managed admission. Historical
source provenance is never promoted into evidence that selected Hooks executed.

The expanded Store scenario covers stale R2 and wrong-Agent refusal before Hooks,
provider or paid begin; host-before-R1 ordering after a test-only future default
change; explicit fixed-host compatibility; revocation during awaited Before and
After Hooks; preservation of paid 7-input/5-output usage; no repeat provider call;
private inspection, generic-page exclusion and reopen after branch advancement.
Real activation remains blocked by outstanding routing custody. The fixture's
manual future-default mutation does not qualify overlapping production closures.

**Validation, installed Rust/Cargo 1.95.0, all Cargo commands locked/offline:**

| Scope | Selection | Result |
|---|---|---|
| Entry resolver baseline | Root lib, no defaults, `mcp-server,client`, exact original-driver scenario | 1 passed |
| Core routing | `aw-agent-core`, no defaults, `routing`, lib `routing::tests::` | 2 passed |
| Expanded Store scenario | `aw-store`, `routing`, exact retained-identity scenario | 1 passed; also included below |
| Store routing | `aw-store`, `routing,pipelines`, lib `routing::tests::` | 9 passed |
| Store pipelines | Same package/features, lib `pipelines::tests::` | 8 passed |
| Native admission/recovery | `aw-host`, `harness,service`, test `harness_admission` | 1 passed |
| Delegated routing | `aw-cli --bin aw`, `typed_routing_planner_and_guardian_step_gate_use_same_parent_actor` | 1 passed |

The final core/Store/native/delegation selections cover **21 distinct tests**;
the entry driver baseline is separate. Expanded Store reruns are the same test.
The first delegated-routing filter used the library target and selected zero;
the corrected binary invocation selected and passed the actual test. No failed
assertion remains. All owned job output was inspected and acknowledged.

Strict/check commands passed:

```sh
cargo clippy -p aw-agent-core --no-default-features --features routing --lib --locked --offline --no-deps -- -D warnings
cargo clippy -p aw-agent-core --no-default-features --lib --locked --offline --no-deps -- -D warnings
cargo clippy -p aw-cli -p aw-agent-core -p aw-store -p aw-host --features aw-host/harness,aw-store/routing,aw-store/pipelines --lib --locked --offline --no-deps -- -D warnings
cargo clippy -p aw-cli --bin aw --features aw-host/harness --locked --offline --no-deps -- -D warnings
cargo check -p aw-cli --locked --offline
cargo check -p aw-cli --no-default-features --features minimal --locked --offline
```

Edition-2021 formatting (`skip_children=true`) passed for all **27** scoped dirty
Rust roots, and scoped `git diff --check` passed. Normal dependency trees still
show dependency-free aw-control/no-defaults and aw-agent-kernel/alloc; host+harness
has no aw-store/rusqlite dependency. Strict targets are warning-free. The reduced
entry driver build retains the pre-existing `bind_execution_owner` warning;
minimal CLI retains `configured_agent_options` / `local_provider_account` warnings.
Pinned Rust 1.98.1, whole-workspace/platform checks and performance remain unqualified.

Independent review found no concrete blocker in exact admission, private evidence,
current-authority fences or original paid settlement. Scope is now 27 modified
Rust paths, one inherited manifest change and eight documentation paths:
34 tracked modifications plus the two existing untracked handoff documents.
The scoped index is empty. No commit, push, tag, release, deployment, history
rewrite or new worktree; reserved UX/staging and the physical Sandbox were untouched.

**Next:** define exact admission and durable custody for the remaining auxiliary
owners through their existing journals before extending managed Hook selection.
Overlapping older closures, continuation/state retirement, broader ContextProgram/
Strategy, remaining typed/public component contracts and the full HP-1–3/V1–V7
foundation exit remain open. Do not weaken current routing quiescence or infer
those gates from the captured executor's retained R1 test.

### Signed publication and exact planner Hook admission checkpoint — 2026-11-29

User authorized commit, push, then continuation. Signed commit
`f33c8c29219836ad76092e8ccc7b71d10bfed8f7` has exact parent
`484c75ccfd0423397211f28f6edbddc17f3053f8` and includes exactly the 36 owned paths
from the prior checkpoint. A temporary index isolated those paths; expected-parent
ref publication and owned-only index refresh preserved unrelated staging. The
scoped worktree/index were clean immediately afterward. Remote `main` was pushed
and independently read back at `f33c8c2`; local tracking comparison is 0 ahead/0 behind.

Bridge environment recovery did not change persistent Git configuration. Signing
was retained; the configured allowed-signers file was absent, so the existing
configured public signing key verified both parent and successor using a temporary
allowed-signers file. HTTPS had an unavailable default CA path and stale/missing
credential helper. Push succeeded over existing SSH authentication with strict
host verification, using GitHub's keys obtained from its official HTTPS metadata
API with the existing NixOS CA bundle. No verification or authentication was disabled.

**The following planner continuation remains uncommitted.** Five Rust paths change:
core Agent/harness/planner/routing and the original Store planner owner. Routing's
existing scope/custody value is now shared privately with planner; neither executor,
protocol nor lifetime owner is merged. No manifest, lockfile, dependency or schema
change. Product 0.15.0 and Store schema 66 remain unchanged. L5 only, same worktree;
reserved UX/staging, unrelated work and physical Sandbox untouched.

**Delivered boundary:**

- Adopted `Agent::planner_executor()` captures its original Agent binding, exact
  harness pin, fixed-host prefix plus selected Hooks and native custody. Explicit
  fixed constructors remain fixed. Unsupported scoped journals fail closed.
- All five original authority fences and paid begin carry the same scope. Store
  validates canonical parent Agent/session/branch and the exact original active
  run constraint from `require_active_parent_turn`, never the latest desired pin.
  Original actor/root/deadline/input/strategy/head/provider checks remain intact.
- The original begin transaction still owns model budget reservation and the
  single planner operation's start. A private local `planner.started` fact records
  original parent run and model ordinal, plus explicit fixed/native selection.
  No extra attempt row, harness table or ledger is introduced.
- `PlannerHarnessAdmission { parent_run_id, ordinal, harness }` is read through
  `planner_harness_admission`. Original operation ownership, current Session and
  private-candidate authority, local Store and exact operation/root/run coordinates
  protect inspection. Historical reads do not require the parent to remain active.
  Absent evidence, explicit fixed and exact native remain distinct; generic event
  pages and semantic export omit the fact.
- Tool-free planner messages/roles/bounds/provider/cancellation/Defer and factual
  paid settlement retain existing behavior. Active-parent and outstanding-planner
  activation blockers are unchanged. This is the native SDK/Store path, with no
  new CLI workflow or shared Control/MCP operation.

The existing Store planner scenario now executes real captured R1/R2/other-Agent
native executors. Wrong-Agent refusal is isolated with the **same** candidate,
digest and generation on a different canonical Agent; the fixture no longer
prepares a second differing revision. Wrong Agent/R2 stop before Hooks, provider,
state or budget mutation. Captured R1 retains host-before-selected order after a
test-only future desired change. Real activation is still refused during the
original parent Turn. Awaited Before revocation prevents spend; After revocation
withholds the proposal while settling known 7-input/5-output usage and no tasks.
A second call does not replay/rebill. Explicit fixed admission, uncaptured work,
private Session-reader refusal, current revocation, generic-page exclusion and
inspection after parent completion/Store reopen are covered.

**Validation — installed Rust/Cargo 1.95.0, locked/offline:**

| Scope | Command / selection | Result |
|---|---|---|
| Core planner | `cargo test -p aw-agent-core --no-default-features --features planner --lib planner::tests::` | 2 passed |
| Core routing regression | Same package, `--features routing`, `routing::tests::` | 2 passed |
| Real Store planner | `cargo test -p aw-store --features routing,pipelines --lib planner::tests::planner_retains_parent_harness_and_settles_usage_after_revocation -- --exact --test-threads=1 --nocapture` | 1 passed; final same-pin fixture 0.82s |
| Real Store routing | Same package/features, `routing::tests::harness_routing_constraints_retain_source_and_working_identity -- --exact --test-threads=1` | 1 passed |
| Native admission/recovery | `cargo test -p aw-host --no-default-features --features harness,service --test harness_admission -- --test-threads=1` | 1 passed |

All commands included `--locked --offline`. **Seven distinct tests**; planner
reruns count once. No failing assertion remains. Owned outputs were read and ACKed.
Strict checks passed:

```sh
cargo clippy -p aw-agent-core --no-default-features --lib --locked --offline --no-deps -- -D warnings
cargo clippy -p aw-agent-core --no-default-features --features planner --lib --locked --offline --no-deps -- -D warnings
cargo clippy -p aw-agent-core --no-default-features --features routing --lib --locked --offline --no-deps -- -D warnings
cargo clippy -p aw-agent-core --no-default-features --features routing,planner --lib --locked --offline --no-deps -- -D warnings
cargo clippy -p aw-cli -p aw-agent-core -p aw-store -p aw-host --features aw-host/harness,aw-store/routing,aw-store/pipelines --lib --locked --offline --no-deps -- -D warnings
cargo check -p aw-cli --locked --offline
cargo check -p aw-cli --no-default-features --features minimal --locked --offline
```

Strict libraries are warning-free. Minimal CLI retains the pre-existing
`configured_agent_options` / `local_provider_account` dead-code warnings.
Edition-2021 formatting with `skip_children=true` and scoped diff checks pass.
Independent production review found no concrete blocker in original run identity,
private inspection, current-authority fences or paid settlement. Pinned 1.98.1,
whole-workspace/platform qualification and performance remain open.

**Checkpoint/next:** five Rust files plus seven documentation files are dirty and
unstaged after the pushed checkpoint; no new files. Next inspect reviewer exact
admission through its original parent/root/completed-evidence/policy owners.
Summary/ContextFlow needs exact target/custody and activation-blocker work;
side/title needs an owned Hook admission seam. Overlapping older closures,
continuation/state retirement, broader ContextProgram/Strategy and the full
HP-1–3/V1–V7 exit remain open. Do not infer these gates from retained test R1.

### Signed planner and exact reviewer Hook admission checkpoint — 2026-11-29

User authorized commit and continuation. Signed local commit
`fa43de26c3f57bad5912e1d1059cd4555182ad02` (`feat(harness): capture exact planner hook admission`)
has exact parent `f33c8c29219836ad76092e8ccc7b71d10bfed8f7` and includes exactly
the 12 owned paths from the Planner checkpoint. A temporary index isolated those
paths, expected-parent publication preserved unrelated staging, and the scoped
worktree/index were clean afterward. Parent and successor signatures were verified
with the existing configured public signing key and temporary allowed-signers
file; persistent signing configuration was unchanged. **No push this turn**:
`origin/main` remains `f33c8c2`, with local `main` 1 ahead / 0 behind.

**The following Reviewer continuation remains uncommitted.** Five Rust files:
core Agent, harness and reviewer; Store reviews and harness binding. Seven owned
documentation files are updated. No new files, manifest/lockfile, dependency or
schema change. Product 0.15.0 and Store schema 66 remain unchanged. L5 only, same
worktree; reserved UX/staging, unrelated work and the physical Sandbox untouched.

**Delivered boundary:**

- Adopted `Agent::review_executor()` captures the original parent Agent's exact
  scope, fixed-host prefix plus selected Hooks and native custody using the
  existing private capture value. Explicit fixed constructors remain fixed.
  Unsupported scoped journals fail closed before evidence reaches selected Hooks.
- Scoped ReviewJournal authorization reaches all five original fences and paid
  begin. Store validates canonical parent Agent/session/branch and the exact
  original active run constraint. Existing guardian identity, root/deadline,
  policy/objective/input hashes, immutable joined team/planner evidence and
  strategy checks remain intact. Neither a child Agent nor latest desired
  selection substitutes for this execution source.
- The original immediate paid transaction still owns model budget reservation
  and the single review operation's start. It adds a private local
  `review.started` fact with original parent run, model ordinal and explicit
  fixed/native selection. Original policy/evidence snapshots are not copied.
- `ReviewHarnessAdmission { parent_run_id, ordinal, harness }` is read through
  `review_harness_admission` under original operation ownership, current Session
  and private-candidate authority. Local Store, operation/root/run/Turn/ordinal
  identities are checked against retained original rows, even after parent
  completion. Missing, explicit fixed and exact native execution remain distinct.
  Generic event pages and semantic export omit the local fact.
- A concrete lifetime gap was found: a paid review can remain `started` after
  the parent Turn finishes and clears `active_run`. Both original harness
  adoption/activation queries now include review operations in `admitted`,
  `started` or `unknown`. Settled verdict/human states do not alone hold native
  custody; all other original workflow/root/parent blockers remain in force.
  This reuses existing rows/indexes without a migration or lifetime manager.
- Tool-free guardian messages, provider, bounds, cancellation/Defer rules,
  factual paid settlement, human decisions and immutable release receipts keep
  their original owners. This is native SDK/Store review; it does not change
  the separate PolicyGuardianJournal path or add CLI/Control/MCP review methods.

The real Store scenario uses four distinct two-member Team sources and eight
genuinely completed child allocations. Wrong Agent uses the **same** exact
candidate/digest/generation pin. Wrong Agent/R2 and substituted policy/evidence
all stop before Hooks, provider, paid starts or admission facts; the original R1
then succeeds through the same operation. Awaited Before revocation prevents
spend; awaited After revocation withholds the verdict while settling known
7-input/5-output usage. A second call cannot replay that review.

Explicit fixed admission preserves owner-only human approval and idempotent
release, including altered-parent refusal. Native/fixed/uncaptured reads,
Session-reader and current-revocation refusals, generic-page exclusion and exact
history after activation/reopen are covered. In the lifetime scenario all eight
children are settled, a third provider call is gated after paid begin, and the
parent Turn finishes. Activation still refuses with only the review unsettled.
Releasing the provider settles known 7/5 without releasing a verdict; activation
then succeeds while the separate fixed review remains `waiting_human`.
Final totals are three paid calls, three settlements, **21 input / 15 output**
tokens, with no replay on inspection/reopen.

**Validation — installed Rust/Cargo 1.95.0, locked/offline:**

| Scope | Command / selection | Result |
|---|---|---|
| Core reviewer | `cargo test -p aw-agent-core --no-default-features --features reviewer --lib reviewer::tests::` | 2 passed |
| Real native Store reviewer | `cargo test -p aw-store --features routing,pipelines --lib reviews::tests::reviewer_retains_native_source_and_paid_custody_after_parent_finishes -- --exact --test-threads=1 --nocapture` | 1 passed; 1.14s |
| Existing review recovery | Same package/features, `reviews::tests::restart_recovery_marks_only_unsettled_guardian_effects_without_replay -- --exact --test-threads=1` | 1 passed; 0.87s |
| Existing team review | Same package/features, `--test store team_all_required_join_uses_durable_child_sessions_and_digest_only_receipts -- --exact --test-threads=1` | 1 passed |
| Existing planner review | Same package/features, `--test store planner_attempt_uses_root_budget_and_joins_authoritative_child_sessions -- --exact --test-threads=1` | 1 passed |
| Native admission/recovery | `cargo test -p aw-host --no-default-features --features harness,service --test harness_admission -- --test-threads=1` | 1 passed |

All commands included `--locked --offline`. **Seven distinct tests**; fixture
reruns count once. Initial fixture-only argument arity and one-member Team
construction failures were corrected using the existing two-member minimum,
without weakening production rules. No failing assertion remains. Owned outputs
were read and acknowledged. Strict/check commands passed:

```sh
cargo clippy -p aw-agent-core --no-default-features --lib --locked --offline --no-deps -- -D warnings
cargo clippy -p aw-agent-core --no-default-features --features reviewer --lib --locked --offline --no-deps -- -D warnings
cargo clippy -p aw-agent-core --no-default-features --features routing,planner,reviewer --lib --locked --offline --no-deps -- -D warnings
cargo clippy -p aw-cli -p aw-agent-core -p aw-store -p aw-host --features aw-host/harness,aw-store/routing,aw-store/pipelines --lib --locked --offline --no-deps -- -D warnings
cargo check -p aw-cli --locked --offline
cargo check -p aw-cli --no-default-features --features minimal --locked --offline
```

Strict libraries are warning-free. Minimal CLI retains the pre-existing
`configured_agent_options` / `local_provider_account` dead-code warnings.
Edition-2021 formatting with `skip_children=true` passes for the five owned Rust
roots; scoped `git diff --check` passes. Independent production and final scenario
review found no concrete blocker in original-parent selection, source authority,
private inspection, paid settlement or isolated ended-parent review custody.
Pinned 1.98.1, whole-workspace/platform checks and performance remain unqualified.

**Checkpoint/next:** 12 owned tracked files are modified and unstaged on signed
local `fa43de2`; scoped index empty. No second commit, push, tag, release,
publication, deployment, history rewrite or new worktree. Next define
Summary/ContextFlow's exact target, durable custody and activation blocker through
its original owner before enabling selected Hooks. Side/title still needs an
owned Hook admission seam. General older-closure overlap, continuation/state
retirement, broader ContextProgram/Strategy, remaining typed/public component
contracts and the full HP-1–3/V1–V7 foundation exit remain open.

### Exact Summary target admission and original ContextFlow custody — 2026-11-29

No Git mutation this turn. Signed local `main` remains
`fa43de26c3f57bad5912e1d1059cd4555182ad02`, exact parent and `origin/main`
`f33c8c29219836ad76092e8ccc7b71d10bfed8f7` (1 ahead / 0 behind).
The validated Reviewer slice is preserved. Reviewer and Summary remain uncommitted.

**Delivered boundary:**

- Adopted `Agent::summary_executor()` captures the effective fixed-host prefix,
  selected Hooks, exact target scope and native custody through the existing
  shared capture value. Unsupported journals reject native scope; explicit fixed
  executors and unbound factories preserve their original behavior.
- Scope belongs to immutable `ContextPlan.target` canonical Agent/Session/branch.
  Evidence-source Agents and a parent Turn do not substitute. Live fences compare
  current target selection and retain exact evidence, account, source-release,
  disclosure and provider checks. Generation still allows target head movement;
  application retains its separate original head/revision CAS.
- Summary had no original custody while a Before Hook awaited. Managed execution
  now awaits original durable begin before its first Hook, outside the cancellation
  race. Bounded preflight/Before phases remain cancellable; post-intent error,
  timeout or cancellation settles empty output through original finish. Fixed
  execution retains late begin. No writer/admission lock spans inference.
- Original ContextFlow invocation allocation records one local
  `context.generation_started` fact. `summary_harness_admission` distinguishes
  missing historical/manual, fixed and exact native admission. Current original
  ownership, plan/source/release/candidate authority and exact retained coordinates
  protect inspection. Generic events and semantic export omit the fact.
- Completed artifact publication now requires original admission and rechecks
  current plan/candidate authority inside the original transaction. Denied output
  still settles factual returned metadata. No new artifact, attempt, registry,
  ledger, source grant or application owner is introduced.
- Both original harness quiescence predicates include exact-target `started`
  ContextFlow operations. **Schema 67** adds only
  `context_plans_by_target(target_session,json_extract(body,'$.target.branch_id'))`
  and `context_operations_by_plan_state(plan_id,state)`. The normal atomic
  migration/epoch owner is reused; no table or historical pin backfill.
- Existing process recovery changes abandoned/fenced work to `interrupted`.
  This releases its admission hold while retaining possible unknown usage and
  forbidding replay. It does not establish physical callback cleanup, general
  older-closure coexistence or continuation/state retirement.

**Accounting and runtime evidence:** original usage counts admitted model intent,
not proof a provider returned. The managed early-begin boundary can retain an
unknown-usage attempt with zero provider calls; no zero-token metadata is invented.
The real native scenario distinguishes six original intents, four provider
entries and three intents without complete usage. Paid After revocation retains
the provider's 7-input/5-output metadata while suppressing derived output.
Source release renewal requires a fresh plan; it cannot revive old provenance.

The scenario isolates same-pin wrong target, premature R2 and substituted evidence
before Hooks/intent/provider; paused Before and provider custody without an active
parent Turn; cancellation and actual source revocation; target history advancing
during inference; immutable snapshot/stale-apply retention; successful R2 activation;
private retained R1 and fixed/manual distinctions; and original owner recovery.
An abandoned R2 operation remains started until original owners are dropped and
Store reopens. Recovery retains interrupted/metaNone/private R2 evidence, permits
rollback preparation and still refuses same-request execution without replay.

**Validation — installed Rust/Cargo 1.95.0, locked/offline:**

| Scope | Command / selection | Result |
|---|---|---|
| Core ContextFlow | `cargo test -p aw-agent-core --no-default-features --test context_flow` | 21 passed |
| Core summary hardening | Same package/cut, `--test hardening summary` | 3 passed |
| Existing Store ContextFlow | `cargo test -p aw-store --features routing,pipelines --test context_flow -- --test-threads=1` | 29 passed; 20.81s |
| Native Summary | Same package/features, `--lib context::operations::tests::native_summary_retains_target_custody_and_original_source_authority -- --exact --test-threads=1 --nocapture` | 1 passed; final recovery tail 1.04s |
| v66→v67 and indexed lookup | Same package/features, `--lib session_view_regressions::context_quiescence_upgrade_preserves_original_work_and_uses_target_indexes -- --exact --test-threads=1` | 1 passed; original rows/intent preserved, both indexes used |
| Preserved native Reviewer | Same package/features, `--lib reviews::tests::reviewer_retains_native_source_and_paid_custody_after_parent_finishes -- --exact --test-threads=1` | 1 passed |
| JSONL compaction | `cargo test -p aw-store-jsonl --test compaction -- --test-threads=1` | 5 passed |
| Native admission/recovery | `cargo test -p aw-host --no-default-features --features harness,service --test harness_admission -- --test-threads=1` | 1 passed |

Every Cargo command included `--locked --offline`. **62 distinct tests**;
native Summary reruns count once. An initial test-only compile typo called
`migrate` instead of the existing `initialize`; corrected before runtime checks.
No failing assertion remains. All owned job output was inspected and acknowledged.

Strict/check commands passed:

```sh
cargo clippy -p aw-agent-core --no-default-features --lib --locked --offline --no-deps -- -D warnings
cargo clippy -p aw-agent-core --no-default-features --features routing,planner,reviewer --lib --locked --offline --no-deps -- -D warnings
cargo clippy -p aw-store --features routing,pipelines --lib --locked --offline --no-deps -- -D warnings
cargo clippy -p aw-cli -p aw-agent-core -p aw-store -p aw-host --features aw-host/harness,aw-store/routing,aw-store/pipelines --lib --locked --offline --no-deps -- -D warnings
cargo check -p aw-cli --locked --offline
cargo check -p aw-cli --no-default-features --features minimal --locked --offline
```

Strict libraries are warning-free. Minimal CLI retains the existing
`configured_agent_options` / `local_provider_account` warnings. Edition-2021
formatting with `skip_children=true` covers all 11 pending Rust roots; scoped
whitespace checks include the two new files. Independent production/scenario
review found no remaining concrete blocker. Pinned 1.98.1, whole-workspace/platform
qualification and performance remain open; index-use checks are not a benchmark.

**Checkpoint/next:** 19 owned paths (11 Rust, one SQL migration, seven docs):
17 tracked modifications and two new files, all unstaged; scoped index empty.
No manifest/lockfile or normal dependency expansion. Product 0.15.0; Store v67.
No commit, push, tag, release, publication, deployment, history rewrite or new
worktree. Reserved UX/staging, unrelated work and the physical Sandbox untouched.
Next inspect side/title exact admission through original auxiliary and target
owners; separate policy-guardian/delegated paths retain their own contracts.
General older-closure overlap, continuation/state retirement, broader
ContextProgram/Strategy, remaining typed/public component contracts and the full
HP-1–3/V1–V7 foundation exit remain open.


### Exact side/title Step admission and original auxiliary custody — 2026-11-29

**Entry and Git:** L5 only, existing `main`; signed local HEAD
`fa43de26c3f57bad5912e1d1059cd4555182ad02` and locally recorded `origin/main`
`f33c8c29219836ad76092e8ccc7b71d10bfed8f7` remain unchanged (1 ahead / 0 behind).
This “next” turn requested no new commit or push. The validated uncommitted
Reviewer/Summary work was preserved. No remote freshness claim was added.

**Delivered:** `Agent::auxiliary_executor()` captures the original native scope,
fixed-prefix plus selected chain, custody and original TurnJournal as a read-only
context validator. Native factory construction requires its original journal and
binding; existing persistence/reconciliation refusals remain. New Side/Title
Before/After Steps use immutable input-digest/candidate evidence after original
uncancellable begin. Original source/head/revision, Sandbox, account and provider
checks surround the awaited gates. Refusal/cancellation after intent settles in
the existing loop; known paid metadata survives withheld output. Auxiliary Defer
remains refused. There is no added provider loop, Turn or conversation append.

The CLI side/title path now uses this factory. Fixed auxiliary Prompt preparation
is unchanged. `AuxiliaryExecutor` is configured/Clone, and old empty callers use
`::default()`; separate PolicyGuardianJournal/delegated behavior remains independent.
Title inference does not publish a title; caller-owned normalization/publication
is unchanged. Existing ABI-2 process extensions still ignore Step events.

The original AuxiliaryJournalHandle implementation moved from Store lib.rs into
`auxiliary.rs`. Its immutable start/terminal facts remain the sole operation owner.
Versioned starts retain exact canonical target, stable actor, input/provider
identity, native pin and original Process incarnation/generation. Native starts
and finishes are private local facts; fixed receipts retain prior visibility.
The private `auxiliary_harness_admission` read returns original kind/selection and
settlement outcome/metadata/error under current original-owner/Session/candidate
authority. Historical uncaptured absence and explicit fixed selection differ.
Session `usage()` aggregates were not expanded to auxiliary attempts.

One handle admits exactly one operation. Changed input/identity/selection,
wrong-kind finish, repeated begin and repeated terminal settlement fail closed.
Final output authorization rechecks stable ownership, current Session and retained
candidate inside the original settlement transaction; factual paid metadata
still records when output authority is lost. A fresh journal is an explicit new
attempt: this owner has no durable client request replay key.

Both original harness adoption/activation predicates now retain unmatched target
auxiliary starts, even with no active parent Turn. Terminal facts must match
original operation, Session, Store and actor. **Store schema 68** adds only two
partial expression indexes over the original commit log. Product stays 0.15.0.
Original Process recovery appends a failed/interrupted terminal for dead/fenced
incarnations, retaining unknown metadata and no replay. Direct mode refuses legacy
unowned unfinished intent; authoritative owner recovery interrupts it exactly
once. Recovery releases admission, not a proven physical callback lifetime.

**Validation — installed Rust/Cargo 1.95.0, locked/offline:**

| Boundary | Command/filter | Result |
|---|---|---|
| Core auxiliary | `cargo test -p aw-agent-core --no-default-features --test auxiliary` | 6 passed |
| Native side/title | `cargo test -p aw-store --features routing,pipelines --lib auxiliary::tests::native_auxiliary_retains_original_target_source_and_factual_settlement -- --exact --test-threads=1 --nocapture` | 1 passed; 1.02s |
| Fixed Store compatibility | Same package/features, `--test store auxiliary_journal_commits_start_before_settlement_without_history_mutation -- --exact --test-threads=1` | 1 passed |
| Original/index-only upgrades | Same package/features, `--lib quiescence_upgrade -- --test-threads=1` | 2 passed; original facts/rows preserved and required indexes used |
| Legacy unowned recovery | Same package/features, `--lib session_view_regressions::legacy_auxiliary_intent_requires_authoritative_recovery_without_replay -- --exact --test-threads=1` | 1 passed |
| Preserved native Summary | Same package/features, `--lib context::operations::tests::native_summary_retains_target_custody_and_original_source_authority -- --exact --test-threads=1` | 1 passed |
| Preserved native Reviewer | Same package/features, `--lib reviews::tests::reviewer_retains_native_source_and_paid_custody_after_parent_finishes -- --exact --test-threads=1` | 1 passed |
| Original native activation/recovery | `cargo test -p aw-host --no-default-features --features harness,service --test harness_admission -- --test-threads=1` | 1 passed |

Every Cargo command included `--locked --offline`. **14 distinct tests** pass;
reruns count once. The native scenario observes five provider invocations: a
cancelled Before invokes none, known paid attempts preserve 7 input / 5 output,
and the final abandoned invocation retains unknown metadata. It covers exact
same-pin wrong-target/R2 refusal, ordering, paused Before/provider custody,
changed source history via a separate handle, paid After revocation, fixed/native
privacy, retained R1 after R2 and authoritative reopen without replay.

The first native test run correctly rejected the fixture's seed-before-adoption
ordering. The fixture now adopts R1 before its real exact-pin seeded Turn; no
production gate was weakened. Initial strict checking reported two redundant
Outcome clones; they were removed. No failing assertion or strict diagnostic
remains. All owned job outputs were inspected and acknowledged.

Strict/check commands passed:

```sh
cargo clippy -p aw-agent-core --no-default-features --lib --locked --offline --no-deps -- -D warnings
cargo clippy -p aw-agent-core --no-default-features --features routing,planner,reviewer --lib --locked --offline --no-deps -- -D warnings
cargo clippy -p aw-store --features routing,pipelines --lib --locked --offline --no-deps -- -D warnings
cargo clippy -p aw-cli -p aw-agent-core -p aw-store -p aw-host --features aw-host/harness,aw-store/routing,aw-store/pipelines --lib --locked --offline --no-deps -- -D warnings
cargo check -p aw-cli --locked --offline
cargo check -p aw-cli --no-default-features --features minimal --locked --offline
```

Strict libraries are warning-free. Minimal CLI retains its existing unused
`configured_agent_options` / `local_provider_account` warnings. Edition-2021
formatting with `skip_children=true` covers all **20** pending Rust roots; scoped
whitespace checks also cover all five new files. No manifests, lockfile or normal
dependencies changed. Independent core/Store/scenario review found no remaining
concrete blocker. No new per-token Store query was added. Pinned 1.98.1,
whole-workspace/platform qualification and performance remain unqualified;
index-use checks are not benchmarks.

**Checkpoint/next:** combined pending scope is **29 owned paths**: 20 Rust, two
SQL migrations and seven docs; 24 tracked modifications and five new files,
all unstaged with the scoped index empty. No commit/push/tag/release/publication,
deployment, history rewrite or new worktree. Reserved UX/staging, unrelated work
and the frozen physical Sandbox remain untouched.

The next focused boundary is overlapping old/new native closures through the
original admission/continuation/state owners: distinguish captured idle executors,
admitted work, parked Defer and writers whose original work outlives activation.
Retained Arc or interrupted admission alone is not proof of retirement. Separate
policy-guardian/delegated selection and selected auxiliary Prompt inheritance
remain independent work. Broader ContextProgram/Strategy, remaining typed/public
contracts and the full HP-1–3/V1–V7 exit remain open. Do not repeat completed
ordered-Hook/resolver/routing/planner/reviewer/Summary/side-title slices or weaken
their existing admission and quiescence checks.

### Original Hook continuation consumption and retained native captures — 2026-11-29

**Entry and Git:** L5 only, existing `main`; signed local HEAD remains
`fa43de26c3f57bad5912e1d1059cd4555182ad02`, locally recorded `origin/main` remains
`f33c8c29219836ad76092e8ccc7b71d10bfed8f7` (1 ahead / 0 behind). No fetch or new
commit/push authorization in this continuation. Preserved Reviewer, Summary and
side/title work remains intact and uncommitted; no remote freshness claim.

**Delivered:** original `PendingAgentHook` retains its exact reservation after
resolution. Taking the optional one-shot sender makes resolution single-use;
the original record remains until the existing dispatcher reservation guard
abandons it. Final verification requires matching token, writer epoch, original
active Turn, deadline and current Envelope/cancellation. A later active Turn or
expired ready response cannot substitute. Forged abandonment cannot remove a
reservation. Actor release also refuses any owned pending or resolved-but-unabandoned
Hook record; expiry and terminal state do not prove receiver custody ended.

This reuses original Runtime maps and receiver guard cleanup, with no competing
ledger, timer sweeper, dispatcher or callback owner. Existing error/cancellation/
timeout paths still abandon through that guard. Shared Actor-message HookPipeline
version invalidation is unchanged. The supported driver already holds the mutable
original Agent throughout dispatch; this is final-verification contract hardening,
not evidence of a demonstrated driver Turn-substitution exploit.

The same original owner now exposes read-only `runtime::HookCustody` through
`HostRuntime::hook_custody(principal, actor, epoch)` and
`AgentSessionController::hook_custody()`. The controller checks its current writer
fence; Runtime uses original `bound` validation for owner, full Actor generation,
Session and epoch. Existing maps produce three counts: deferred Actor Messages,
unresolved Agent Hook reservations, and resolved-but-unabandoned reservations.
Unresolved includes running callbacks; sender consumption, including failed send,
does not prove receiver acceptance or completion. Terminal/expired retained records
remain inspectable. No serialization, wire method, token disclosure or cleanup is
introduced; zero counts are no retirement grant. Existing release rechecks remain.

Trusted `actor_owner::Service::resolve_hook(token, flow)` checks the current
original SQLite writer and Runtime binding before forwarding to its existing
AgentSessionController. No raw controller/Runtime or new wire method is exposed.
The consumer's independent current-writer check remains authoritative after any
writer change between forwarding and consumption.

The existing native original-driver scenario now parks its selected R1 Prompt
using the authentic HookContext token, after the fixed host Hook. No provider call,
model usage or durable Run exists yet; the original Queue entry is Accepted and
claimed for Turn 1. R2 is registered on the same ExtensionRegistry and prepared
while R1 waits. Original Store activation refuses without an operation receipt;
self-MCP refuses within its bound, never entering the native resolver. Forged,
duplicate and settled-old completion fail. Genuine one-shot completion retains
R1's exact first-Turn binding; the later original Turn records R2 generation 5.
Existing shared/attached/MCP CAS competition, replay, rollback, cancellation,
transport detachment, joined shutdown and explicit close assertions remain.

The existing native activation/recovery scenario retains idle R1 and R2 auxiliary
captures. After empty selection and rollback, R1's obsolete binding generation
cannot execute, even though its candidate matches the current rollback. No provider
is called. Native R2 allocation survives while its idle capture exists and becomes
collectible after that final capture drops. Original R1 components and View survive
Agent drop while the idle R1 capture remains, then retire on its release. These
are real native in-process lifetime assertions, not a generalized state/checkpoint
retirement proof. The conservative original base/snapshot custody, registry
root/snapshot/Arc/Weak withdrawal and all activation quiescence remain unchanged.

**Validation — installed Rust/Cargo 1.95.0, locked/offline:**

| Boundary | Command/filter | Result |
|---|---|---|
| Original Runtime | `cargo test -p aw-agent-core --no-default-features --lib runtime::tests:: --locked --offline` | 18 passed, including original-Turn/deadline/release, two-Actor custody isolation/authority and shared-pipeline invalidation |
| Original controller | Same package/cut, `--lib control::tests::` | 24 passed, including authentic Defer, writer-fenced custody inspection and cancellation cleanup |
| Native retained capture/activation/recovery | `cargo test -p aw-host --no-default-features --features harness,service --test harness_admission --locked --offline -- --test-threads=1 --nocapture` | 1 passed; 0.95s |
| Original driver and adapters | `cargo test -p aw-cli --lib --locked --offline agent_lifecycle::driver_tests::original_root_driver_coalesces_wakes_and_detaches_without_cancelling_work -- --exact --test-threads=1 --nocapture` | 1 passed; 4.44s |

**44 distinct tests pass**; earlier owner-suite/exact controller reruns count once. All owned
job outputs were inspected in full and ACKed. Independent review of Runtime,
forwarding and both integration diffs found no remaining actionable blocker.

Strict/check commands passed:

```sh
cargo clippy -p aw-agent-core --no-default-features --lib --locked --offline --no-deps -- -D warnings
cargo clippy -p aw-agent-core --no-default-features --features routing,planner,reviewer --lib --locked --offline --no-deps -- -D warnings
cargo clippy -p aw-cli -p aw-agent-core -p aw-store -p aw-host --features aw-host/harness,aw-store/routing,aw-store/pipelines --lib --locked --offline --no-deps -- -D warnings
cargo check -p aw-cli --locked --offline
cargo check -p aw-cli --no-default-features --features minimal --locked --offline
```

The affected-library/default/minimal gates were rerun after trusted owner
forwarding and the final custody projection. Strict libraries are warning-free; minimal retains the existing unused
`configured_agent_options` / `local_provider_account` warnings. Formatting with
edition 2021 and `skip_children=true` covers all **25** pending Rust roots, including
all three new Rust files. Tracked diff and all five new files pass whitespace checks.
No new manifest, lockfile or normal dependency change. This slice adds no migration;
product 0.15.0 and Store schema 68 remain. Pinned Rust 1.98.1 and broad workspace,
platform and performance qualification remain open.

**Checkpoint:** five additional tracked Rust paths join the preserved scope:
`crates/aw-agent-core/src/runtime.rs`, `crates/aw-agent-core/src/control.rs`, `src/actor_owner.rs`,
`src/agent_lifecycle/driver_tests.rs` and `crates/aw-host/tests/harness_admission.rs`.
The same seven original plan/handoff documents were reconciled. Combined pending
scope is **34 owned paths**: 25 Rust, two SQL migrations, seven docs; 29 tracked
modifications and five new files, all unstaged with scoped index empty. No commit,
push, tag, release, publication, deployment, history rewrite or new worktree.
Reserved UX/staging, unrelated work and frozen physical Sandbox remain untouched.

**Next focused boundary:** connect the qualified owner-derived Hook custody view
to the original lifecycle/close diagnostics where appropriate, without inventing
a broader retirement owner or treating zero counts as permission to unload code.
HP-3D's other blockers still belong to original Turn/Jobs, state/checkpoint and
implementation owners. Preserve snapshot/Arc/Weak withdrawal and exclusive physical
source/Vault maintenance. Before enabling admitted old/new writer overlap, define
and qualify component state identity and semantic sharing/isolation against the
existing typed composition contract.

Typed StateKey/StateSnapshot, semantic state-sharing and migration contracts are
still targets; current presentation settings/config CAS is not a generic component
state owner. Overlapping admitted old/new execution, generalized state/checkpoint
retirement, independent policy-guardian/delegated selection, selected auxiliary
Prompt inheritance, broader ContextProgram/Strategy and full HP-1–3/V1–V7 remain
open. Do not repeat completed auxiliary or reservation slices or weaken their
original admission, current authority and recovery rules.

### Signed auxiliary baseline and original close custody — 2026-11-29

**Commit:** user authorized commit, then continuation. Signed
`dfa016aa9a70d592124dba0f7eb4c30a5e4a9cb9`
(`feat(harness): retain auxiliary admission and hook custody`) on exact parent
`fa43de26c3f57bad5912e1d1059cd4555182ad02`. Exactly 34 owned paths, including the
preserved Reviewer/Summary/side-title/continuation source and their docs. Staging
and tree construction used one temporary index transaction; signed object and
exact path/parent checks preceded expected-parent ref publication. The SSH signature
verified against the configured public key. Only owned real-index entries were
updated; unrelated staging remained opaque. Owned worktree was clean at that point.
No fetch/push. `main` is now 2 ahead / 0 behind locally recorded `origin/main`
`f33c8c29219836ad76092e8ccc7b71d10bfed8f7`; no remote freshness claim.

**Delivered after commit, uncommitted:**

- Trusted `actor_owner::Service::hook_custody()` forwards to the original controller.
  Its configured durable fence validates the current Session owner/writer epoch;
  Runtime validates the exact Actor binding. Terminal retained custody remains
  inspectable independently of the Running/Waiting-only RPC gate.
- Final idle `wait_turn_quiescent` retains original poisoned/claiming/busy Input
  and active Store Run checks, then refuses any deferred-message or unresolved/
  resolved native Hook custody. It returns Conflict without consuming/expiring
  records or waiting on the Service Turn notifier, which original Runtime cleanup
  does not signal.
- Root close keeps original Turn and finite Job cancellation ordering. Refusal
  preserves durable Closing/Held and the same live route. Original authenticated
  cleanup and explicit current-revision retry reach Closed. Stale CAS, uncertain
  Input, Runtime release and native physical retirement remain independent gates.
- The private Session binding helper now uses `#[cfg(feature = "jsonl")]`, matching
  its sole caller in `JsonlPersistentSession::apply`. Durable binding is unchanged;
  this resolves the concrete strict durable-only warning without suppression.

**Focused validation — Rust/Cargo 1.95.0, locked/offline:**

| Boundary | Command/filter | Result |
|---|---|---|
| Original owner close | `cargo test -p aw-cli --lib --no-default-features --features durable --locked --offline actor_owner::tests::host_agent_close_ -- --test-threads=1` | 2 passed; ordinary cancellation and native unresolved/resolved custody |
| Independent uncertainty | Same package/cut, `actor_owner::tests::pending_actor_payload_tampering_is_caught_before_model_and_poisoned -- --exact --test-threads=1` | 1 passed; zero Hook counts do not bypass poisoned original Input |
| Full root close composition | `cargo test -p aw-cli --lib --locked --offline agent_lifecycle::tests::root_close_composes_turn_finite_work_and_terminal_store_once -- --exact --test-threads=1 --nocapture` | 1 passed; 0.77s |
| Preserved original driver/adapters | Same default package/cut, `agent_lifecycle::driver_tests::original_root_driver_coalesces_wakes_and_detaches_without_cancelling_work -- --exact --test-threads=1` | 1 passed; 4.41s |

**Five distinct tests pass.** The native test uses public original submission,
`run_once`, a real blocked mock provider, original close cancellation and the
original continuation port. Both unresolved/resolved reservations survive terminal
Actor transition until exact abandonment; the actual provider count is one. The
root lifecycle test retains a genuine shared-message Defer after the original Turn
settles, proves repeated bounded refusal and retained routing, then original
one-shot rejection, stale-CAS refusal and current-CAS success with terminal replay.
No fixture widens core visibility or adds a competing owner.

```sh
cargo clippy -p aw-cli --no-default-features --features durable --lib --locked --offline --no-deps -- -D warnings
cargo clippy -p aw-cli --lib --locked --offline --no-deps -- -D warnings
cargo check -p aw-cli --locked --offline
cargo check -p aw-cli --no-default-features --features minimal --locked --offline
```

All final commands pass after the helper feature gate. Minimal retains its existing
unused `configured_agent_options` / `local_provider_account` warnings. Initial
fixture compilation caught private core claim/finish calls; the final fixture uses
public original-owner operations. Initial durable-only Clippy caught the now-fixed
JSONL-only helper. No failure or strict diagnostic remains on the affected cuts.
Independent source review found no actionable blocker. All owned jobs completed,
outputs were inspected and ACKed. Formatting covers all three changed Rust roots;
scoped whitespace checks pass. Pinned 1.98.1 and broad workspace/platform/performance
qualification remain open.

**Checkpoint:** ten tracked paths are modified and unstaged: `src/actor_owner.rs`,
`src/agent_lifecycle.rs` (tests only), `src/sessions.rs` (one feature attribute), and
seven existing plan/handoff docs. Scoped index empty; no new files, schema, manifest,
lockfile or dependency changes. Product 0.15.0 / Store schema 68. No additional
commit/push/tag/release/publication/deployment/history rewrite or new worktree.
Reserved UX/staging, unrelated work and frozen physical Sandbox remain untouched.

**Next executable boundary — native State contracts:**

- `crates/aw-control/src/wire/harness.rs` has State role and exact component references/
  dependencies, without standard logical state scope or semantic sharing metadata.
- `crates/aw-agent-core/src/extension_registry.rs` publishes Event, EventHandler, View and
  Hook definitions; `registry.rs::NativeDefinition` already owns typed native custody.
- `crates/aw-host/src/harness.rs` checks those four roles through coherent snapshots. State
  remains trusted metadata in arbitrary native `T`; there is no standard State leaf
  or `StateKey<T>` / `StateSnapshot<T>` implementation.
- Add checked native State declaration/handle resolution through that existing root
  and SnapshotResolver. Identify original logical owner/namespace/key, scope and
  schema/semantic contract separately from implementation revision/registration.
  Retain the actual application's state-owner handle in FrozenComponents; registration
  and preparation remain effect-free and grant no read/write/migration authority.
- Qualify exact/foreign/stale/type-mismatched resolution, semantic incompatibility
  despite equal schema shape, and conservative retained-handle withdrawal in an
  existing native composition scenario. Keep schema-1/2 canonical compatibility and
  exact unchanged dependencies explicit. If no concrete mutable owner is selected,
  leave snapshots, expected-sequence CAS and migration open; do not invent a generic
  state store or repurpose settings, transcript history or Runtime custody.

Overlapping admitted old/new execution, generalized state/checkpoint/implementation
retirement, independent auxiliary selection, selected auxiliary Prompt inheritance,
broader ContextProgram/Strategy and full HP-1–3/V1–V7 remain open.

### Signed close and checked native State declarations — 2026-11-29

**Commit:** user authorized commit, then continuation. Signed
`044d82d575064e0e5b6a45b24578a2cf0a6a69f7`
(`fix(lifecycle): refuse close with retained hook custody`) on exact parent
`dfa016aa9a70d592124dba0f7eb4c30a5e4a9cb9`. Exactly ten owned paths: the three
validated close-custody Rust paths and seven existing plan/handoff documents.
One temporary index transaction preserved exact path scope; the SSH signature
verified against the configured public key before expected-parent ref publication.
Only owned real-index entries were updated. Unrelated staging remained opaque and
the owned worktree was clean after commit. No fetch/push. Existing `main` is
3 ahead / 0 behind locally recorded `origin/main`
`f33c8c29219836ad76092e8ccc7b71d10bfed8f7`; no remote freshness claim.

**Delivered after commit, uncommitted:**

- New `StateContract` describes logical owner/namespace/key, intended Agent/Run/
  Revision/named SharedService scope, stored-value schema and semantic contract.
  `StateDescriptor::contract_version` independently describes the native binding
  interface. Neither scope nor exact declaration equality establishes allocation
  isolation, current authority or compatible concurrent mutable writers.
- `NativeStateKey<T>` types the original application's native owner/service handle.
  It deliberately preserves future DL-200 `StateKey<Value>` /
  `StateSnapshot<Value>` names and expected-sequence semantics.
- State contributions compose into the original atomic ExtensionRegistry root.
  Bounded immutable declarations, root CAS, caught-error transaction poisoning,
  exact private registration identity, concrete type and old-snapshot rules reuse
  the existing publication owner. Explicit expected-publication registration uses
  `root.register(... Some(expected_root), |entry| entry.state(...))`.
- `NativeDefinition::from_arc` preserves the caller's exact original allocation,
  including Weak handles created before registration; existing `new` delegates
  to the same custody primitive. No owner method, value read/write, serialization,
  provider or execution effect occurs during registration/lookup/preparation.
- `SnapshotResolver::state(reference, key, expected_contract)` requires the exact
  declared State reference, native registration/type/implementation and independent
  interface version, then exact expected logical/scope/schema/semantic contract.
  Every declared State must resolve; any caught rejected lookup still poisons the
  entire construction. FrozenComponents retains the actual original owner Arc.
- Existing trusted `FrozenComponents::new` attestation remains explicit. Native
  Hook replacement keeps every unchanged non-Hook reference and full dependency
  list exact. No wire/schema or live State replacement is added.
- The State facade reuses conservative original root/facade/reader/snapshot and
  actual owner Arc/Weak withdrawal. Nested application aliases, logical state users
  and checkpoints remain the original owner's responsibility; registered-handle
  withdrawal is not proof of physical state retirement.

**Focused validation — Rust/Cargo 1.95.0, locked/offline:**

| Boundary | Command/filter | Result |
|---|---|---|
| Native State/root/custody | `cargo test -p aw-agent-core --no-default-features --lib state_registry::tests:: --locked --offline` | 1 passed |
| Existing atomic root | Same package/cut, `extension_registry::tests::` | 1 passed |
| Existing native Hook custody | Same package/cut, `hook_registry::tests::` | 1 passed |
| Public checked frozen composition | `cargo test -p aw-host --no-default-features --features harness --test harness --locked --offline public_frozen_composition_preserves_exact_native_custody_without_execution -- --exact --test-threads=1 --nocapture` | 1 passed; 0.01s |
| Retained native admission/activation/recovery | `cargo test -p aw-host --no-default-features --features harness,service --test harness_admission --locked --offline frozen_native_activation_drives_original_turns_and_recovers_exact_provenance -- --exact --test-threads=1` | 1 passed; 0.98s |

**Five distinct scenarios pass.** The core fixture proves mixed atomic publication,
a caught rejected contribution aborting its stage, nonaliasing tentative/foreign
keys, concrete type refusal, immutable semantics, snapshot isolation and original
Arc/preexisting Weak withdrawal. The existing public host fixture uses a non-Clone,
non-serde owner with schema 7 and interface version 1. It checks unchanged value/
revision and zero owner reads during preparation; omitted State despite all other
roles resolving; caught semantic/scope/logical-owner/schema mismatch; wrong
interface/revision/role; same-Arc foreign registration; old-snapshot R2 refusal;
explicit current R2 owner; original R1 State retained across Hook R1/R2; and refusal
to drop an unchanged Context's State dependency. Existing schema-1 digest and
native ordered-Hook/replay/rollback/restart assertions remain passing.

Strict/check commands passed:

```sh
cargo clippy -p aw-agent-core --no-default-features --lib --locked --offline --no-deps -- -D warnings
cargo clippy -p aw-agent-core --no-default-features --features routing,planner,reviewer --lib --locked --offline --no-deps -- -D warnings
cargo clippy -p aw-host --no-default-features --features harness --lib --locked --offline -- -D warnings
cargo clippy -p aw-host --lib --no-default-features --features service --locked --offline -- -D warnings
cargo clippy -p aw-host --lib --no-default-features --features harness,service --locked --offline -- -D warnings
cargo clippy -p aw-cli --lib --locked --offline -- -D warnings
cargo check -p aw-cli --bin aw --locked --offline
cargo check -p aw-cli --bin aw --no-default-features --features minimal --locked --offline
```

Initial focused validation caught a fixture-only existing EventType method call
and an overlong optional State facade convenience signature. The call was corrected;
the redundant convenience was removed without a suppression or wrapper. Explicit
CAS remains on the original root. All final gates pass; strict cuts are warning-free.
Minimal CLI retains only the existing `configured_agent_options` /
`local_provider_account` unused-function warnings.

Normal dependency inspection with `cargo tree -e normal --prefix none --locked
--offline` confirms host `--no-default-features --features harness` has no
aw-store/aw-store-api/rusqlite/libsqlite3-sys dependency. Kernel
`--no-default-features --features alloc` remains dependency-free. All six Rust
roots pass edition-2021 `rustfmt --config skip_children=true --check`; tracked and
new-file whitespace checks pass. Independent source review found no actionable
blocker. All owned jobs completed, full outputs were inspected and ACKed.
Pinned Rust 1.98.1 and broad workspace/platform/performance qualification remain open.

**Checkpoint:** six Rust paths and seven existing docs, **13 owned paths** total:
twelve tracked modifications and one new file, all unstaged with scoped index empty.

- `crates/aw-agent-core/src/state_registry.rs` (new)
- `crates/aw-agent-core/src/extension_registry.rs`
- `crates/aw-agent-core/src/registry.rs`
- `crates/aw-agent-core/src/lib.rs`
- `crates/aw-host/src/harness.rs`
- `crates/aw-host/tests/harness.rs`

No wire/schema, manifest, lockfile or dependency change; product 0.15.0 and Store
schema 68 remain. No second commit, push, tag, release, publication, deployment,
history rewrite or new worktree. Reserved UX/staging, unrelated work and frozen
physical Sandbox remain untouched.

**Next boundary:** the DL-200 value contract still needs one concrete consumer and
its actual mutable owner. The source audit found no existing per-Agent extension
State value owner: Agent envelope/ACL/lifecycle revision, UI configuration layers,
SessionCursor history and handler ACK cursors all own different truths. Native
declarations do not implement value snapshots, expected-sequence CAS, current
authorized reads/writes, persistence, recovery or separately admitted migration.

For an existing embedding-product owner, adapt its typed bounded read/write and
current authority through the native handle; do not duplicate its storage. If the
first selected consumer needs AW Agent-local durability, add only its required
records inside the original SessionStore transaction/coordination boundary. There
is no existing per-key value owner to retrofit, and no new database/service or
Agent/history/settings revision domain is justified. Define that concrete value's
codec/bounds, absence/initialization and current read/write authority before code.
Agent ACL or native-key possession does not automatically grant extension-state
access.

| Original source anchor | Role in that future concrete owner |
|---|---|
| `crates/aw-store/src/lib.rs::SessionStore::connection` | Original process/ordinary-access fencing and connection custody |
| `crates/aw-store/src/agent_owner.rs::{AgentKey, authorize_permission}` | Exact Agent identity and current principal/security/ACL evidence; the component must specify its required permission |
| `crates/aw-store/src/workspace_writer.rs::verify_writer_epoch_for_session` | Original writer fence for a retained mutation handle |
| `crates/aw-store/src/harness_binding.rs::{constraint_from_run_in, authorize_constraint_in, validate_constraint_in}` | Original admitted selection and current candidate authority for managed native work |
| Original Store restore/coordination | Fence stale retained handles across restore; no separate recovery or lifetime manager |

DL-200 SPEC, “Typed StateRegistry, runtime ctx.state”, defines `seq` per
`(Agent, Extension, state key)`; schema version is not an extra sequence key.
Observed-value updates compare expected sequence and advance it once in the same
original transaction as current-authority/writer checks. Preserve factual lookup
or conflict after a lost reply, reopen durability, no implicit model projection,
no Vault/secret values, and no default Agent-create/checkpoint inheritance. State
stays outside HistoryBase and Agent rev; shared product/fork/merge state stays with
its embedding product. Keep native owner handles distinct from logical value keys.
Until one real consumer is selected, leave these value gates open and use another
executable foundation boundary instead of manufacturing a generic State store.
Preserve activation drain and exact unchanged dependencies until actual writer
sharing/isolation and recovery are qualified.

Admitted old/new overlap, generalized state/checkpoint/implementation retirement,
independent auxiliary selection, selected auxiliary Prompt inheritance, broader
ContextProgram/Strategy and full HP-1–3/V1–V7 remain open.

### Signed native State and selected auxiliary Prompt inheritance — 2026-11-29

**Commit:** user authorized commit, then continuation. Signed
`f1ad21c2a40a92c1592bc27ae939f2bc73eedb3c`
(`feat(harness): resolve checked native state owners`) on exact parent
`044d82d575064e0e5b6a45b24578a2cf0a6a69f7`. Exactly thirteen owned paths: the six
validated native State Rust paths and seven existing plan/handoff documents.
One temporary index transaction staged/wrote the exact tree; the SSH signature
verified against the configured public key before expected-parent ref publication.
Only owned real-index entries were updated; unrelated staging remained opaque.
Owned worktree was clean after commit. No fetch/push. Existing `main` is 4 ahead /
0 behind locally recorded `origin/main`
`f33c8c29219836ad76092e8ccc7b71d10bfed8f7`; no remote freshness claim.

**Delivered after commit, uncommitted:**

- Original Agent auxiliary capture records its fixed-prefix length in the existing
  Hook vector. This retains the same native scope/custody and original context
  validator without another Hook vector, registry or lifetime manager.
- Fixed `Agent::auxiliary_messages` Prompt preparation remains unchanged and runs
  once. Only the selected suffix dispatches Prompt after original durable
  `begin_with_harness` and invocation proof. Full-chain Side/Title Steps remain.
- Nonempty native selection requires entirely public context ending in the original
  User message; its content is used verbatim. Provider-private continuation is
  rejected before callbacks. The existing Prompt validator bounds system-prefix
  additions and preserves original input identity and all accepted messages.
- Provider selection, original context/source authority and exact native admission
  are rechecked after projection. Existing cancellation/timeout/refusal and factual
  settlement own the result. Empty suffixes and independent defaults skip the
  projection and message clone; no independent guardian/delegated selection changes.
- The original AuxiliaryInput is immutable. Its digest, invocation input_sha256,
  Store authorization and Step Before evidence remain the original request anchor.
  The provider receives a separate validated message projection. No new input field,
  executor API, wire/schema or auxiliary Store fact is introduced.
- Source audit confirms this digest includes kind, messages, output bound and
  timeout; it is not a provider-payload digest. Exact Summary message-consent checks
  do not apply to Auxiliary. Device inference already owns actual full-request
  digests/receipt comparison. Original input plus native pin does not archive
  callback output, and this slice makes no such claim.

**Focused validation — Rust/Cargo 1.95.0, locked/offline:**

| Boundary | Command/filter | Result |
|---|---|---|
| Core auxiliary | `cargo test -p aw-agent-core --no-default-features --test auxiliary --locked --offline` | 6 passed |
| Selected native Prompt, original Store custody/recovery | `cargo test -p aw-store --features routing,pipelines --lib --locked --offline auxiliary::tests::native_auxiliary_retains_original_target_source_and_factual_settlement -- --exact --test-threads=1 --nocapture` | 1 passed first run; 1.11s |
| Fixed auxiliary compatibility | `cargo test -p aw-store --features routing,pipelines --test store --locked --offline auxiliary_journal_commits_start_before_settlement_without_history_mutation -- --exact --test-threads=1 --nocapture` | 1 passed; 0.73s |
| Retained native activation/recovery | `cargo test -p aw-host --no-default-features --features harness,service --test harness_admission --locked --offline frozen_native_activation_drives_original_turns_and_recovers_exact_provenance -- --exact --test-threads=1` | 1 passed; 1.02s |

**Nine distinct tests pass.** The existing Store scenario now proves:

- Original fixed Prompt preparation runs once; selected R1/R2 prefixes reach the
  actual provider exactly once, followed by byte-equivalent admitted public messages.
- Selected Prompt sees exact final User content. Original input digests and full-chain
  Step Before evidence remain unchanged.
- A paused selected Prompt already has an original started fact with exact native
  pin/input digest, blocks activation without an active Turn and settles cancellation
  with no provider call or fabricated metadata.
- Non-User final context and private Assistant continuation fail before selected
  callbacks. An attempted original-message rewrite fails through existing Hook
  validation. These admitted attempts settle Failed with empty output/metaNone.
- Default remains Hook-free. Original Step cancellation, paid After revocation,
  stale source history, private native history, fixed compatibility and authoritative
  Process recovery/reopen remain passing. Actual provider counts remain four settled
  calls plus the existing interrupted recovery call.

The Store scenario does not add a separate empty-selected candidate; that branch
retains its path without an added projection/message clone and the existing native
empty-selection regression. Selected Prompt cancellation is directly exercised; no claim of a new
per-await-point timeout/revocation matrix is made.

Strict/check commands passed:

```sh
cargo clippy -p aw-agent-core --no-default-features --lib --locked --offline --no-deps -- -D warnings
cargo clippy -p aw-agent-core --no-default-features --features routing,planner,reviewer --lib --locked --offline --no-deps -- -D warnings
cargo clippy -p aw-cli -p aw-host -p aw-store --features aw-host/harness,aw-store/routing,aw-store/pipelines --lib --locked --offline --no-deps -- -D warnings
cargo check -p aw-cli --bin aw --locked --offline
cargo check -p aw-cli --bin aw --no-default-features --features minimal --locked --offline
```

Strict libraries are warning-free. Minimal retains only the existing
`configured_agent_options` / `local_provider_account` unused-function warnings.
All three Rust roots pass edition-2021 rustfmt with `skip_children=true`; scoped
whitespace checks pass. Production and expanded fixture received independent
review. All owned jobs completed; full outputs were inspected and ACKed. Pinned
Rust 1.98.1 and broad workspace/platform/performance qualification remain open.

**Checkpoint:** ten tracked paths, all unstaged: `crates/aw-agent-core/src/agent.rs`,
`crates/aw-agent-core/src/auxiliary.rs`, `crates/aw-store/src/auxiliary/tests.rs` and
seven existing plan/handoff docs. Scoped index empty. No new files, Store/wire schema,
manifest, lockfile or dependency changes. Product 0.15.0 / Store schema 68 remain.
No second commit, push, tag, release, publication, deployment, history rewrite or new
worktree. UX/staging, unrelated work and frozen physical Sandbox remain untouched.

**Next foundation boundaries:** State values still need a concrete real consumer/
mutable owner, with the original per-key sequence/current authority/recovery
contract recorded in the previous checkpoint. Do not build generic CRUD merely
to fill that gap. A native ContextProgram contract must use the original model
projection and originating disclosure/provenance owners: `view.rs` explicitly
defines View as host presentation, not model/durable admission. A View-to-Prompt
adapter alone is not that contract.

Original ToolRegistry captures specs/sources/registration identity and
ToolBindingAuthority owns live bindings/grants; it is not currently a staged
ExtensionRegistry leaf. Converge those owners rather than add a parallel Toolset
registry. Execution strategy belongs to original Agent/TurnMachine and pipeline/
controller owners, not the unrelated policy-combination `aw_policy::Strategy`.
Independent policy guardians/delegated composition require their own authority;
requesting-Agent selected Hooks must not implicitly enter that guardian.

General ContextProgram/Strategy/Toolset and remaining public component/facet
contracts, independent auxiliary selection, admitted old/new overlap, generalized
state/checkpoint/implementation retirement and full HP-1–3/V1–V7 remain open.

### Signed auxiliary Prompt and typed native instructions — 2026-11-29

**Commit:** user authorized commit, then continuation. Signed
`c36009d031015c3aa643f92ebe0982fe274a0149`
(`feat(harness): inherit selected auxiliary prompt hooks`) on exact parent
`f1ad21c2a40a92c1592bc27ae939f2bc73eedb3c`. Exactly ten owned paths: the three
validated auxiliary Prompt Rust paths and seven existing plan/handoff documents.
The temporary index staged/wrote only that tree; the SSH signature verified
against the configured public key before expected-parent ref publication. Only
owned real-index entries were updated. Owned paths were clean afterward and
unrelated staging stayed opaque. No fetch/push. Existing `main` is 5 ahead /
0 behind locally recorded `origin/main`
`f33c8c29219836ad76092e8ccc7b71d10bfed8f7`; no remote freshness claim.

**Delivered after commit, uncommitted:**

- Public `InstructionProgram` consumes `InstructionInput` with borrowed original
  prompt and existing immutable HookContext provenance, returning a typed
  asynchronous `InstructionProjection`. It receives no accepted-history, source,
  resource locator, View or disclosure handles and no new paid-work port.
- Private ordered prefix strings form the owner-authored instruction contract;
  the adapter constructs only System-prefix messages. These structural checks do
  not attest the origin of arbitrary native text. Constructor checks reuse existing
  count/per-prompt/total byte ceilings; the
  adapter separately checks combined original-plus-prefix context limits with
  checked arithmetic before allocating prefix messages. Oversize output fails
  without hidden truncation.
- `InstructionHook<P>` uses the original Extension/Prompt contract and exact
  HookKey, root registry and SnapshotResolver::hook. It moves the original prompt
  and accepted tail unchanged. Empty output retains the original message vector;
  other stages return unchanged without evaluating the program.
- Original dispatch owns deadline/cancellation/panic handling and validates the
  final event against its authoritative original. Existing Agent/journal source
  disclosure, current authority, admission and native custody remain unchanged.
  Native programs stay trusted code; typed output is not a proof of effect-freedom.
- The real native activation fixture independently implements R1/R2 programs
  through public types. Fixed host and audit Hooks keep their raw contracts.
  Explicit assertions prove publication/preparation/adoption are inert and
  accepted durable history contains no projected instruction prefixes.

**Focused validation — Rust/Cargo 1.95.0, locked/offline:**

| Boundary | Command/filter | Result |
|---|---|---|
| Typed program and original dispatcher | `cargo test -p aw-agent-core --no-default-features --lib --locked --offline instructions::tests:: -- --test-threads=1` | 5 passed; 0.01s |
| Native R1/R2 authoring, activation and recovery | `cargo test -p aw-host --no-default-features --features harness,service --test harness_admission --locked --offline frozen_native_activation_drives_original_turns_and_recovers_exact_provenance -- --exact --test-threads=1 --nocapture` | 1 passed first run; 0.99s |

**Six distinct tests pass.** Core checks cover contribution order, original
prompt/tail/provenance, empty and non-Prompt behavior, standalone bounds, residual
context budgets and the existing Hook deadline. Native integration retains fixed
host invocation order, exact unchanged dependencies, empty selection, rollback,
replay, exact restart, revocation and native allocation custody. The newly typed
program is exercised through the real Turn path; no new auxiliary-specific
timeout/revocation matrix or broader ContextProgram acceptance is claimed.

Strict/check commands passed:

```sh
cargo clippy -p aw-agent-core --no-default-features --lib --locked --offline --no-deps -- -D warnings
cargo clippy -p aw-agent-core --no-default-features --features routing,planner,reviewer --lib --locked --offline --no-deps -- -D warnings
cargo clippy -p aw-host --no-default-features --features harness --lib --locked --offline --no-deps -- -D warnings
cargo clippy -p aw-host --no-default-features --features service --lib --locked --offline --no-deps -- -D warnings
cargo clippy -p aw-host --no-default-features --features harness,service --lib --locked --offline --no-deps -- -D warnings
cargo clippy -p aw-cli -p aw-host -p aw-store --features aw-host/harness,aw-store/routing,aw-store/pipelines --lib --locked --offline --no-deps -- -D warnings
cargo check -p aw-cli --bin aw --locked --offline
cargo check -p aw-cli --bin aw --no-default-features --features minimal --locked --offline
```

Strict libraries are warning-free. Minimal retains only existing
`configured_agent_options` / `local_provider_account` unused-function warnings.
Normal dependency trees were checked with locked/offline Cargo: host+harness
still excludes Store/SQLite, and kernel no-default+alloc has no normal dependency.
All three Rust roots pass edition-2021 rustfmt with `skip_children=true`; scoped
tracked/new-file whitespace checks pass. Independent source/fixture review found
no blocker. Owned job outputs were fully inspected and ACKed. Pinned Rust 1.98.1
and broad workspace/platform/performance qualification remain open.

**Checkpoint:** ten owned paths, all unstaged: two modified Rust files
(`crates/aw-agent-core/src/lib.rs`, `crates/aw-host/tests/harness_admission.rs`),
one new Rust file (`crates/aw-agent-core/src/instructions.rs`) and seven existing
plan/handoff documents. Scoped index empty. No Store/wire schema, manifest,
lockfile or dependency change; product 0.15.0 / Store schema 68 remain. No second
commit, push, tag, release, publication, deployment, history rewrite or new
worktree. UX/staging, unrelated work and frozen physical Sandbox remain untouched.

**Next executable boundary — exact pending-context admission:** a read-only
source audit identifies the prerequisite before general ContextProgram selection.
`Agent::prepare_provider_projection` reads additional_context_for_segment before
awaited Prompt Hooks, then Turn admission follows. TurnStart contains only Turn
ID, prompt and identity. Store `SessionHandle::begin_sync` later calls
`context::apply::consume_pending`, which re-reads all current pending blocks,
links original artifact facts/dependencies/release derivations and consumes them.
NextPrompt insertion and discard change pending rows without advancing branch
head/revision. A provider-only selector would therefore disagree with durable
consumption; existing head CAS does not capture this attachment-set change.
This is source-audit evidence for a new contract; no mutation-race regression
was executed or new acceptance behavior implemented in this checkpoint.

The next narrow slice should retain current all-attachment behavior and order:

1. Obtain a bounded typed capture with the original authorized pending blocks
   from the same Store read transaction, including an **explicit empty capture**.
   Bind original target and exact ordered attachment/artifact identity sufficiently
   to compare the observed blocks. This is observation evidence, never a grant.
2. Carry it through original Agent preparation to a strict optional journal
   admission port, composing with harness identity. Preserve legacy uncaptured
   journals; reject an explicit capture when its journal cannot validate it.
   Prefer a native typed port over changing serialized TurnStart or adding a ledger.
3. Reauthorize and compare inside original begin_sync before prompt insertion or
   consumption. Keep branch/writer, source/release, audience/model-account, harness
   and current-authority checks. Forward both ports through the existing
   `src/subagents.rs::BudgetJournal` wrapper rather than falling back silently.
4. Extend `crates/aw-store/tests/context_flow.rs::next_prompt_attachment_is_consumed_once_and_not_repeated`
   with a paused real Prompt Hook. Add/discard while head/revision stay unchanged,
   including empty-to-nonempty mutation; require refusal before provider, accepted
   Turn/Run or consumption. A deliberate fresh read/retry consumes exactly the
   current authorized set once; preserve the existing no-repeat assertion.

Filtering/reordering/truncation remain a later explicit acceptance contract.
Omitted rows keep the old target head and become stale when admission advances
it; they cannot silently rebase or disappear. `prompt_artifacts` currently reads
membership ordered by artifact ID, without selected order/truncation evidence.
General ContextProgram/ContextProjection and Context-role selection must retain
original ContextBlock/ContextFlow and DisclosureManifest closure, current
authority and later authority-segment preparation. A View result alone cannot
authorize model admission. Accepted history, separately admitted Summary work
and original ContextFlow application CAS remain their original owners.

Concrete State values/CAS/migration still need a real consumer and mutable owner.
Execution Strategy and Toolset contracts must converge original Agent/pipeline/
ToolRegistry/ToolBindingAuthority owners. Independent guardian/delegated selection,
admitted old/new overlap, continuation/state/checkpoint retirement, remaining
public facets and full HP-1–3/V1–V7 remain open.

### Signed native instructions and exact pending-context admission — 2026-11-29

**Commit:** user authorized commit, then continuation. Signed
`d0b1fd5a25843b7bf2970bdd6652c7adb06f912e`
(`feat(harness): add typed native instruction programs`) on exact parent
`c36009d031015c3aa643f92ebe0982fe274a0149`. Exactly ten owned paths: the three
validated instruction Rust paths and seven existing plan/handoff documents.
The temporary index staged/wrote only that tree. SSH signature, exact parent
and paths verified before expected-parent ref publication; only owned real-index
entries were updated. Owned paths were clean afterward, unrelated staging stayed
opaque. No fetch/push. Existing `main` is 6 ahead / 0 behind locally recorded
`origin/main` at `f33c8c29219836ad76092e8ccc7b71d10bfed8f7`; no freshness claim.

**Delivered after commit, uncommitted:**

- `PreparedContextBlocks` retains original ordered blocks and optional fixed
  32-byte `PendingContextCapture`. Explicit empty capture differs from legacy
  None. Both are native comparison data; serialized TurnStart stays unchanged.
- `TurnJournal::prepare_context_for_segment` preserves legacy additional-context
  behavior by default. `begin_with_context` composes optional harness/capture;
  an unsupported explicit capture refuses before either legacy begin. The Agent
  carries its initial capture across awaited Prompt work into that original
  admission once. Later authority-segment rebuilds do not create another begin.
- Store reads blocks and capture in the same authorized transaction. The domain
  fingerprint binds Store ID/restore generation, actor/current user mapping,
  Session/branch/head/revision and all ordered block IDs, text and source evidence.
- Original begin reauthorizes the current set, compares an explicit capture before
  allocating prompt/Run IDs or inserting the prompt, then passes those same fresh
  blocks to original consumption. All-attachment order and original artifact
  facts/dependencies/release derivations/associations remain. Legacy begin skips
  hashing but retains reauthorization. No new operation ledger or Store schema.
- A mismatch returns Conflict without provider use, accepted Turn/Run or
  consumption. Deliberate fresh preparation on the same Agent remains supported.
  Current source/release, audience/model-account, writer, branch and harness gates
  remain independent of fingerprint equality.
- BudgetJournal forwards both typed ports without altering budget/settlement
  ownership. The real stable-child scenario asserts explicit empty capture and
  rejects the wrong inherited harness through the combined admission path.

**Focused validation — Rust/Cargo 1.95.0, locked/offline:**

| Boundary | Command/filter | Result |
|---|---|---|
| Core capture defaults and harness composition | `cargo test -p aw-agent-core --no-default-features --lib --locked --offline journal::context_capture_tests:: -- --test-threads=1` | 3 passed |
| Original ContextFlow, exact pending mutations and disclosure | `cargo test -p aw-store --features routing,pipelines --test context_flow --locked --offline -- --test-threads=1` | 29 passed; 20.02s |
| Legacy uncaptured JSONL/recovery | `cargo test -p aw-store-jsonl --test compaction --locked --offline -- --test-threads=1` | 5 passed; 27.93s |
| Retained native R1/R2 activation/recovery | `cargo test -p aw-host --no-default-features --features harness,service --test harness_admission --locked --offline frozen_native_activation_drives_original_turns_and_recovers_exact_provenance -- --exact --test-threads=1` | 1 passed; 0.95s |
| Real child Agent and BudgetJournal lifecycle | `cargo test -p aw-cli --bin aw --locked --offline subagents::tests::stable_agent_survives_initial_turn_continues_and_closes_without_reallocation -- --exact --test-threads=1 --nocapture` | 1 passed; 1.13s |

**39 distinct tests pass.** The expanded existing next-prompt fixture additionally
passed its exact focused filter before the full 29-test suite (0.95s). It pauses
a real native Prompt Hook and tests A→A+B, A→empty and empty→A with unchanged
branch head/revision/next Turn. Each conflict leaves provider calls, original
Turn lookup, active Run, usage, tree and pending rows unchanged. Same-Agent retry
uses the new provider-exact ordered set and consumes it once; the next Turn does
not repeat it. Original accepted prompts/history remain intact.

The same scenario revokes the real source release during the pause. No provider,
Run, usage or accepted history is created. Renewed permission does not revive the
artifact's old release version; explicit discard remains original cleanup.
The first fixture compile needed its missing test-local SessionBackend trait
import for canonical Turn lookup; this was corrected before successful execution.

Strict/check commands passed:

```sh
cargo clippy -p aw-agent-core --no-default-features --lib --locked --offline --no-deps -- -D warnings
cargo clippy -p aw-agent-core --no-default-features --features routing,planner,reviewer --lib --locked --offline --no-deps -- -D warnings
cargo clippy -p aw-store --features routing,pipelines --lib --locked --offline --no-deps -- -D warnings
cargo clippy -p aw-cli -p aw-host -p aw-store --features aw-host/harness,aw-store/routing,aw-store/pipelines --lib --locked --offline --no-deps -- -D warnings
cargo check -p aw-cli --bin aw --locked --offline
cargo check -p aw-cli --bin aw --no-default-features --features minimal --locked --offline
```

Strict libraries are warning-free. Minimal retains the existing
`configured_agent_options` / `local_provider_account` unused-function warnings.
All eight Rust files pass edition-2021 rustfmt with `skip_children=true`; scoped
whitespace checks pass. Independent core/Store/wrapper/fixture review found no
blocker. All owned jobs completed, full outputs inspected and ACKed. No manifest
or lockfile change. Pinned Rust 1.98.1 and broad workspace/platform/performance
qualification remain open.

**Checkpoint:** fifteen tracked owned paths, all unstaged: core
`agent.rs`, `context.rs`, `journal.rs`, `lib.rs`; Store `context/apply.rs`,
`journal.rs`, `tests/context_flow.rs`; root `src/subagents.rs`; seven existing
plan/handoff docs. Scoped index empty. No new files, Store/wire schema, manifest,
lockfile or dependency change; product 0.15.0 / Store schema 68 remain. No second
commit, push, tag, release, publication, deployment, history rewrite or new worktree.
UX/staging, unrelated work and frozen physical Sandbox remain untouched.

**Next:** the exact pending-set prerequisite is implemented. General ContextProgram
selection still needs explicit omitted-attachment disposition and durable selected
order/truncation, with original ContextFlow provenance/current disclosure and
later authority-segment projection semantics. Leaving omitted rows at their old
target makes them stale; silent rebase/discard is not authorized. The existing
prompt association stores membership, not selected projection order. Keep accepted
history and original ContextFlow application/paid Summary owners intact. This
native comparison port is not a full Context-role implementation or wire feature.

Concrete State values/CAS/migration, original Strategy/Toolset composition,
independent guardian/delegated selection, admitted old/new overlap, generalized
continuation/state/checkpoint retirement, remaining public facets and full
HP-1–3/V1–V7 remain open.


### Signed pending-context admission and durable original context order — 2026-11-29

**Committed at turn entry:**
`ac016eb867112b4249c229fafc6a59b581e552b6`
(`feat(context): bind pending blocks to original turn admission`), exact parent
`d0b1fd5a25843b7bf2970bdd6652c7adb06f912e`; author time
**2026-11-29 20:00:11 +08:00**. Exactly fifteen owned paths, SSH signature and
expected parent verified before atomic publication. Only owned real-index entries
were updated; unrelated staging stayed opaque. Existing `main` is 7 ahead / 0
behind locally recorded `origin/main` at
`f33c8c29219836ad76092e8ccc7b71d10bfed8f7`. No fetch/push or freshness claim.

**Delivered after commit, uncommitted:**

- Original ContextFlow records the admitted pending artifact order in immutable
  `context_prompt_projections`: at most eight occurrences, including repeated
  artifacts and explicit empty. Distinct membership retains original source,
  artifact facts, dependencies and release derivations. Recording occurs after
  original consumption inside the same admission transaction.
- Normal Store migration 68→69 adds only that original-owner evidence table and
  immutability constraints. No legacy backfill. Prompt payloads, accepted history
  and HistoryBase remain unchanged. Readers use exact order when present; absent
  evidence retains historical sorted membership without an exact-order claim.
- Archive v3 adds bounded PromptProjection records alongside unique membership.
  The importer validates prompt kind, artifact presence and membership before
  mutation, remaps IDs while preserving repetitions/empty, and keeps original
  private/unverified-history and reconciliation semantics. Legacy v1/v2 do not
  acquire fabricated projection evidence. Older readers refuse required v3 data.
- Workspace replica v4 carries optional exact records through original snapshot
  hashing and a v4 signature transcript. Absence omits the field and retains v3
  bytes/hash/signatures. Import validates shape and requires order and presence
  equality for each existing incoming prompt: no exact/legacy downgrade or retrofit.
  Original source identity, grants, writer fencing, divergence and transaction
  owners remain. Rejected evidence creates no partial imported state.

**Concrete failures exposed by replica validation:**

The initial three replica tests failed at original imported Agent creation with
SQLite FK 787, including legacy v3 snapshots with no new projection records.
Temporary diagnostics localized the missing original Domain principal declaration
required by logical Sandbox binding. The constructor now calls the existing
`principal_groups::ensure_user_principal` for the imported Session's stable owner
and exact snapshot Domain before original Agent creation. It declares known-user
namespace metadata only; existing deleted/conflicting names refuse. Tests prove
no imported Domain membership/admin authority, and identity continuity passes.
No physical Sandbox code or grant owner changed.

That correction exposed the existing artifact failback comparison: original
SummaryArtifact struct JSON and replica Value JSON have different field ordering.
The owner now compares decoded JSON values while retaining exact owner, timestamp,
owner-user compatibility and canonical digest checks. Original stored bytes are
not rewritten. Actual signed failback succeeds; changed immutable artifact data
still refuses. All temporary diagnostics were removed. Failed and corrected jobs
were fully inspected and ACKed, not represented as an initial clean pass.

**Focused validation — Rust/Cargo 1.95.0, locked/offline:**

| Boundary | Command/filter | Result |
|---|---|---|
| Store migration and original views | `cargo test -p aw-store --features routing,pipelines --lib --locked --offline session_view_regressions:: -- --test-threads=1` | 10 passed; 7.65s |
| Original ContextFlow, disclosure and disk/archive evidence | `cargo test -p aw-store --features routing,pipelines --test context_flow --locked --offline -- --test-threads=1` | 30 passed; 25.23s |
| Original archive/owner-only export behavior | `cargo test -p aw-store --features routing,pipelines --test store --locked --offline export_ -- --test-threads=1` | 5 passed; 3.62s |
| Original backup snapshot | `cargo test -p aw-store --features routing,pipelines --test store --locked --offline backup_is_valid_snapshot_and_no_overwrite -- --exact --test-threads=1` | 1 passed; 0.78s |
| Replica handoff/failback, provenance and divergence | `cargo test -p aw-store --features routing,pipelines --test resources --locked --offline workspace_replica_ -- --test-threads=1` | 3 passed; 4.87s |
| Stable identity across replication | `cargo test -p aw-store --features routing,pipelines --test resources --locked --offline identity_continuity_authenticates_same_stable_user_across_workspace_replica -- --exact --test-threads=1` | 1 passed; 1.40s |
| Original native R1/R2 admission/activation/recovery | `cargo test -p aw-host --no-default-features --features harness,service --test harness_admission --locked --offline frozen_native_activation_drives_original_turns_and_recovers_exact_provenance -- --exact --test-threads=1` | 1 passed; 0.98s |

**51 distinct tests pass.** Earlier exact scenario/reruns are not double-counted.
The real ContextFlow fixture verifies provider order with repeated attachment of
one artifact, empty subsequent Turn, disk reopen, downstream source evidence,
archive ID remapping, private/reconciliation/zero-usage behavior and five malformed
imports with valid checksums failing atomically. Actual legacy v1/v2 archives
re-export without fabricated exact rows. The replica fixture retains original
failover/failback and qualifies signed equal retry, changed order, both Some/None
collisions, changed artifact data, malformed shapes, legacy byte roundtrip and
unchanged exact evidence after refusal.

Strict/build commands passed:

```sh
cargo clippy -p aw-store --features routing,pipelines --lib --locked --offline --no-deps -- -D warnings
cargo check -p aw-cli --bin aw --locked --offline
cargo check -p aw-cli --bin aw --no-default-features --features minimal --locked --offline
```

Strict Store was repeated after the concrete replica repairs and is warning-free.
Minimal retains the two existing `configured_agent_options` / `local_provider_account`
unused-function warnings. Eight Rust files pass edition-2021 rustfmt with
`skip_children=true`; scoped whitespace checks pass. Independent review covers
Store/migration, archive, replica, constructor authority and immutable artifact
comparison. All owned jobs are complete, full output inspected and ACKed.
No manifest, lockfile or dependency graph change; graph checks from the earlier
instruction checkpoint are retained evidence, not newly rerun here.

**Checkpoint:** sixteen owned paths, all unstaged: eight tracked Rust files
(Store `src/archive.rs`, `src/context/apply.rs`, `src/context/mod.rs`, `src/lib.rs`,
`src/types.rs`, `src/workspace_replica.rs`, `tests/context_flow.rs`,
`tests/resources.rs`), new `migrations/069_prompt_context_projections.sql`, and
seven existing plan/handoff docs. Scoped index empty. Product 0.15.0; Store schema
69; session-tree archive v3 when exact records exist; Workspace replica v4 when
exact records exist. JSONL TurnJournal v1 and shared Control/MCP remain unchanged.
No second commit, push, tag, release, publication, deployment, history rewrite or
new worktree. UX/staging, unrelated work and frozen physical Sandbox preserved.

**Next:** durable full-set evidence is implemented. General ContextProgram needs
explicit omitted-attachment disposition, bounded selected/truncated content and
later authority-segment projection semantics through original ContextFlow/current
disclosure. Omitted rows cannot silently rebase or disappear; provider filtering
alone cannot diverge from original Store consumption. Preserve admitted capture,
exact ordered evidence and distinct source membership. No Context-role executable
selection is delivered yet. A View result remains insufficient source authority.

Concrete State values/CAS/migration, original Strategy/Toolset composition,
independent guardian/delegated selection, admitted old/new overlap, generalized
continuation/state/checkpoint retirement, remaining public facets and full
HP-1–3/V1–V7 remain open. Pinned Rust 1.98.1 and broad workspace/platform/performance
qualification remain unexecuted.


### Signed durable context order and executable native Context ordering — 2026-11-29

**Committed at turn entry:**
`dc7dce8db1887997fd617de75c443ce0fdb3124f`
(`feat(context): preserve original prompt projection order`), exact parent
`ac016eb867112b4249c229fafc6a59b581e552b6`; author time
**2026-11-29 20:22:29 +08:00**. Exactly sixteen owned paths, expected parent and
SSH signature verified before atomic publication. Only owned real-index entries
were updated; unrelated staging stayed opaque. Existing `main` is 8 ahead / 0
behind locally recorded `origin/main` at
`f33c8c29219836ad76092e8ccc7b71d10bfed8f7`. No fetch/push or freshness claim.

**Delivered after commit, uncommitted:**

- Public native `ContextProgram`, `ContextInput`, `ContextProjection` and
  `ContextFuture` provide fixed AgentBuilder configuration. Borrowed input contains
  the original prompt, current invocation identity and original authorized pending
  blocks. Construction and history loading do not evaluate the program. The
  existing fresh-execution-identity path retains fixed native configuration while
  dropping conversation, journal and Session authority; selected-parent builders
  do not acquire a new automatic Context implementation.
- A projection is a bounded complete permutation of attachment node IDs, not
  artifact IDs. At most eight IDs, each nonempty and at most 128 bytes; duplicates,
  missing or unknown selections refuse. Empty selects only an empty set. The
  shared helper validates the complete set before moving any original block,
  retaining text, source evidence and distinct repeated-artifact occurrences.
- Initial Agent preparation requires explicit owner capture, including empty, and
  validates the original input/blocks/count/byte limits before the awaited callback.
  Its result precedes original Prompt Hooks and retains combined-message budgets
  and final authority checks. Original cancellation/deadline cover native async
  execution; panics become refusal. Later authority-segment rebuilds preserve
  existing behavior and skip the program; selected one-shot attachments are not
  promised to persist across those rebuilds.
- `TurnJournal::begin_with_context_projection(start, harness, capture, projection)`
  combines the existing pin/capture with the optional typed order. The default
  rejects explicit projection before any legacy admission; absence delegates
  `begin_with_context`. Original TurnStart serialization remains unchanged.
  BudgetJournal forwards the complete port to the original SessionHandle.
- Store rejects explicit projection without capture before taking admission
  bindings. The original transaction reauthorizes the current set and compares
  its original ordered capture before applying the proposed permutation. It
  inserts and consumes that same fresh vector, retaining existing schema-69
  exact ordered evidence and all original writer, source, disclosure, harness,
  branch and current-authority gates. No second journal, registry or authority
  owner is introduced.

This is a fixed trusted native pending-context ordering program. It is not
registered Context-role execution or live replacement. The current Context role
remains host-attested and unchanged by native activation. No history/View/source
lookup or paid-work port is added, and native code is not promised effect-free.
Omission, duplication, new blocks, changed contents and truncation are unsupported.

**Focused validation — Rust/Cargo 1.95.0, locked/offline:**

| Boundary | Command/filter | Result |
|---|---|---|
| Native complete selection, panic and original request control | `cargo test -p aw-agent-core --no-default-features --lib --locked --offline context_program::tests:: -- --test-threads=1` | 3 passed; 0.03s |
| Legacy capture and explicit projection admission | `cargo test -p aw-agent-core --no-default-features --lib --locked --offline journal::context_capture_tests:: -- --test-threads=1` | 4 passed; 0.00s |
| Original ContextFlow, current disclosure, ordered provider and archive evidence | `cargo test -p aw-store --features routing,pipelines --test context_flow --locked --offline -- --test-threads=1` | 31 passed; 22.68s |
| Stable child ownership and BudgetJournal projection forwarding | `cargo test -p aw-cli --bin aw --locked --offline subagents::tests::stable_agent_survives_initial_turn_continues_and_closes_without_reallocation -- --exact --test-threads=1 --nocapture` | 1 passed; 1.17s |
| Original JSONL recovery and compaction | `cargo test -p aw-store-jsonl --test compaction --locked --offline -- --test-threads=1` | 5 passed; 28.65s |
| Original native R1/R2 admission/activation/recovery | `cargo test -p aw-host --no-default-features --features harness,service --test harness_admission --locked --offline frozen_native_activation_drives_original_turns_and_recovers_exact_provenance -- --exact --test-threads=1` | 1 passed; 0.98s |

**45 distinct tests pass.** Durations are test execution, excluding build/lock waits.
Core exercises rejection before mutation/callback/admission/provider, missing
capture, invalid original blocks, unsupported journals, panic, timeout/cancellation
and dropping a suspended native future. The independently authored Store fixture
reverses A/B/A/C attachment occurrences, proves provider order differs from original
pending order, and retains repeated/empty evidence through reopen and archive ID
remapping. A paused real ContextProgram races a new pending attachment: original
capture conflict occurs with zero provider calls, Runs, usage, history or
consumption, followed by an explicit same-Agent fresh retry that succeeds.
Direct Store calls with absent capture, omitted IDs or unknown IDs also refuse
without effects. The child test reaches the original wrong-harness conflict through
the new forwarding port and retains its existing allocation/continuation/close checks.

Strict/build commands passed:

```sh
cargo clippy -p aw-agent-core --no-default-features --lib --locked --offline --no-deps -- -D warnings
cargo clippy -p aw-agent-core --no-default-features --features routing,planner,reviewer --lib --locked --offline --no-deps -- -D warnings
cargo clippy -p aw-store --features routing,pipelines --lib --locked --offline --no-deps -- -D warnings
cargo check -p aw-cli --bin aw --locked --offline
cargo check -p aw-cli --bin aw --no-default-features --features minimal --locked --offline
```

The three strict cuts are warning-free. Minimal CLI retains the existing
`configured_agent_options` / `local_provider_account` unused-function warnings.
All seven Rust paths pass edition-2021 rustfmt with `skip_children=true`; scoped
tracked whitespace and direct new-file whitespace checks pass. Independent review
covers core/Store/wrapper ownership, actual provider/race fixtures and the documented
fixed-program boundary. No test or build failed in this checkpoint. All five owned
durable jobs are complete, full output inspected and ACKed. No manifest, lockfile or
dependency change; previous dependency graph checks are retained evidence, not
newly rerun. Pinned Rust 1.98.1 and broad workspace/platform/performance qualification
remain unexecuted.

**Checkpoint:** fourteen owned paths, all unstaged: core `src/agent.rs`,
`src/journal.rs`, `src/lib.rs` and new `src/context_program.rs`; Store
`src/journal.rs`, `tests/context_flow.rs`; root `src/subagents.rs`; seven existing
plan/handoff docs. Thirteen tracked modifications and one new untracked Rust file;
scoped index empty. Product 0.15.0 / Store schema 69 / archive v3 / replica v4 remain;
JSONL TurnJournal v1 and shared Control/MCP wire contracts remain unchanged.
No second commit, push, tag, release, publication, deployment, history rewrite or
new worktree. UX/staging, unrelated work and frozen physical Sandbox preserved.

**Next:** define explicit omitted-attachment disposition and bounded truncation
through the same capture/admission/evidence owners before broadening selection.
Omitted pending rows cannot silently rebase or disappear, and provider filtering
cannot diverge from original Store consumption/evidence. Then finish checked
Context-role registration, original native preparation and live replacement with
exact dependency preservation; do not infer executable code from arbitrary fields
or add a parallel registry. Later authority-segment semantics remain open.
Preserve accepted history, original ContextFlow/paid Summary and disclosure owners.

Concrete State values/CAS/migration, original Strategy/Toolset composition,
independent guardian/delegated selection, admitted old/new overlap, generalized
continuation/state/checkpoint retirement, remaining public facets and full
HP-1–3/V1–V7 remain open.


### Signed native Context ordering and explicit selection/discard — 2026-11-29

**Committed at turn entry:**
`5ee840e123c73789c845aba665c86ca2ce4c80ba`
(`feat(context): execute native pending context ordering`), exact parent
`dc7dce8db1887997fd617de75c443ce0fdb3124f`; author time
**2026-11-29 20:49:03 +08:00**. Exactly fourteen owned paths, expected parent
and SSH signature verified before atomic publication. Only owned real-index
entries were updated; unrelated staging stayed opaque. Existing `main` is 9 ahead /
0 behind locally recorded `origin/main` at
`f33c8c29219836ad76092e8ccc7b71d10bfed8f7`. No fetch/push or freshness claim.

**Delivered after commit, uncommitted:**

- `ContextProjection::with_discarded(selected, discarded)` represents a complete
  explicit partition of the original captured attachment IDs. At most eight total,
  valid bounded IDs, no duplication or cross-list overlap; every original ID must
  be selected or explicitly discarded once. A subset without disposition refuses.
  Existing `new`, `Default` and `reorder` preserve complete-order behavior.
- Shared `apply(&mut Vec<ContextBlock>)` validates the entire partition before
  moving originals, retains selected order and returns discarded original blocks.
  The same small validation/movement helper serves complete ordering and subset
  selection. Text, source evidence, artifact identity and repeated occurrences
  are unchanged; no content cloning or rewriting is needed for selection.
- Agent changes only its local provider projection. Full-set pre-callback input/
  count/byte limits, current-authority checks and the original captured observation
  remain. The complete proposal and original capture enter the existing journal
  port; BudgetJournal's existing forwarding requires no new method.
- Original Store admission reauthorizes all pending sources, including proposed
  discards, compares the full ordered capture, then partitions the fresh vector.
  Selected originals alone create prompt membership, dependencies, derivations
  and exact ordered evidence. Explicit omissions use existing pending
  `state='discarded'` and original `context.prompt_discard` audit facts with
  `prompt_node`, `artifact_id` and `attachment_id`.
- Selection consumption, explicit discard, audit, prompt insertion and exact
  evidence stay in the original admission transaction. Late failure rolls them
  back together. The shared private discard transition preserves the original
  public manual-discard API's idempotence; admission additionally requires one
  expected pending row to change. No implicit rebase or stale carry-forward.
- This remains fixed native Agent configuration. Live Context-role registration/
  replacement, broader source lookup and later authority-segment semantics remain
  open. Discarded application rows stay local original Store facts, not portable
  prompt evidence or a new application ledger.

**Focused validation — Rust/Cargo 1.95.0, locked/offline:**

| Boundary | Command/filter | Result |
|---|---|---|
| Native partition, compatibility, panic and original request control | `cargo test -p aw-agent-core --no-default-features --lib --locked --offline context_program::tests:: -- --test-threads=1` | 4 passed; 0.03s |
| Legacy capture and explicit projection admission | `cargo test -p aw-agent-core --no-default-features --lib --locked --offline journal::context_capture_tests:: -- --test-threads=1` | 4 passed; 0.00s |
| Original ContextFlow, native subset/discard, authority, rollback and durable evidence | `cargo test -p aw-store --features routing,pipelines --test context_flow --locked --offline -- --test-threads=1` | 32 passed; 22.82s |
| Original native R1/R2 admission/activation/recovery | `cargo test -p aw-host --no-default-features --features harness,service --test harness_admission --locked --offline frozen_native_activation_drives_original_turns_and_recovers_exact_provenance -- --exact --test-threads=1` | 1 passed; 0.99s |

**41 distinct tests pass.** Durations exclude Cargo build/lock waits; diagnostic
and corrected reruns are not double-counted. The prior full-permutation disk/
archive fixture remains. The added coherent subset fixture uses repeated A/B/A/C
attachments, selects original A/C occurrences in program order and explicitly
discards B. It checks actual provider input, preserved artifact text, discard-all
with explicit empty evidence, and subsequent Turns without stale pending rows.

A fixture-only SQLite trigger aborts projection insertion after selected
consumption, discard and audit writes. The original transaction rolls back:
pending rows, branch/head/next-turn and history remain unchanged; no active Run,
usage or discard audit survives. Disk reopen verifies consumed/discarded states
and exact original audit identities. Downstream ContextFlow and archive ID
remapping preserve selected-only evidence, repetitions and explicit empty;
the omitted-only artifact is absent from that target's export inventory.

The existing paused native-program scenario now proposes explicit discard.
An attachment arriving during its await causes capture conflict before effects;
all current rows remain and an explicit fresh retry succeeds. Revoking an omitted
source during a real callback still denies admission before provider entry.
Regrant does not rehabilitate the old release: the attachment remains until
explicit original-owner discard. Selection does not bypass full-set authority.

Strict/build commands passed:

```sh
cargo clippy -p aw-agent-core --no-default-features --lib --locked --offline --no-deps -- -D warnings
cargo clippy -p aw-agent-core --no-default-features --features routing,planner,reviewer --lib --locked --offline --no-deps -- -D warnings
cargo clippy -p aw-store --features routing,pipelines --lib --locked --offline --no-deps -- -D warnings
cargo check -p aw-cli --bin aw --locked --offline
cargo check -p aw-cli --bin aw --no-default-features --features minimal --locked --offline
```

The three strict cuts are warning-free. Minimal CLI retains the existing
`configured_agent_options` / `local_provider_account` unused-function warnings.
Six Rust paths pass edition-2021 rustfmt with `skip_children=true`; scoped
whitespace passes. Independent core/Store/fixture review found no blocker.

**Initial failures and correction:** the first strict Store build rejected
shorthand `&self.connection()?` because its original connection guard did not
coerce at that expression. Retaining the original local guard binding resolved
it without changing behavior. The first ContextFlow run passed 31 tests and
failed the new rollback assertion: the deliberate SQLite trigger yields
`Error::StorageDetail`, while the fixture expected `Error::Storage`. A focused
diagnostic confirmed the actual late-failure marker. The corrected assertion
requires that marker in StorageDetail; the full 32-test rerun passes. No production
repair was needed for that test. Temporary diagnostics were removed.

All eight owned durable jobs completed; complete outputs, including failures,
were inspected and ACKed. Prior JSONL/child-wrapper tests and dependency graph
checks remain retained evidence, not newly rerun or included in this total.
No manifest, lockfile or dependency change. Pinned Rust 1.98.1 and broad workspace/
platform/performance qualification remain unexecuted.

**Checkpoint:** thirteen tracked owned paths, all unstaged: core `src/agent.rs`,
`src/context_program.rs`, `src/journal.rs`; Store `src/context/apply.rs`,
`src/journal.rs`, `tests/context_flow.rs`; seven existing plan/handoff docs.
Scoped index empty; no new files. Product 0.15.0 / Store schema 69 / archive v3 /
replica v4 / JSONL TurnJournal v1 remain. Shared Control/MCP wire contracts remain
unchanged. No second commit, push, tag, release, publication, deployment, history
rewrite or new worktree. UX/staging, unrelated work and frozen physical Sandbox
preserved.

**Next:** bounded truncation first requires truthful per-occurrence projection
evidence. Current `prompt_evidence` reconstructs full immutable artifact text from
artifact IDs; truncating only provider input would falsely record the entire text
as supplied. Define bounded exact UTF-8/content semantics and evolve original
Store readback plus archive/replica evidence before enabling prefixes. Retain full
source provenance/disclosure and original capture/admission owners. Native
Context-role registration, checked preparation and live replacement still need
the original registry/resolver with exact dependency preservation; no parallel
registry or executable inference from arbitrary component fields.

Broader source selection, later authority-segment semantics, concrete State values/
CAS/migration, original Strategy/Toolset composition, independent guardian/
delegated selection, admitted old/new overlap, generalized continuation/state/
checkpoint retirement, remaining public facets and full HP-1–3/V1–V7 remain open.


### Signed selection/discard and exact native Context prefixes — 2026-11-29

**Committed at turn entry:**
`51ce053729da8b50e1f6f09a9dd0e90f88f7df95`
(`feat(context): admit explicit context selection and discard`), exact parent
`5ee840e123c73789c845aba665c86ca2ce4c80ba`; author time
**2026-11-29 21:07:06 +08:00**. Exactly thirteen owned paths, expected parent and
SSH signature verified before atomic publication. Only owned real-index entries
were updated; unrelated staging stayed opaque. Existing `main` is 10 ahead / 0
behind locally recorded `origin/main` at
`f33c8c29219836ad76092e8ccc7b71d10bfed8f7`. No fetch/push or freshness claim.

**Delivered after commit, uncommitted:**

- Public native `ContextPrefix::new(bytes)` accepts positive bounds through
  `MAX_SUMMARY_OUTPUT`; `text(&str)` validates exact UTF-8 boundaries, original
  length and nonblank output. No rounding/clamping. `with_prefix(id, prefix)`
  targets one selected attachment occurrence; unknown, discarded or duplicate
  configured targets refuse. Bounds align with existing selected IDs, allowing
  repeated artifact occurrences to select different prefixes.
- Shared `ContextProjection::apply` validates the entire selected/discarded
  partition and every requested bound before any movement or truncation. Selected
  blocks retain original identity and full source evidence; discarded originals
  stay complete. Existing full-order/discard constructors remain full-text.
  `reorder` rejects prefix intent. Full-length native requests are harmless
  no-ops and canonicalize to absent bounds in durable evidence.
- Existing Agent integration needs no new execution path. It retains original
  full-set capture, source/current-authority gates, pre-callback input budgets,
  cancellation/deadline and original admission. The provider receives exact prefix
  text inside the existing derived-context wrapper; no synthetic bytes are appended.
  ContextBlock/HistoryState/JSONL v1 shapes remain unchanged.
- Normal Store schema 69→70 adds nullable `prefix_bytes_json` to the original
  immutable prompt projection row. Existing rows retain NULL and byte-identical
  artifact-ID JSON; original update/delete triggers protect the new column.
  No backfill or parallel fact table. A present vector aligns with every artifact
  occurrence and contains at least one strict prefix; all-full is canonical None.
- Original consumption compares selected text to immutable artifact text, rejects
  non-prefix edits and derives exact bounds. Shared Store shape/content validation
  reuses the core prefix validator. Readback returns actual supplied text plus
  optional `prefix_bytes` for shortened occurrences, retaining full source refs.
  Original atomic selected consumption/discard, membership and provenance remain.
- Archive PromptProjection and WorkspaceReplicaPromptProjection add optional
  per-occurrence bounds, omitted for full data. Actual prefixes use archive v4 or
  replica v5; full data retains archive v1–v3 and replica v3/v4 serialization and
  signing domains. Replica v5 has its own transcript domain. Original imports
  validate canonical bounds/content before mutation, preserve alignment during
  artifact-ID remapping and compare exact prefix values/presence for existing
  prompts. Changed bounds, downgrade or retrofit refuse.

**Focused validation — Rust/Cargo 1.95.0, locked/offline:**

| Boundary | Command/filter | Result |
|---|---|---|
| Native UTF-8 prefixes, partition compatibility and request control | `cargo test -p aw-agent-core --no-default-features --lib --locked --offline context_program::tests:: -- --test-threads=1` | 5 passed; 0.03s |
| Legacy capture and explicit projection admission | `cargo test -p aw-agent-core --no-default-features --lib --locked --offline journal::context_capture_tests:: -- --test-threads=1` | 4 passed; 0.00s |
| Original Store views, real migration and canonical prefix evidence | `cargo test -p aw-store --features routing,pipelines --lib --locked --offline session_view_regressions:: -- --test-threads=1` | 11 passed; 8.15s |
| ContextFlow, provider/readback, rollback and archive evidence | `cargo test -p aw-store --features routing,pipelines --test context_flow --locked --offline -- --test-threads=1` | 32 passed; 24.24s |
| Signed replica handoff/failback, prefix collisions and legacy compatibility | `cargo test -p aw-store --features routing,pipelines --test resources --locked --offline workspace_replica_ -- --test-threads=1` | 3 passed; 6.20s |
| Stable identity across replication | `cargo test -p aw-store --features routing,pipelines --test resources --locked --offline identity_continuity_authenticates_same_stable_user_across_workspace_replica -- --exact --test-threads=1` | 1 passed; 1.62s |
| Original native R1/R2 admission/activation/recovery | `cargo test -p aw-host --no-default-features --features harness,service --test harness_admission --locked --offline frozen_native_activation_drives_original_turns_and_recovers_exact_provenance -- --exact --test-threads=1` | 1 passed; 1.33s |

**57 distinct tests pass.** Durations exclude Cargo build/lock waits. Core proves
valid first/invalid later bounds refuse before any movement or truncation, exact
multibyte boundaries, nonblank output, full-length no-op and repeated-artifact
occurrence identity/source preservation. Migration qualification retains actual
schema69 full rows, byte-identical order JSON, NULL bounds and immutable triggers.

The existing subset/disposal fixture now runs full and prefix variants. It checks
actual provider body text, direct invalid-UTF-8 journal refusal, late rollback of
consumption/discard/evidence, unchanged immutable artifacts, repeated selected
occurrences, full-length canonicalization, discard-all and subsequent Turns.
Reopen and ContextFlow readback preserve exact prefix text, explicit bounds and
original sources. Archive remapping preserves full artifact bodies plus exact
per-occurrence bounds; seven malformed/downgraded archives with valid checksums
fail without partial Sessions. The separate original full-order/legacy archive
scenario remains unchanged.

The existing signed replica handoff/failback fixture uses distinct 3-byte and
9-byte prefixes of repeated Unicode artifact occurrences plus a full artifact.
It qualifies v5 transfer, equal retry, changed-prefix/presence collisions, eleven
malformed graph/version/bound cases and original writer/identity continuity.
A canonical v4 full clone retains field omission, exact serialization/hash and
its original signing transcript; prefix downgrade/retrofit collision refuses.
Original v3 absence compatibility remains covered.

Strict/build commands passed:

```sh
cargo clippy -p aw-agent-core --no-default-features --lib --locked --offline --no-deps -- -D warnings
cargo clippy -p aw-agent-core --no-default-features --features routing,planner,reviewer --lib --locked --offline --no-deps -- -D warnings
cargo clippy -p aw-store --features routing,pipelines --lib --locked --offline --no-deps -- -D warnings
cargo check -p aw-cli --bin aw --locked --offline
cargo check -p aw-cli --bin aw --no-default-features --features minimal --locked --offline
```

Three strict cuts are warning-free. Minimal retains existing
`configured_agent_options` / `local_provider_account` unused-function warnings.
All ten Rust paths pass edition-2021 rustfmt with `skip_children=true`; tracked
scoped whitespace and direct migration whitespace pass. Independent core/Store/
archive/replica/fixture review found no blocker.

**Initial failure:** the root integration script stopped at test compilation
because its new Session-count assertion used nonexistent `SessionStore::sessions`.
It now uses the existing `list` API. The corrected full ContextFlow run and the
subsequent native/CLI checks pass; no production correction was needed, and no
runtime test failed in this checkpoint. All six owned durable jobs completed;
full output, including the failed compile, was inspected and ACKed. Prior JSONL/
child-wrapper and dependency graph tests remain retained evidence, not newly
rerun or included in this total. No manifest/lockfile/dependency change. Pinned
Rust 1.98.1 and broad workspace/platform/performance qualification remain open.

**Checkpoint:** eighteen owned paths, all unstaged: core `src/context_program.rs`,
`src/lib.rs`; Store `src/context/mod.rs`, `src/context/apply.rs`, `src/lib.rs`,
`src/archive.rs`, `src/types.rs`, `src/workspace_replica.rs`,
`tests/context_flow.rs`, `tests/resources.rs`; new
`migrations/070_prompt_context_prefixes.sql`; seven existing plan/handoff docs.
Seventeen tracked modifications and one untracked migration; scoped index empty.
Product 0.15.0 / Store schema70; archive v4 and replica v5 only when actual prefix
evidence requires them. JSONL v1 and shared Control/MCP methods remain unchanged.
No second commit, push, tag, release, publication, deployment, history rewrite or
new worktree. UX/staging, unrelated work and frozen physical Sandbox preserved.

**Next:** checked native Context-role registration, original snapshot preparation
and live replacement through the existing registry/resolver and adopted Agent
driver. The current program remains fixed host configuration. Retain exact
unchanged component dependencies, fixed host ordering, original CAS/replay/
admission and current-authority owners; do not infer executable implementations
from arbitrary component fields or add a parallel registry.

Broader source selection, arbitrary text edits/ranges, paid compression, later
authority-segment semantics, concrete State values/CAS/migration, original
Strategy/Toolset composition, independent guardian/delegated selection, admitted
old/new overlap, generalized continuation/state/checkpoint retirement, remaining
public facets and full HP-1–3/V1–V7 remain open.

### Signed Context prefixes and checked native Context selection — 2026-11-29

**Committed at turn entry:**
`1a6063bfa57fb7ba786e6b29b0c893e471ce9d0c`
(`feat(context): preserve exact native context prefixes`), exact parent
`51ce053729da8b50e1f6f09a9dd0e90f88f7df95`; author time
**2026-11-29 21:44:56 +08:00**. Exactly eighteen owned paths, expected parent and
SSH signature verified before atomic publication. Only owned real-index entries
were updated; unrelated staging stayed opaque. Existing `main` is 11 ahead / 0
behind locally recorded `origin/main` at
`f33c8c29219836ad76092e8ccc7b71d10bfed8f7`. No fetch/push or freshness claim.

**Delivered after commit, uncommitted:**

- `ContextProgramKey<P>`, descriptor, registry and reader reuse the original
  `NativeDefinition`, `StagedRegistry` and ExtensionRegistry publication root.
  Exact native registration identity, namespace/ID, stable implementation token,
  positive contract version and local revision remain separate from grants.
  Registration invokes no program. Root poison/CAS, coherent snapshot lookup,
  foreign/aborted-key refusal and conservative Arc/Weak/reader/snapshot withdrawal
  follow the existing definition owners.
- `ExtensionRegistration::context` and snapshot Context lookups compose atomically
  with existing families. `SnapshotResolver::context` checks the declared role,
  complete native identity, contract and implementation revision. Every declared
  Context must resolve; caught failures poison checked construction. The selected
  program comes from the existing definition's Context root, never arbitrary
  portable metadata or fields of the trusted native bundle.
- `PreparedHarness` and queued `NativeHarnessPreparation` retain that exact
  selection and custody. Legacy `FrozenComponents::new` fixed attestation remains
  supported but cannot supply a changed Context implementation.
- Original Agent installation stages selected Context through
  `FrozenHarnessInstallation::with_context_program` before the existing binding
  commit. Managed selection takes precedence over the builder's fixed fallback.
  Dropped preparation is inert; unchanged replacement clones original selection.
  Full capture, pre-callback bounds, current source/model/audience authority,
  projection, journal admission and immutable ContextFlow evidence stay original.
  Fresh Agent identities retain fixed host configuration only.
- Host activation permits changed selected Context roots and selected Hook bindings
  with exact checked preparation. Strategy/route/toolset remain unchanged. Every
  exact ComponentRef shared by both definitions retains its entire dependency list,
  including unchanged Hooks/Contexts; remaining bindings stay exact. Unchanged
  Context and Hook selections retain actual installed handles and custody.
- The original adopted driver's unchanged fast path now compares Context-root
  equality, covering root switches within identical component sets. Existing
  trusted resolution remains outside admission; current authority, quiescence,
  expected-binding CAS, replay and dropped installation remain original.
  Self-MCP active-Turn refusal stays before resolution/enqueue and never waits on
  its own Turn. Old execution captures and the existing outer retirement guard
  retain Context custody until after admission locks. Conservative initial-bundle
  retention remains; full historical native retirement is not claimed.

**Focused tests — Rust/Cargo 1.95.0, locked/offline:**

| Boundary | Command/filter | Result |
|---|---|---|
| Exact native Context registration/publication/withdrawal | `cargo test -p aw-agent-core --no-default-features --lib --locked --offline context_registry::tests:: -- --test-threads=1` | 1 passed |
| Staged Context selection, unchanged allocation and lifetime custody | Same core command, `agent::native_context_tests::` | 1 passed |
| Existing bounded native Context projection | Same core command, `context_program::tests::` | 5 passed |
| Original capture/admission forwarding | Same core command, `journal::context_capture_tests::` | 4 passed |
| Original ContextFlow authority, prefix/readback and rollback | `cargo test -p aw-store --features routing,pipelines --test context_flow --locked --offline -- --test-threads=1` | 32 passed; 25.97s |
| Checked frozen native composition | `cargo test -p aw-host --no-default-features --features harness,service --test harness --test harness_admission --locked --offline -- --test-threads=1` | Composition 1 passed; 0.01s; admission initially failed as recorded below |
| Original native Context/Hook replacement and exact recovery | `cargo test -p aw-host --no-default-features --features harness,service --test harness_admission --locked --offline frozen_native_activation_drives_original_turns_and_recovers_exact_provenance -- --exact --test-threads=1` | Corrected admission 1 passed; 1.10s |
| Configured driver, shared Control, attached Rust and MCP | `cargo test -p aw-cli --no-default-features --features mcp-server,client --lib --locked --offline agent_lifecycle::driver_tests::original_root_driver_coalesces_wakes_and_detaches_without_cancelling_work -- --exact --test-threads=1` | Corrected driver 1 passed; 4.50s |

**46 distinct tests pass.** Runtime durations exclude Cargo build/lock waits.
No duplicate feature rerun is counted.

The native fixture verifies Context execution before original fixed-host and selected
Prompt Hooks, an actual R2 15-byte pending-artifact prefix supplied to the provider,
full artifact text absent from the supplied context, immutable Store order/prefix
evidence (`[15]`) and original pending consumption. Existing stale CAS, operation
key collision, R1/R2, empty Hook suffix, rollback, replay, exact restart and current
provider revocation remain. Both unchanged Context and unchanged selected Hook
dependency drift refuse.

The driver fixture declares distinct logical Context roots in an identical component
set; changing only the selected root/instructions calls the resolver. Subsequent R2
execution uses the original Agent. Existing attached Rust/MCP activation, resolver
race, missing/wrong preparation, historical replay, joined shutdown and bounded
self-MCP refusals during parked Hook and active provider work remain green.

Strict checks passed warning-free:

```sh
cargo clippy -p aw-agent-core --no-default-features --lib --locked --offline --no-deps -- -D warnings
cargo clippy -p aw-agent-core --no-default-features --features routing,planner,reviewer --lib --locked --offline --no-deps -- -D warnings
RUSTFLAGS='-D warnings' cargo check -p aw-host --no-default-features --features harness
RUSTFLAGS='-D warnings' cargo check -p aw-host --no-default-features --features service
RUSTFLAGS='-D warnings' cargo check -p aw-host --no-default-features --features harness,service
```

The three host strict commands above did not use `--locked`, `--offline` or
`--lib`; their actual invocations are recorded, and manifests/lockfile are unchanged.

Build cuts passed:

```sh
cargo check -p aw-cli --bin aw --locked --offline
cargo check -p aw-cli --bin aw --no-default-features --features minimal --locked --offline
cargo check -p aw-agent-kernel --no-default-features --features alloc --locked --offline
```

Minimal retains only the known `configured_agent_options` /
`local_provider_account` unused-function warnings. Normal dependency graphs were
checked with `cargo tree -p <package> --no-default-features --features <features>
-e normal --prefix none --format '{p}' --locked --offline`, comparing exact package
names: host+harness and CLI+minimal exclude aw-store/rusqlite/libsqlite3-sys;
kernel+alloc additionally excludes tokio/aw-agent-core. An initial substring guard
misidentified `aw-store-jsonl` as `aw-store`; exact-name comparison passes. No
dependency or manifest correction was required.

**Initial fixture failures, both corrected without production changes:**

1. Native admission checked ephemeral pending injection in `Turn.context_messages`.
   Provider prefix assertions had passed; that field represents retained conversation
   context. The corrected assertion checks original immutable Store projection
   evidence and pending consumption.
2. Driver setup declared two revisions of the same logical Context component in one
   graph. Original graph validation correctly refused it. R2 now uses a distinct
   logical ID (`alternative`), preserving the intended same-graph root-switch test.

All eight owned durable jobs completed; complete stdout/stderr, including both
failed fixture runs, were inspected and ACKed. Independent core/host/driver/test
review found no blocker. Eleven Rust files pass edition-2021 rustfmt with
`skip_children=true`; tracked scoped whitespace and direct new-file checks pass.
Prior archive/replica/JSONL/controller qualification remains retained evidence,
not newly rerun or counted here. Pinned Rust 1.98.1, broader workspace/platform
and performance qualification remain open.

**Checkpoint:** eighteen owned paths, all unstaged:
core `src/context_registry.rs` (new), `src/extension_registry.rs`, `src/lib.rs`,
`src/agent.rs`, `src/harness.rs`; host `src/harness.rs`,
`src/service/harnesses.rs`, `tests/harness.rs`, `tests/harness_admission.rs`;
root `src/agent_lifecycle/driver.rs`, `src/agent_lifecycle/driver_tests.rs`;
seven existing plan/handoff docs. Seventeen tracked modifications, one untracked
Rust file; scoped index empty. Product 0.15.0 / Store schema70 / existing conditional
archive v4 and replica v5 / JSONL v1 remain. No Store, wire, manifest, lockfile or
dependency change. No second commit, push, tag, release, publication, deployment,
history rewrite or new worktree. UX/staging, unrelated work and frozen physical
Sandbox preserved.

**Next:** select a concrete original State value consumer/owner, then implement its
declared native value, expected-sequence CAS and recovery boundary. Read DL-200's
State contract before choosing storage or scope. Keep `NativeStateKey<Owner>`
declaration/owner handles distinct from future `StateKey<Value>` and
`StateSnapshot<Value>`; metadata equality does not prove safe concurrent writers,
durable value semantics, projection authority or migration.

Broader source selection, arbitrary text edits/ranges, paid compression, later
authority-segment semantics, State migration, original Strategy/Toolset composition,
independent guardian/delegated selection, admitted old/new overlap, generalized
continuation/state/checkpoint retirement, remaining public facets and full
HP-1–3/V1–V7 remain open.


### Signed native Context selection and admitted later-segment retention — 2026-11-29

**Committed at turn entry:**
`ba2caacaf780c252dd297707d017601aacafbe85`
(`feat(harness): activate checked native context selections`), exact parent
`1a6063bfa57fb7ba786e6b29b0c893e471ce9d0c`; author time
**2026-11-29 22:56:45 +08:00**. Exactly eighteen owned paths; SSH signature,
expected parent and path scope verified before atomic publication. Only owned
real-index entries were updated. Existing `main` is 12 ahead / 0 behind locally
recorded `origin/main` at `f33c8c29219836ad76092e8ccc7b71d10bfed8f7`.
No fetch or push; unrelated staging remained opaque.

**State investigation and chosen boundary:** no production mutable extension State
consumer was found. NativeStateKey retains an application owner Arc; native
Context/instructions and production ProcessHook expose no State value port.
Agent/configuration/history/presentation settings and handler ACK cursors remain
separate owners. Follow the existing State checkpoint: leave value/CAS/recovery
open until one real consumer and its authority contract are selected. A future
AW-local value owner must retain original SessionStore/Agent/current-authority and
writer fences, including captured StoreScope restore generation; connection()
alone does not invalidate retained handles after restoring the same Store object.
No generic State CRUD, test-counter owner or migration was added.

**Delivered after commit, uncommitted:**

- Original Agent keeps the initial selected ContextBlocks locally through its
  active Turn. Later provider-identity rebuilds preserve exact attachment wrappers,
  Message IDs, order, repeated occurrences and prefix bytes, including empty.
  They neither reread pending attachments nor rerun ContextProgram. Original public
  conversation/current Turn messages, current-identity Prompt Hooks, budgets and
  pre/post source/segment checks remain. Public Turn and journal APIs are unchanged.
- Store's private Pending/Admitted scope keeps full pending-source/account checks
  for original admission, explicit pending preparation and auxiliary projection.
  Active journal/model/segment gates and same-Turn Control authorize the selected
  prompt closure after proving exact active Run, Session, branch, prompt head and
  running status. Original history/materialized/source/release/account/review gates
  remain current. Unadmitted pending retains original target CAS without consumption
  or rebase. Control preflight before durable admission retains Pending behavior.
- Actual Control-only execution exposed a separate active harness-constraint lookup
  that required Submit. On its existing append/shared-Submit Denied result only,
  that read-only active-Run lookup now reuses current Session-and-Agent Control
  execution_access_in. Other errors propagate. Exact running-Run ownership,
  retained constraint/candidate/native pin and subsequent exact segment gates stay
  original. Initial admission still requires its original Submit/append authority.
- Frozen managed provider-identity changes remain refused. No new runtime owner,
  journal, ledger, schema, wire method or dependency was introduced.

**Focused tests — Rust/Cargo 1.95.0, locked/offline:**

| Boundary | Exact command/filter | Result |
|---|---|---|
| Real participant/provider transitions and current revocation | `cargo test -p aw-cli --no-default-features --features mcp-server,client --lib --locked --offline actor_owner::tests::participant_control_ -- --test-threads=1` | 4 passed; 3.99s |
| Original ContextFlow admission, source/account authority and immutable evidence | `cargo test -p aw-store --features routing,pipelines --test context_flow --locked --offline -- --test-threads=1` | 32 passed; 28.61s |
| Existing native auxiliary custody and pending projection | `cargo test -p aw-store --features routing,pipelines --lib --locked --offline auxiliary::tests::native_auxiliary_retains_original_target_source_and_factual_settlement -- --exact --test-threads=1` | 1 passed; 1.31s |
| Original native activation, frozen selection and restart | `cargo test -p aw-host --no-default-features --features harness,service --test harness_admission --locked --offline frozen_native_activation_drives_original_turns_and_recovers_exact_provenance -- --exact --test-threads=1` | 1 passed; final rerun 1.05s |

**38 distinct tests pass**, excluding repeated diagnostic/qualification runs.
The final participant run includes selected-source revocation after accepted Steer;
its earlier pass before removal of the unintended Submit gate is not evidence for
that refusal boundary. Runtime durations exclude Cargo build/lock waits.

The actual Alice → Bob → Carol fixture projects initial `[A, B, A, C]` as
`[C, A, A]`, discards B and preserves occurrence prefixes `[5, 6, 7]` across all
four provider calls. Exact Context wrapper bytes and Message IDs match; the program
runs once. Bob's separate pending attachment is absent from every provider request
and remains pending after settlement. Original ContextFlow readback retains exact
order/repeats/prefix metadata. Source and Control revocation retain paid Alice facts
while fencing subsequent effects. Live participants have Control without Submit or
legacy append; temporary append is confined to pending setup and final inspection.

Final validation commands:

```sh
cargo clippy -p aw-agent-core --no-default-features --lib --locked --offline --no-deps -- -D warnings
cargo clippy -p aw-agent-core --no-default-features --features routing,planner,reviewer --lib --locked --offline --no-deps -- -D warnings
cargo clippy -p aw-store --lib --no-default-features --features routing,pipelines --locked --offline -- -D warnings
cargo check -p aw-cli --bin aw --locked --offline
cargo check -p aw-cli --bin aw --no-default-features --features minimal --locked --offline
```

The strict Clippy cuts are warning-free. Default CLI passes warning-free; minimal
retains only the two known unused-function warnings for configured_agent_options
and local_provider_account. Minimal core cargo check also passed. Final native
harness and both CLI checks were rerun after the active-Run Control correction.
All six Rust paths pass exact-file edition-2021 formatting with skip_children=true;
scoped whitespace passes. All owned durable job stdout/stderr, including failures,
were fully inspected and ACKed. No owned jobs remain running.

**Concrete corrections during validation:**

1. A broad active-Run pending exclusion was rejected during review: auxiliary and
   explicit pending projections still need current destination-account checks.
   Private explicit scopes replaced it before final qualification.
2. A mechanical scope-argument placement mistake produced two compiler errors;
   Pending was moved to validate_context_as and the original execution::read
   signature restored. Final source compiles and all affected checks pass.
3. The fixture attempted public pending inspection without that API's append
   permission. Inspection now occurs only after completed execution with a temporary
   grant immediately restored to read-only; live Control authority was not widened.
4. The unchanged preflight scenario exposed that read-only Control preparation may
   precede a durable Run. Pending scope preserves that existing behavior; actual
   active Control still requires the exact admitted prompt.
5. The happy path then exposed the Submit-only active harness lookup described
   above. The diagnostic awaited the actual original task rather than hiding its
   failure behind a timeout. The expected superseded Alice Tool denial is separate
   from that authorization failure. All four participant tests pass after the fix.

**Checkpoint:** thirteen tracked owned paths, all unstaged, scoped index empty:
core `src/agent.rs`; Store `src/context/mod.rs`, `src/journal.rs`,
`src/actor_authority_steer.rs`, `src/session_participation.rs`;
root `src/actor_owner.rs` tests; seven existing plan/handoff docs.
Product 0.15.0 / Store schema70 / existing conditional archive v4 and replica v5 /
JSONL v1 remain. No manifest/lockfile/dependency change. No second commit, push, tag,
release, publication, deployment, history rewrite or new worktree. UX/staging,
unrelated work and the frozen physical Sandbox remain preserved.

**Next:** inspect original execution Strategy/Toolset composition under HP-2E and
choose one concrete native consumer through original Agent/pipeline/controller and
ToolRegistry/ToolBindingAuthority owners. aw_policy::Strategy is not execution
Strategy. Keep current native custody, exact unchanged dependencies and original
CAS/replay/admission; self-MCP cannot wait on its own active Turn.

Broader source selection, arbitrary edits/ranges, paid compression, new mid-Turn
Context admission, interrupted-Turn replay, State values/CAS/migration, independent
auxiliary selection, admitted old/new overlap, generalized continuation/state
retirement and full HP-1–3/V1–V7 remain open. Pinned Rust 1.98.1 and broader workspace,
platform/performance qualification remain untested. Prior dependency and
archive/replica/JSONL checks are retained evidence, not newly rerun here.

### Signed admitted Context retention and native loop Strategy — 2026-11-29

**Committed at turn entry:**
`bfcb44277c048c33077f0996fe457eb2cdfead7d`
(`fix(context): retain admitted selection across authority segments`), exact parent
`ba2caacaf780c252dd297707d017601aacafbe85`; author time
**2026-11-29 23:34:26 +08:00**. Exactly thirteen owned paths; SSH signature,
expected parent and path scope verified before atomic publication. Only owned
real-index entries were updated. Existing `main` is **13 ahead / 0 behind** locally
recorded `origin/main` at `f33c8c29219836ad76092e8ccc7b71d10bfed8f7`.
No fetch or push; unrelated staging remained opaque. The previous 38-test Context
retention checkpoint is committed, not repeated or included in this turn's count.

**Chosen executable boundary:** native selection of the original loop's scheduling
snapshot. Existing ToolParallelism already governs bounded read waves and eligible
shell concurrency. It is a concrete execution choice under the existing Agent and
TurnMachine. HarnessLimits continues owning round/call budgets. Pipeline/controller
Strategy needs its own existing executor integration and remains open; the policy
type aw_policy::Strategy is unrelated.

**Delivered after commit, uncommitted:**

- Concrete immutable LoopStrategy plus exact key/descriptor/registry/reader compose
  through original NativeDefinition, StagedRegistry and ExtensionRegistry publication.
  Stable implementation revision, contract and private registration identity stay
  distinct. Registration is inert; foreign/abandoned keys and stale publication
  refuse. Existing Arc/Weak/reader/snapshot custody fences withdrawal.
- SnapshotResolver::loop_strategy resolves every declared Strategy and retains the
  selected root's native allocation. Errors are sticky even when caught by the host
  callback. Trusted legacy fixed bundles remain supported but cannot supply changed
  Strategy using metadata alone.
- FrozenHarnessInstallation stages all original ToolPolicyLifecycle validation
  before durable binding CAS. Rejected/dropped preparation leaves policy and apply
  listeners unchanged. Installation uses the original non-failing local publication.
  An unchanged selected Strategy keeps its original Arc/custody and is not applied
  again; exact reference dependencies remain equal even if new preparation offers
  equal metadata with a different allocation.
- Changed selected Strategy/Context/Hooks activate on the original Agent through
  the existing native/shared Control/attached Rust/MCP path. Route and Toolset remain
  exact. The adopted driver's shortcut now compares Strategy roots, including an
  identical-component-graph root switch. Replay, current authority, quiescence and
  self-MCP busy refusal remain original; no new dispatcher or execution ledger.
- Captured and retiring native custody includes Strategy. Fresh execution drops
  managed Strategy handles/pin/custody while retaining the existing current
  ToolPolicy resource snapshot and shared host lifecycles; it does not reset to
  pre-adoption scheduling. Original Context fixed-fallback semantics are unchanged.

**Focused tests — Rust/Cargo 1.95.0, locked/offline:**

| Boundary | Exact command/filter | Result |
|---|---|---|
| Exact registry publication and native withdrawal | `cargo test -p aw-agent-core --no-default-features --lib --locked --offline loop_strategy_registry::tests -- --test-threads=1` | 1 passed |
| Existing atomic ExtensionRegistry composition | Same command with `extension_registry::tests` | 1 passed |
| Actual original Tool execution and current grant fences | `cargo test -p aw-agent-core --test parallel_read_waves --no-default-features --locked --offline` | 22 passed; 0.04s |
| Coherent native preparation and original activation/restart | `cargo test -p aw-host --no-default-features --features harness,service --test harness --test harness_admission --locked --offline -- --test-threads=1` | 2 passed; 0.01s / 1.33s |
| Original adopted driver, attached Rust, MCP, replay and joined shutdown | `cargo test -p aw-cli --no-default-features --features mcp-server,client --lib --locked --offline agent_lifecycle::driver_tests::original_root_driver_coalesces_wakes_and_detaches_without_cancelling_work -- --exact --test-threads=1` | 1 passed; 4.82s |

**27 distinct tests pass**, excluding the corrected fixture run. Runtime durations
exclude Cargo build/lock waits. The new same-Agent execution scenario proves serial
maximum activity one, then two concurrent reads with a two-party barrier. Both
intents precede effects; receipts remain in proposal order. Original authority
snapshot remains current across Strategy selection, then original revocation denies
the complete next batch before intents/effects. Rejected and dropped preparations
retain the old pin/policy/lifecycle publications.

Host scenarios prove exact checked identity, wrong/missing/foreign/sticky-error
refusal, unchanged Strategy dependencies, lifecycle rejection before CAS, accepted
R2, replay without apply, empty selected Hooks retaining R2, rollback and exact
restart. Original ToolBindingAuthority and grants are unchanged. The driver adds
a Strategy-only root switch under the same component graph before its existing
MCP native R2 activation, stale/replay, active-Turn refusal and shutdown evidence.

Strict and feature checks:

```sh
cargo clippy -p aw-agent-core --no-default-features --lib --locked --offline --no-deps -- -D warnings
cargo clippy -p aw-agent-core --no-default-features --features routing,planner,reviewer --lib --locked --offline --no-deps -- -D warnings
RUSTFLAGS='-D warnings' cargo check -p aw-host --no-default-features --features harness --lib --locked --offline
RUSTFLAGS='-D warnings' cargo check -p aw-host --no-default-features --features service --lib --locked --offline
RUSTFLAGS='-D warnings' cargo check -p aw-host --no-default-features --features harness,service --lib --locked --offline
cargo check -p aw-cli --bin aw --locked --offline
cargo check -p aw-cli --bin aw --no-default-features --features minimal --locked --offline
cargo check -p aw-agent-kernel --no-default-features --features alloc --locked --offline
```

All five strict core/host cuts pass warning-free. Default CLI and kernel alloc
pass; minimal retains only its known configured_agent_options and
local_provider_account unused-function warnings. Normal dependency graphs use
`cargo tree -p <package> --no-default-features --features <features> -e normal
--prefix none --format '{p}' --locked --offline`, comparing exact package names.
Host+harness (94 packages) and CLI+minimal (249) exclude aw-store/rusqlite/
libsqlite3-sys; kernel+alloc (1) additionally excludes tokio/aw-agent-core.
No Store/schema/wire, manifest, lockfile or dependency change was needed.

**Validation corrections and job custody:**

1. Driver execution passed its added Strategy switch, then its final stopped-driver
   assertion expected old binding 5 instead of actual 6. Only that fixture expectation
   was corrected; the full scenario and all subsequent checks pass.
2. The first read-wave job exhausted an accidentally short 60-second budget after
   Cargo lock waiting and compilation began. It produced no compiler/test failure;
   the identical command passed with a 600-second budget.

Entry commit job `36c90e6e-e089-4e5e-9f89-5a60ef7c2148`; core qualification
`4e8f13ab-e7ba-41a9-91f5-10bca4d0c7ef`; timed-out wave
`ce2c5216-0400-4d96-9365-7a574f77bf63` and passing wave
`43e7c078-b43a-4d1d-ab58-f8f5fdee4b6e`; host
`91db3af0-87cf-4201-a5bc-fa6a79872739`; initial failed driver run
`bb1a11f4-2048-45d3-a737-c4ceeeb1ae3c`; final driver/features
`30526180-3b04-4de4-95ce-6dc1953f58bb`; dependency/kernel
`21b8ab93-dd28-49bd-9bdc-016f10054f01`: complete owned stdout/stderr was
inspected and ACKed, including failures. No owned jobs remain running.
Other clients' job metadata remains unrelated and their outputs were not inspected.
Independent core/host/driver/fixture reviews found no blocker.

**Checkpoint:** nineteen owned paths, all unstaged: twelve Rust and seven existing
plan/handoff docs. Eighteen tracked modifications plus new
`crates/aw-agent-core/src/loop_strategy_registry.rs`; scoped index empty.
Rust scope: core `src/{agent,harness,extension_registry,lib,loop_strategy_registry}.rs`
and `tests/parallel_read_waves.rs`; host `src/harness.rs`,
`src/service/harnesses.rs`, `tests/{harness,harness_admission}.rs`;
root `src/agent_lifecycle/{driver,driver_tests}.rs`. All twelve Rust roots pass
edition-2021 rustfmt with skip_children=true; scoped whitespace passes.
Product 0.15.0 / Store70 / existing conditional archive v4 and replica v5 / JSONL v1
remain. No second commit, push, tag, release, publication, deployment, history
rewrite or new worktree. UX/staging, unrelated work and frozen physical Sandbox
remain preserved.

**Next:** implement a bounded checked native Toolset selection over the original
ToolRegistry. Preserve cached specs, exact per-registration identity and original
authority proof; do not capture actor-specific grants or add ToolLoadout/another
Toolset registry. Model-declared Tools and currently callable Tools are distinct.
Provider-proposed undeclared names must refuse before Hooks/intents/effects.
Original effect/Envelope/grant checks remain current. Omission from model visibility
is not revocation or retirement; same-name replacement and frozen-registration
mutation remain refused. Selection capture must invoke no Tool callbacks and must
not use register_host_tool's auto-grant path. Re-read DL-200's ToolsetSpec and the
actual original owners before implementation.

Pipeline/controller Strategy, broader Context/source selection and new mid-Turn
admission, interrupted-Turn replay, concrete State value/CAS/recovery/migration,
independent auxiliary selection, admitted old/new overlap, generalized
continuation/state retirement and full HP-1–3/V1–V7 remain open. Rust 1.98.1 and
broader workspace/platform/performance qualification remain untested. Prior
ContextFlow/Store/archive/replica/JSONL checks remain retained evidence, not newly
rerun or counted here.

### Signed native loop Strategy and checked Toolset selection — 2026-11-30

**Committed at turn entry:**
`8e8afc447f08fca3fd04a7fe2d8cd37d2e1a7637`
(`feat(harness): activate native loop scheduling strategies`), exact parent
`bfcb44277c048c33077f0996fe457eb2cdfead7d`; author time
**2026-11-30 00:03:31 +08:00**. Exactly nineteen owned paths; SSH signature,
expected parent and path scope verified before atomic publication. Only owned
real-index entries were updated. Existing `main` is **14 ahead / 0 behind** locally
recorded `origin/main` at `f33c8c29219836ad76092e8ccc7b71d10bfed8f7`.
No fetch or push; unrelated staging remained opaque. Prior 27-test Strategy
qualification is committed; it is not added again to this turn's count.

**Delivered after commit, uncommitted:**

- Original ToolBindingAuthority captures at most 32 cached Tool registrations in
  canonical name order as ToolSelection. Empty is explicit; duplicate/unknown names
  refuse. A private registration nonce distinguishes equal-looking replacements
  even when name, revision, schema and native Tool allocation match. Selection holds
  cached entries and weak original authority proof without actor grants or
  availability. Capture, specs and revalidation invoke no Tool callbacks.
- SnapshotResolver::toolset maps an exact declared Toolset reference to that capture.
  All declared Toolsets must resolve. Wrong role, expired owner and conflicting
  allocations for one reference refuse; caught errors remain sticky. Ref namespace,
  ID, contract and stable revision remain explicitly trusted host attestation.
  No parallel catalog, fictional ExtensionRegistry key or ToolLoadout is added.
  The current DL-200 section is Typed ToolRegistry, runtime ctx.tools; there is no
  separate concrete ToolsetSpec DTO in the actual specification.
- FrozenHarnessInstallation::with_toolset validates original Agent authority and
  exact local/current registrations before Store binding CAS. Rejection/drop is
  inert. Unchanged selection retains its actual Arc/custody and full reference
  dependencies. Original capture and out-of-lock retention include Toolset. Fresh
  execution drops managed Toolset; exact restart recaptures from the restored
  Agent's actual owner instead of reusing old equal-looking authority evidence.
- Provider declaration intersects selected registrations with current availability,
  grant and Envelope checks. Selection filtering happens before availability
  callbacks. Before Tool validation or ToolCall Hooks, a provider batch containing
  any undeclared name enters the original complete no-effect denial/receipt path.
  Every original proposal remains paired; original Tool intents/effects never start.
  Original runtime callable authority, ToolRegistry, argument revision, cancellation,
  journal and TurnMachine remain owners. Omission neither revokes nor retires Tools.
- Native/shared Control/attached Rust/MCP activation permits changed Toolset roots.
  The driver's unchanged-composition shortcut compares Toolset roots, including
  same-component-graph switches. Route remains fixed; fixed host Hooks,
  CAS/replay/quiescence, current authority and self-MCP busy refusal stay original.
- The sole manifest addition is existing workspace serde_json as an aw-host
  dev-dependency. This lets the real typed Tool fixture compile under harness/service
  without enabling source-effects. No new package/version, lockfile, normal
  dependency graph, Store/schema or wire change.

**Focused tests — Rust/Cargo 1.95.0, locked/offline:**

| Boundary | Exact command/filter | Result |
|---|---|---|
| Original binding/current-authority plus exact selection proof | `cargo test -p aw-agent-core --no-default-features --lib --locked --offline tool::binding_authority_tests -- --test-threads=1` | 7 passed |
| Allowed argument narrowing through original host policy and journal | `cargo test -p aw-agent-core --no-default-features --test typed_hook_pipeline --locked --offline host_authorized_narrowing_is_journaled_before_real_effect -- --test-threads=1` | 1 passed |
| Default argument-transform refusal with factual receipt | Same command with `changed_arguments_denied_by_default_with_factual_no_effect_receipt` | 1 passed |
| Original Tool scheduling, declaration and effect custody | `cargo test -p aw-agent-core --test parallel_read_waves --no-default-features --locked --offline` | 23 passed |
| Checked composition and native activation/restart | `cargo test -p aw-host --no-default-features --features harness,service --test harness --test harness_admission --locked --offline -- --test-threads=1` | 2 passed; 0.01s / 1.07s |
| Original driver with attached Rust/MCP and joined shutdown | `cargo test -p aw-cli --no-default-features --features mcp-server,client --lib --locked --offline agent_lifecycle::driver_tests::original_root_driver_coalesces_wakes_and_detaches_without_cancelling_work -- --exact --test-threads=1` | 1 passed; 4.59s |
| Participant/provider authority and admitted Context regressions | Same CLI command with `actor_owner::tests::participant_control_`, without `--exact` | 4 passed; 4.00s |

**39 distinct tests pass.** The new execution case selects A but receives A then
otherwise-granted B from the provider. The complete batch is denied before either
Tool's validation, Hooks, intents or effects. Both grants remain current. A later
native selection of B advertises and executes B through original journal custody.
Ordinary B revocation leaves registration/selectability intact but makes provider
declarations empty and denies subsequent effects. Preparation counters remain
unchanged across cached capture, inspection, revalidation and staging.

The original host fixture registers a real ungranted probe: nonempty R1→empty R2
does not grant it or invoke Tool methods. Foreign empty selection refuses before
CAS. Every unchanged dependency remains exact. Rollback/replay retain owner/grants;
restart refuses old-owner evidence despite equal schemas and a still-live old
ToolBindingAuthority, then succeeds with a fresh capture from the restored Agent's
actual owner.
The driver adds a Toolset-only root switch before its existing R2 MCP activation;
final binding is 7 and resolver calls are 9, preserving stale/replay/busy/shutdown.

Strict and feature checks:

```sh
cargo clippy -p aw-agent-core --no-default-features --lib --locked --offline --no-deps -- -D warnings
cargo clippy -p aw-agent-core --no-default-features --features routing,planner,reviewer --lib --locked --offline --no-deps -- -D warnings
RUSTFLAGS='-D warnings' cargo check -p aw-host --no-default-features --features harness --lib --locked --offline
RUSTFLAGS='-D warnings' cargo check -p aw-host --no-default-features --features service --lib --locked --offline
RUSTFLAGS='-D warnings' cargo check -p aw-host --no-default-features --features harness,service --lib --locked --offline
cargo check -p aw-cli --bin aw --locked --offline
cargo check -p aw-cli --bin aw --no-default-features --features minimal --locked --offline
cargo check -p aw-agent-kernel --no-default-features --features alloc --locked --offline
```

All five strict core/host cuts pass warning-free. Default CLI and kernel alloc pass.
Minimal retains only configured_agent_options/local_provider_account known warnings.
Exact normal dependency names were checked again after the test-only manifest
addition with `cargo tree -p <package> --no-default-features --features <features>
-e normal --prefix none --format '{p}' --locked --offline`: host+harness (94)
and CLI+minimal (249) exclude aw-store/rusqlite/libsqlite3-sys; kernel+alloc (1)
also excludes tokio/aw-agent-core. Cargo.lock is unchanged. Eleven Rust files pass
edition-2021 rustfmt with skip_children=true; scoped whitespace passes.

**Validation correction:** the first host fixture run failed compilation before
tests because serde_json was optional under harness/service, so the typed Tool
probe could not name its public Value parameter. The existing workspace package
was added as a dev-dependency, preserving the real probe and production feature
boundaries. The unchanged test logic then passed. No runtime test or production
behavior correction was required this turn.

All owned job stdout/stderr was fully inspected and ACKed:
entry commit `5e13ce73-c649-451f-b277-8da74b3ffaef`;
core/strict `79ff75c2-25a7-4704-ae4b-f69234914e34`;
typed Hooks `31351e27-cfd0-4eb5-886f-29df3fbb81de`;
waves `5dda5a2b-f0ba-4cc7-baf3-c065949a8c2d`;
initial host compile `790d700c-b235-45d0-84e2-d2fd21b90d47`;
passing host `d3a23ab8-b8c5-4e0c-aaff-bcbe5809ef7b`;
driver/features `bff1f802-9490-4369-a08f-0b7e2f1f324d`;
participant `0160a62f-2c06-47bc-97c6-6764ffa08351`;
dependency/kernel `bd7769c3-3eef-4884-a680-2ee19a203e8f`.
No owned jobs remain running or unacknowledged. Independent production, execution
and host fixture reviews found no blocker.

**Checkpoint:** nineteen tracked owned paths, all unstaged, scoped index empty:
eleven Rust, aw-host/Cargo.toml and seven existing plan/handoff docs. Rust scope:
core `src/{tool,agent,harness,lib}.rs`, `tests/parallel_read_waves.rs`;
host `src/harness.rs`, `src/service/harnesses.rs`,
`tests/{harness,harness_admission}.rs`;
root `src/agent_lifecycle/{driver,driver_tests}.rs`.
No new files. Product 0.15.0 / Store70 / existing conditional archive v4 and replica
v5 / JSONL v1 remain. No second commit, push, tag, release, publication, deployment,
history rewrite or new worktree. UX/staging, unrelated work and frozen physical
Sandbox remain preserved.

**Next bounded executable boundary:** select an already-authorized model on the same
original account/provider using existing ProviderAccounts/ProviderSelection.
`accounts.rs` already checks current actor/account/model permission and retains
payer, credential custody/version, executor and provider. Add original-pool identity
proof; require the same account registration, actor, payer, custody/version,
executor, grant revision and provider allocation, allowing only model to differ.
Do not call Agent::set_model: its personal-account branch inserts allowed_models
and republishes the account, creating permission and invalidating leases. Its
delegated branch only selects existing permission; neither replaces inert staging.

Update the original Agent effective default identity/prompt selection and the
adopted driver's per-Turn selection together. The driver currently retains startup
selection. Preserve `control.rs` legacy Input identity equality and participant
Inputs' captured authority-segment identity; never retarget queued participant
evidence. Original Store queue quiescence rejects Claimed/Accepted custody and
harness activation blocks admitted/started/unknown routing and selected unconsumed
receipts. Original RoutingExecutor/RoutingJournal and routing_runtime target
fingerprints/current account/source checks retain paid decision and settlement.
No ModelPool type exists in current source; awnet RouteSelection is unrelated.

Qualify two pre-authorized models on one account with actual request/journal model
identity, foreign pool/unauthorized model/current revocation refusal, inert
preparation, CAS/replay/rollback/restart and original driver/self-MCP behavior.
Cross-account/payer/executor replacement, aliases, classifier-policy selection and
participant route replacement remain open. Broader Tool registered/callable/
visible/set_visible/call facets, exact durable declaration/schema evidence and
request-cache integration, pipeline/controller Strategy, broader Context/new
mid-Turn admission, State values/CAS/recovery/migration, independent auxiliary
selection, admitted overlap, generalized retirement and full HP-1–3/V1–V7 remain
open. Rust 1.98.1 and broader workspace/platform/performance qualification remain
untested. Prior Store/archive/replica/JSONL qualification is retained evidence,
not newly rerun or counted here.

### Same-account native Route checkpoint — 2026-11-30

**Entry commit:** signed `d3cc03a42a24c44316e7c0451acb62d376182cb5`
(`feat(harness): activate checked native toolset selections`), exact parent
`8e8afc447f08fca3fd04a7fe2d8cd37d2e1a7637`.
Author time **2026-11-30 00:30:22 +08:00**. Exactly nineteen owned paths,
expected-parent publication and SSH signature verified; unrelated index entries
preserved opaque. Existing main is 15 ahead / 0 behind locally recorded
origin/main at `f33c8c29219836ad76092e8ccc7b71d10bfed8f7`.
No fetch or push. Prior 39-test Toolset qualification is signed and not recounted.

**Delivered after commit, uncommitted:**

- ProviderSelection compares original ProviderAccounts and provider allocations,
  then full InvocationIdentity with only model allowed to differ. One current
  original-owner snapshot validates both model leases. Foreign equal-looking
  pools, account replacement/revocation and changed actor/account/owner/payer/
  credential custody/version/executor/grant revision refuse. No provider call,
  secret load, grant publication or new registry is introduced.
- SnapshotResolver::route requires every declared Route and retains its exact
  selection. Repeated lookup must agree on original registration and full model
  identity; missing/wrong-role/conflicting/revoked lookups poison construction.
  Namespace/id/contract/revision mapping remains trusted host attestation.
- FrozenHarnessInstallation::with_route checks original registration/current
  leases and existing AgentOptions before binding CAS. Rejected/drop preparation
  is inert. Installation alone updates the original frozen selection and effective
  model; Agent::set_model is never called. Unchanged Route refs preserve actual
  selection/custody and complete dependency declarations.
- Effective default identity/prompt/step-gated prompt use installed Route. The
  original adopted driver resolves it after activation commands and before Queue
  claim, then uses that exact selection for the next Turn. Current-authority
  failure does not claim Input or fall back. Explicit participant Input captures
  remain exact; no Input evidence is retargeted.
- Native/shared Control/attached Rust/MCP use existing preparation, CAS and
  installation. Replay stays observational; fresh restart recaptures the restored
  Agent's actual pool. Fixed host Hooks, original account/provider/journal/Store/
  Input/Jobs/Process and self-MCP busy refusal retain their owners. Execution
  capture and out-of-lock retention hold Route custody. Fresh execution keeps
  current model configuration without inherited managed Route evidence.
- New Store test exercises the existing selected-but-unconsumed routing receipt
  fence directly: both an already-staged commit and fresh preparation refuse,
  preserving binding and absent operation receipts; original journal consumption
  then permits activation. No production Store or migration change.

**Focused tests — Rust/Cargo 1.95.0, locked/offline:**

| Boundary | Exact command/filter | Result |
|---|---|---|
| Original pool/current leases, inert staging/default/custody | `cargo test -p aw-agent-core --no-default-features --lib --locked --offline native_route -- --test-threads=1` | 3 passed |
| Existing selected Context custody | Same core lib command with `native_context_selection_is_staged_retained_and_released_with_exact_scope` | 1 passed |
| Original accounts/current grants | `cargo test -p aw-agent-core --no-default-features --test accounts --locked --offline -- --test-threads=1` | 18 passed |
| Checked composition and original native activation/restart | `cargo test -p aw-host --no-default-features --features harness,service --test harness --test harness_admission --locked --offline -- --test-threads=1` | 2 passed; 0.01s / 1.36s |
| Original driver with attached Rust/MCP | `cargo test -p aw-cli --no-default-features --features mcp-server,client --lib --locked --offline agent_lifecycle::driver_tests::original_root_driver_coalesces_wakes_and_detaches_without_cancelling_work -- --exact --test-threads=1` | 1 passed; 5.69s |
| Exact participant authority and Context/source revocation | Same CLI command with `actor_owner::tests::participant_control_`, without `--exact` | 4 passed; 4.70s |
| Selected routing receipt blocks prepare/commit | `cargo test -p aw-store --lib --no-default-features --features routing,pipelines --locked --offline routing::tests::selected_route_receipt_blocks_harness_activation_until_original_consumption -- --exact` | 1 passed; 0.84s |
| Original routing receipt consumption | Same Store command with `routing::tests::working_route_receipt_is_consumed_once_and_linked_to_llm_operation` | 1 passed; 1.07s |
| Original native activation custody/CAS/replay | Same Store command with `harness_binding::tests::native_activation_rechecks_custody_and_replays_original_selection` | 1 passed; 0.97s |
| Original paid routing/source authority/settlement | Same Store command with `routing::tests::harness_routing_constraints_retain_source_and_working_identity` | 1 passed; 1.20s after fixture correction |

**33 distinct tests pass.** Host actual provider requests and persisted invocation
identities show A,A,B,B,A across R1, R2, empty Hook suffix, rollback and restart;
changed/restored Turns also compare the complete identity. Account descriptors
remain unchanged. Foreign pools share the actual provider allocation so the
refusal specifically proves original-owner identity. Restart independently rejects
stale Toolset with fresh Route and stale Route with fresh Toolset before succeeding
with both fresh captures. Missing/duplicate/revoked mapping remains callback-free.

The driver adds a Route-only switch with an identical component graph. Final
binding is 8 and resolver count10; actual provider models are A,A,A,B, proving
the startup selection is not reused. Existing busy/refusal, stale CAS, competing
activation, historical replay, joined shutdown and original close continue to pass.
Core tests also prove invalid whitespace model rejection before CAS, no grant
publication, dropped guard inertness and custody lifetime across captured execution.

Strict and feature checks:

```sh
cargo clippy -p aw-agent-core --no-default-features --lib --locked --offline --no-deps -- -D warnings
cargo clippy -p aw-agent-core --no-default-features --features routing,planner,reviewer --lib --locked --offline --no-deps -- -D warnings
RUSTFLAGS='-D warnings' cargo check -p aw-host --no-default-features --features harness --lib --locked --offline
RUSTFLAGS='-D warnings' cargo check -p aw-host --no-default-features --features service --lib --locked --offline
RUSTFLAGS='-D warnings' cargo check -p aw-host --no-default-features --features harness,service --lib --locked --offline
cargo check -p aw-cli --bin aw --locked --offline
cargo check -p aw-cli --bin aw --no-default-features --features minimal --locked --offline
cargo check -p aw-agent-kernel --no-default-features --features alloc --locked --offline
```

All five strict core/host cuts pass warning-free. Default CLI and kernel alloc pass.
Minimal retains only configured_agent_options/local_provider_account known warnings.
Exact normal dependency names were rechecked with `cargo tree -p <package>
--no-default-features --features <features> -e normal --prefix none --format '{p}'
--locked --offline`: host+harness94 and CLI+minimal249 exclude
aw-store/rusqlite/libsqlite3-sys; kernel+alloc1 also excludes tokio/aw-agent-core.
All ten exact Rust files pass edition2021 rustfmt with skip_children=true; scoped
whitespace passes. Manifests and Cargo.lock remain unchanged from entry HEAD.

**Validation corrections:**

- Initial driver/Store continuation compilation found E0624: harness staging
  could not call existing private AgentOptions::validate. Its visibility is now
  pub(crate), reusing the original full validator without a new public API.
- The paid-routing test's historical epoch65 reconstruction left post65 storage
  behind, so migration failed with context_plans_by_target already present.
  Its fixture now drops exactly the schema67/68 Context/auxiliary indexes and
  schema69 projection table before reopening; the table removal also removes its
  later triggers. It compares the migrated epoch with LATEST_SCHEMA_VERSION.
  Replacing the old literal66 initially exposed a u64/i64 test-only type mismatch;
  the pragma getter now uses the constant's i64 type. The unchanged paid-routing
  assertions then pass. Production migrations/schema and original stored history
  were not modified as a recovery shortcut.

All owned job stdout/stderr was fully inspected and ACKed:

- Entry commit: `6817b591-550e-440b-882d-92f656ad78c0`.
- Initial driver compile: `7d33e681-adba-4267-8842-30c1419caf88`.
- Passing driver/participant/strict Host/CLI/kernel: `49ff572a-ede4-46e2-aa56-29847274550f`.
- Dependency cuts: `1bc974ac-46c4-42e3-9090-361ecefbd5d7`.
- Core Route/custody/strict: `400e555d-0355-4f51-8c2e-399bea713fe1`.
- Original accounts: `36f4e5d6-96f0-4680-b9cd-8d72d407d753`.
- Host fixtures: `f4982c06-8d53-43a9-b4c7-8fe8eb96e241`.
- Store first receipt pass/compile failure: `215e4f7b-c4b5-435a-87e6-64933cf28350`.
- Store three passes/stale epoch fixture: `6d6d44a1-4901-4d27-8528-500ae0bed2e3`.
- Store fixture type correction: `6bcb5c78-93af-44d1-83a0-717ae5b5f152`.
- Passing paid routing rerun: `f6cae9fc-c325-47d9-846b-e2417f30abbe`.

No owned jobs remain running or unacknowledged. Independent core, host/test,
driver/Store and current documentation reviews found no blocker.

**Checkpoint:** seventeen tracked owned paths, all unstaged, scoped index empty:
ten Rust and seven existing plan/handoff docs. Rust scope:
core `src/{accounts,agent,harness}.rs`;
host `src/harness.rs`, `src/service/harnesses.rs`,
`tests/{harness,harness_admission}.rs`;
Store `src/routing.rs` (tests only);
root `src/agent_lifecycle/{driver,driver_tests}.rs`.
No new files, manifest/lockfile, normal dependency, production Store/schema or wire changes.
Product0.15.0 / Store70 / existing conditional archive4 and replica5 / JSONL1 remain.
Full handoff §12 and AppendixA remain byte-identical to entry HEAD. No second
commit, push, tag, release, publication, deployment, history rewrite or new worktree.
UX/staging, unrelated work and frozen physical Sandbox remain preserved.

**Next bounded executable boundary:** exact per-attempt Tool declaration evidence
through the original invocation journal. DL-200's Typed ToolRegistry/ctx.tools
contract makes visible schema part of model-visible invocation evidence.
The actual producer already exists: the bounded prepared ToolSpec vector passed
to Provider::invoke. Agent currently bounds its JSON serialization to 128 KiB;
ModelInvocationAdmission and InvocationStarted carry identity/ordinal without a
Tool declaration digest. Preserve original registration/grant ownership.

Audit provider schema normalization before choosing the representation. A versioned
digest of the exact typed declaration vector is not automatically exact provider
wire/request bytes. Capture it once from the actual selected vector, carry it
through original per-attempt admission/settlement/readback, and validate immutable
ordinal/identity association. Preserve legacy unknown separately from an explicit
empty-list digest; never reconstruct history from today's registry or grants.
Qualify retries, authority-segment changes, pre-dispatch failures and original
factual charge settlement. Audit Store/JSONL and archive/replica byte/hash/signature
compatibility before evolving persisted evidence. No concrete PrefixContentKey or
request-cache implementation exists in current Rust source; do not invent one or
claim it complete. Broader Extension-scoped Tool facets still need a real consumer.

Cross-account/payer/executor Route replacement, aliases, classifier policy,
participant Route replacement, pipeline/controller Strategy, broader Context/new
mid-Turn admission, State values/CAS/recovery/migration, independent auxiliary
selection, admitted overlap, generalized retirement and full HP-1–3/V1–V7 remain
open. Pinned Rust 1.98.1 and broader workspace/platform/performance qualification
remain untested.

Prior Store/archive/replica/JSONL qualification is retained evidence, not newly
rerun or counted here.

### Signed native Route and typed Tool declaration evidence checkpoint — 2026-11-30

**Entry commit:** signed `d9ee39dd8ce0b320247452573a79fc2403fa9b2d`
(`feat(harness): activate same-account native route selections`), exact parent
`d3cc03a42a24c44316e7c0451acb62d376182cb5`.
Author time **2026-11-30 01:27:38 +08:00**. Exactly seventeen validated Route
paths were published with configured SSH signing and expected-parent verification.
The signature was verified against the configured public key. Only exact owned
index entries were updated; unrelated index entries stayed opaque.
Existing main is 16 ahead / 0 behind locally recorded origin/main at
`f33c8c29219836ad76092e8ccc7b71d10bfed8f7`. No fetch or push.
Prior Route's33 tests are signed and are not included in this turn's count.

**Delivered after commit, uncommitted:**

- Version1 ToolDeclarationEvidence records declaration count and domain-separated
  SHA-256 of the actual ordered typed ToolSpec vector. Recursive object-key
  canonicalization preserves significant list/array order and host-descriptive
  effect. The original ToolRegistry maximum32 and aggregate128 KiB bound remain.
  Unsupported versions, excessive counts and zero digests refuse.
- Original Agent preparation computes this beside ProviderProjection. Rebuilt
  authority segments replace both actual specifications and evidence. Exact
  optional values follow ModelInvocationAdmission, InvocationStarted and terminal
  InvocationRecord. Segmented admission identity v2 binds version/count/digest;
  restored Conversation validates Some. None stays omitted and means legacy
  unknown; explicit empty has its own stable digest.
- Original Store checks admission/start equality and settled ordinal/identity/
  evidence against original run_events before factual receipt processing. Recovery
  retains interrupted_unknown evidence and validates original associations.
  Actor-queue model-reply witnessing matches identity and evidence. BudgetJournal
  forwards the complete entry. There is no additional current-authority gate on
  paid factual settlement and no replacement Tool registry, ledger or grant.
- Store70→71 uses existing migrate_source_schema with empty schema SQL. Original
  migration lease/transaction, integrity checks and schema epoch owners remain.
  No table, column or legacy payload is rewritten; migration test compares exact
  original nodes.payload and kind strings.
- JSONL writes FormatUpgraded{version:2} under its existing gate before the first
  Some-bearing entry, retaining the complete original prefix. Evidence-bearing
  snapshot/fork headers use2. Load validates exact1→2 transition, present evidence
  and original admission/start/finish association; malformed pending fields,
  removed upgrade markers, dropped Some and changed valid terminal digests refuse.
  Final Turn declarations agree with original ordered starts. All-None legacy
  replay behavior and append-only compaction remain.
- Evidence-bearing archive5, portable AW wire2 and workspace replica6 prevent an
  older typed reader from discarding the new field. Absence retains original
  archive1–4, AW1 and replica3–5 selection/bytes. Internal PortableSession.version
  remains1. Integrity-valid downgrade fixtures refuse. Replica validates without
  changing signed raw node payload/hash; archive import keeps private/unverified
  provenance and nonbillable semantics. Pi remains explicitly lossy visible
  dialogue, with no claim to preserve invocation evidence.
- Provider adapters wrap/normalize ToolSpec differently and usually omit host
  effect. This is typed prepared-input evidence, not exact wire bytes, dispatch,
  billing, native registration identity or authority. It does not implement
  PrefixContentKey or a request cache.

**Focused tests — Rust/Cargo1.95.0, locked/offline:**

| Boundary | Exact command/filter | Distinct result |
|---|---|---|
| Canonical order/schema/effect, bounds, empty digest | `cargo test -p aw-agent-core --no-default-features --lib --locked --offline tool_declaration_evidence -- --test-threads=1` | 3 passed |
| Real prepared vectors, retries, current-authority rebuilds and legacy bytes | `cargo test -p aw-agent-core --no-default-features --test provider_retry --test parallel_read_waves --locked --offline -- --test-threads=1` | 3+23 passed |
| Reader migration preserves legacy bytes | `cargo test -p aw-store --lib --locked --offline session_view_regressions::tool_declaration_reader_upgrade_preserves_original_node_bytes -- --exact` | 1 passed |
| Original declaration admission/settlement/readback | `cargo test -p aw-store --test store --locked --offline tool_declarations_remain_exact_through_admission_settlement_and_readback -- --exact` | 1 passed |
| Unknown original invocation recovery | Same Store integration command with `restart_recovers_unknown_model_receipt_without_replay` | 1 passed |
| Original ordinal, metadata and bounded receipt ownership | Same Store command with `aw_p6_10h_`, without exact | 3 passed |
| Segment and original paid-admission fences | Same Store command with `authority_segments_and_paid_admissions_are_strictly_ordered_and_fenced` | 1 passed |
| Proven pre-dispatch retry/usage | Same Store command with `aw_p6_10g_proven_before_dispatch_original_agent_retry_is_not_unknown_billing` | 1 passed |
| JSONL append/reload/fork and malformed association | `cargo test -p aw-store-jsonl --lib --locked --offline` | 6 passed |
| JSONL bounded compaction and restart | `cargo test -p aw-store-jsonl --test compaction --locked --offline` | 5 passed;31.65s |
| Portable AW/Pi existing contracts and AW2 evidence | `cargo test -p aw-session-format --locked --offline` | 4 passed; doc tests0 |
| Original Agent→Store archive5/private import | `cargo test -p aw-store --lib --locked --offline archive::tests::tool_declaration_archive_requires_v5_and_retains_unverified_evidence` | 1 passed |
| Signed replica6/handoff plus original legacy provenance | `cargo test -p aw-store --test resources --locked --offline <filter>` with `workspace_replica_handoff_bootstraps_remote_writer_and_fast_forwards_on_failback` and `workspace_replica_preserves_materialized_context_provenance_without_importing_authority` | 2 passed |
| Archive legacy/prefix coverage from real live Agents | `cargo test -p aw-store --test context_flow --locked --offline <filter>` with `context_subset_disposal_is_atomic_and_preserves_selected_evidence` and `pending_context_order_survives_reopen_and_archive_with_repeats_and_empty` | 2 passed |
| Original driver, attached Rust and MCP | `cargo test -p aw-cli --no-default-features --features mcp-server,client --lib --locked --offline agent_lifecycle::driver_tests::original_root_driver_coalesces_wakes_and_detaches_without_cancelling_work -- --exact --test-threads=1` | 1 passed |
| Original participant authority | Same CLI library command with `actor_owner::tests::participant_control_`, without exact | 4 passed |
| Real child Agent and BudgetJournal | `cargo test -p aw-cli --bin aw --locked --offline subagents::tests::stable_agent_survives_initial_turn_continues_and_closes_without_reallocation -- --exact --test-threads=1` | 1 passed;1.34s |

**63 distinct tests pass:** core29, Store/JSONL19, format/context compatibility9,
original driver/participant/child6. Reruns are not added to that total. The child
test uses the default binary: subagents.rs is compiled by main_full.rs, not lib.rs.
No zero-filter execution is counted as evidence.

Strict and feature checks all pass:

```sh
cargo check -p aw-store -p aw-store-jsonl --lib --locked --offline
cargo clippy -p aw-agent-core --no-default-features --lib --locked --offline --no-deps -- -D warnings
cargo clippy -p aw-agent-core --no-default-features --features routing,planner,reviewer --lib --locked --offline --no-deps -- -D warnings
cargo clippy -p aw-store -p aw-store-jsonl --lib --locked --offline -- -D warnings
cargo clippy -p aw-store --no-default-features --features routing,pipelines --lib --locked --offline --no-deps -- -D warnings
cargo clippy -p aw-session-format --all-targets --locked --offline -- -D warnings
cargo clippy -p aw-store --test resources --locked --offline -- -D warnings
RUSTFLAGS='-D warnings' cargo check -p aw-host --no-default-features --features harness --lib --locked --offline
RUSTFLAGS='-D warnings' cargo check -p aw-host --no-default-features --features service --lib --locked --offline
RUSTFLAGS='-D warnings' cargo check -p aw-host --no-default-features --features harness,service --lib --locked --offline
cargo check -p aw-cli --bin aw --locked --offline
cargo check -p aw-cli --bin aw --no-default-features --features minimal --locked --offline
cargo check -p aw-agent-kernel --no-default-features --features alloc --locked --offline
```

Minimal retains only configured_agent_options/local_provider_account known
warnings. Exact normal dependency names were rechecked with cargo tree using
`-e normal --prefix none --format '{p}' --locked --offline`: host+harness94 and
CLI+minimal249 exclude aw-store/rusqlite/libsqlite3-sys; kernel+alloc1 also excludes
tokio/aw-agent-core. All20 Rust files pass edition2021 rustfmt with
skip_children=true; owned whitespace passes. Manifests and Cargo.lock are unchanged.

**Validation corrections and independent review:**

- An initial Store integration compile found two shorthand ordinal fixture
  literals missing None; another integration build found an unqualified Turn
  type in replica validation. Both were corrected. No runtime test failed.
- Core review identified malformed pending JSONL evidence and mismatched
  Finished evidence on reload. The final shared append/load validator closes both;
  existing bounded replay remains. Store replay also validates admission/Started.
- New live Agent evidence made two ContextFlow archive fixtures correctly emit5.
  They now assert5 for new history, explicitly remove evidence from historical
  fixture copies before checksum/hash/signature, and retain legacy1–4 roundtrips
  and independent prefix refusal. Replica fixture refinement avoids inserting null
  into historical root/prompt payloads.
- Independent source/consumer audit found no additional stale archive/portable/
  replica version gate. AwNet/CLI delegate to shared transcript/Store/codec owners.
  Current evidence is not a provider-wire digest and opaque replica transport
  alone is insufficient compatibility: an older receiver could later type-project
  or export while dropping the field.

Owned durable jobs, full stdout/stderr consumed and ACKed:

| Job | Outcome |
|---|---|
| `94d0adf4-a924-418a-b221-8deb29d060f8` | Signed exact entry Route commit, exit0 |
| `04ee4b3e-93f6-4a73-96a3-093d03f04013` | Core29 and two strict cuts, exit0 |
| `62061057-3d03-4fed-925c-537f8ba84a2c` | Store/JSONL production check, exit0 |
| `78e5027f-c9a8-4f10-965c-2ed1c5f71d5f` | Migration1 passed; fixture-field compile failure, exit101 |
| `738f62e3-7a5e-4e18-b50a-134d195279c9` | Store2/JSONL6 initial qualification, exit0 |
| `68ff9593-2b0b-477e-a1d3-7f94c1e7e927` | Final Store7/JSONL6/compaction5 and strict cuts, exit0 |
| `240150d3-41b4-4cda-b0c0-8e18876f7f0c` | Portable/archive/replica7, exit0 |
| `3a8b335b-6f11-4e9f-bfa6-bf582dd4ac6e` | Final replica handoff and two strict cuts, exit0 |
| `af17c7b8-cb01-4339-9a21-bba5c1302e45` | Final ContextFlow/archive compatibility2, exit0 |
| `29142f3f-98b7-496b-9d9b-d552fe00767c` | Driver1/participant4 passed; replica type compile failure, exit101 |
| `f7641ba4-6b7b-458c-89c2-7b6c61901919` | Default-bin child1, strict Store/host cuts, CLI/kernel, exit0 |

Final five-test driver/participant rerun against the last Store replay refinements
passed in `e6e9f9d4-95be-4cc6-a04f-b8dc568f4ab7`, exit0: driver1 in4.63s and
participant4 in4.08s. Full stdout793/stderr583 bytes were consumed and ACKed.
It adds no distinct tests. All owned jobs are complete with no retained output.

**Owned checkpoint scope:**27 tracked paths, all unstaged, scoped index empty:
20 Rust and7 existing plan/handoff documents. No new files.

```text
crates/aw-agent-core/src/agent.rs
crates/aw-agent-core/src/conversation.rs
crates/aw-agent-core/src/journal.rs
crates/aw-agent-core/src/lib.rs
crates/aw-agent-core/src/tool.rs
crates/aw-agent-core/tests/parallel_read_waves.rs
crates/aw-agent-core/tests/provider_retry.rs
crates/aw-session-format/src/lib.rs
crates/aw-store-jsonl/src/lib.rs
crates/aw-store/src/actor_queue.rs
crates/aw-store/src/archive.rs
crates/aw-store/src/composite_staging.rs
crates/aw-store/src/coordination.rs
crates/aw-store/src/journal.rs
crates/aw-store/src/lib.rs
crates/aw-store/src/workspace_replica.rs
crates/aw-store/tests/context_flow.rs
crates/aw-store/tests/resources.rs
crates/aw-store/tests/store.rs
src/subagents.rs
```

The seven docs are live-plan README/TODO/API_AND_PROTOCOLS/FOUNDATIONS and existing
CURRENT_HANDOFF/FULL-COMPREHENSIVE-HANDOFF/NEXT-AGENT. Product0.15.0 remains;
current reader versions are Store71, conditional archive5/replica6/JSONL2/portableAW2.
Full handoff §12 and AppendixA remain byte-identical to entry HEAD. No second
commit, push, tag, release, deploy, history rewrite or new worktree.
UX/staging, unrelated work and frozen physical Sandbox remain preserved.

**Next bounded foundation boundary:** the host-minted Extension invocation scope
and typed Tool facet contracts needed by a real native callback consumer.
Read API_AND_PROTOCOLS §10 and the HP-1/2 facet requirements before selecting the
smallest executable read/inspection path. Preserve the original ToolRegistry,
ToolPolicy/Envelope, journal and callback owner; a declaration digest is no grant.

The source audit found no executable ctx.tools consumer today. HookContext carries
Turn/identity/continuation provenance but no Tool port. The existing
aw-extensions::ProcessHook only sends ABI-2 prompt/tool.call/tool.result gates and
accepts strict allow decisions. Client::call holds its IO mutex through the reply;
synchronous nested host Tool requests cannot be added to that loop safely.
The separately selected successor ABI3 contract needs disjoint correlation,
host-minted connection/Extension/Agent/Turn/contribution/port/budget scope and
explicit same-process re-entry refusal. Preserve ABI2. Compiled foundation
contracts do not advertise dynamic callback support: HP-6 still owns its expanded
dispatcher, real-process qualification, poison/drain and recovery.

No concrete PrefixContentKey/request-cache or mutable Extension State consumer
exists in the audited production source. Do not invent one to close a checklist.
Broader Tool facets and dynamic registration remain open until their actual
consumer and authority boundary are implemented and qualified.

Cross-account/payer/executor Route replacement, participant Route replacement,
pipeline/controller Strategy, broader Context/new mid-Turn admission, concrete
State values/CAS/recovery/migration, independent auxiliary selection, admitted
old/new overlap and generalized continuation/state retirement remain open.
Full HP-1–3/V1–V7 is incomplete. Pinned Rust1.98.1 and broad workspace/platform/
performance qualification remain untested.

### Signed Tool evidence and scoped native Prompt inspection — 2026-11-30

**Entry commit:** `09e28578038ca82dde1eab6493f304fdb2388fdb`
(`feat(harness): retain typed tool declaration evidence`), exact parent
`d9ee39dd8ce0b320247452573a79fc2403fa9b2d`; author time
**2026-11-30 02:08:33 +08:00**. All 27 owned hashes matched the prior validated
63-test checkpoint. Configured SSH signing, exact-path tree and expected-parent
publication verified; unrelated index entries preserved opaque. No fetch or push.
Existing main is 17 ahead / 0 behind locally recorded origin/main at
`f33c8c29219836ad76092e8ccc7b71d10bfed8f7`.

**Delivered after commit, uncommitted:**

- Optional HookContext.tools carries private borrowed NativeToolInspection.
  Extension keeps its single on_hook callback and adds default tool_scope=None.
  Host-supplied original ToolSelection limits metadata disclosure independently
  of the model-selected Toolset; names and portable metadata grant nothing.
- registered returns cached scoped ToolSpec values; callable and visible reuse
  original allows_bound on every read. The latter also intersects the model
  Toolset. Tool availability and live AgentStepGate/Envelope checks remain current.
  The original actor stays private even if public context identity is edited.
  Reads invoke no Tool::spec, argument-validation or execution callback; availability
  callbacks remain part of the existing authority predicate.
- One helper checks original owner/registration at builder, host Hook registration,
  fixed/managed preparation and fresh execution preflight. It runs before
  publication/CAS; dispatch validates again before on_hook. A foreign authority
  sharing identical registrations/Tool allocations cannot substitute. Scope-getter
  panics refuse. Existing timeout/panic handling now includes callback construction.
- Original Prompt preparation alone supplies the borrowed host port. Inspection is
  prospective; final provider declarations and their evidence still recompute
  after awaited Hooks. Generic/direct/auxiliary/other-stage/observation dispatch
  clears incoming tools and does not probe the scope getter. Fixed-first ordering,
  original continuation/cancellation and factual effect owners remain.
- No new registry, owned scope token, lifetime manager, mutable Tool port, Process
  dispatcher or wire codec exists. Original ToolSelection custody remains. Maximum
  32 registrations and per-registration schema bounds apply; provider 128 KiB
  aggregate enforcement remains at final declaration preparation.
- External HookContext struct literals add tools:None. Existing Extension and
  InstructionHook implementations default to no scope. Fresh execution shares
  original binding authority as before; a newly reconstructed Agent owner requires
  fresh captures. The original native activation/restart scenario proves this.

**Focused validation — Rust/Cargo 1.95.0, locked/offline:**

| Boundary | Exact command/filter | Result |
|---|---|---|
| Scope, current Envelope, actor pin, original owner and dispatcher refusals | `cargo test -p aw-agent-core --no-default-features --lib --locked --offline native_tool_ -- --test-threads=1` | 2 passed |
| Original Hook pipeline and new scope dispatcher | Same core lib command with `hooks::tests::` | 5 passed; one repeats above |
| Actual scoped metadata, A→B→revoked-empty and original effects/evidence | `cargo test -p aw-agent-core --no-default-features --test parallel_read_waves --locked --offline native_toolset_restricts_declarations_without_creating_or_revoking_grants -- --exact --test-threads=1` | 1 passed |
| Selected native author, original Store/CAS/order/rollback/restart | `cargo test -p aw-host --no-default-features --features harness,service --test harness_admission --locked --offline frozen_native_activation_drives_original_turns_and_recovers_exact_provenance -- --exact --test-threads=1` | 1 passed; final 1.66s |
| Original driver with attached Rust/MCP | `cargo test -p aw-cli --no-default-features --features mcp-server,client --lib --locked --offline agent_lifecycle::driver_tests::original_root_driver_coalesces_wakes_and_detaches_without_cancelling_work -- --exact --test-threads=1` | 1 passed; 4.61s |
| Participant authority and paid facts | Same CLI lib command with `actor_owner::tests::participant_control_`, without exact | 4 passed; 4.18s |

**13 distinct tests pass:** core6, Toolset1, native activation1 and
driver/participant5. Repeated native/host runs and overlapping filters are not
counted twice. The previous 63-test evidence checkpoint is signed, not recounted.

The real Toolset scenario scopes A/B/C while a granted hidden Tool is excluded.
C is registered but ungranted; callable A/B and visible A→B→empty differ correctly.
An availability change across an await empties callable/visible without changing
registered metadata. The cached Tool::spec count remains once per registration.
Actual provider declarations, invocation evidence, batch denial and original effect
counts remain checked. Host selected audit Hook inspects ungranted native_probe;
the fixed default Hook remains None and original order/restart remain checked.

Strict/build checks all pass:

```sh
cargo clippy -p aw-agent-core --no-default-features --lib --locked --offline --no-deps -- -D warnings
cargo clippy -p aw-agent-core --no-default-features --features routing,planner,reviewer --lib --locked --offline --no-deps -- -D warnings
RUSTFLAGS='-D warnings' cargo check -p aw-host --no-default-features --features harness --lib --locked --offline
RUSTFLAGS='-D warnings' cargo check -p aw-host --no-default-features --features service --lib --locked --offline
RUSTFLAGS='-D warnings' cargo check -p aw-host --no-default-features --features harness,service --lib --locked --offline
cargo check -p aw-cli --bin aw --locked --offline
cargo check -p aw-cli --bin aw --no-default-features --features minimal --locked --offline
cargo check -p aw-agent-kernel --no-default-features --features alloc --locked --offline
```

Minimal retains only configured_agent_options/local_provider_account known warnings.
Normal dependency names were checked with cargo tree using `-e normal --prefix none
--format '{p}' --locked --offline`: host+harness94, CLI+minimal249 and kernel+alloc1.
Host/minimal exclude aw-store/rusqlite/libsqlite3-sys; kernel also excludes
tokio/aw-agent-core. All 14 Rust files pass edition2021 rustfmt with
skip_children=true; scoped whitespace passes. Manifest/lockfile unchanged.

**Corrections and review:**

- Initial implementation compilation needed the existing ToolBindingAuthority
  qualified through crate::tool rather than a nonexistent root re-export.
- A test tried moving a ToolSelection still borrowed by its incoming context;
  cloning that fixture capture corrected the borrow without changing production.
- The dispatcher fixture initially supplied empty Prompt messages. The existing
  validator correctly rejected it; the fixture now supplies one User message.
  Production Prompt validation was not weakened. Do not describe all intermediate
  runtime tests as successful.
- Independent source review found no blocker in actor pinning, owner/registration
  proof, default clearing, live authority, original custody or final recomputation.
  The native consumer rerun after preflight changes passed both exact scenarios.

All owned durable jobs completed; full stdout/stderr consumed and ACKed:

| Job | Result |
|---|---|
| `d161962c-fd6b-46f7-8a61-30c7d834e2de` | Signed exact entry commit, exit0 |
| `0487c243-25cd-49f5-8e0e-f24554421d3a` | Initial production check passed |
| `ca05706c-3f4e-418b-8d4c-a351451438e0` | Type qualification compile failure, corrected |
| `94a5c121-8e4c-4f2b-8c36-b5b77dac9298` | Borrowed fixture compile failure, corrected |
| `77b88681-30ad-4695-b28d-20395d8ef85a` | Scope unit passed; invalid Prompt fixture failed |
| `cbef0263-7957-4324-97cb-d0a697dd49b3` | Final six distinct core tests and two strict cuts, exit0 |
| `86756b6a-d5a9-43fe-93a8-906de6b69568` | Initial real Toolset/native activation two tests, exit0 |
| `c8fc4952-f28f-4492-b39d-9bc4449c3bc8` | Same two tests after final preflight, exit0 |
| `7b49d3f7-eebd-476b-b037-e8c678236dbf` | Driver1/participant4, strict host/CLI/kernel cuts, exit0 |

**Owned checkpoint:** 21 tracked paths, unstaged, owned index empty; no new files.
Fourteen Rust paths:
core src/{agent,auxiliary,context,extension,hooks,instructions,lib,planner,reviewer,
routing,tool}.rs; core tests/parallel_read_waves.rs; host src/source_process.rs and
tests/harness_admission.rs. Seven docs: live-plan README/TODO/API_AND_PROTOCOLS/
FOUNDATIONS and existing CURRENT_HANDOFF/FULL-COMPREHENSIVE-HANDOFF/NEXT-AGENT.

This slice changes no Store/schema, wire/Process ABI, manifest/lockfile or normal
dependency. Product0.15.0 and Store71/conditional archive5/replica6/JSONL2/portableAW2
remain. Full handoff §12 and AppendixA stay byte-identical to entry HEAD.
No second commit, push, tag, release, deploy, history rewrite or new worktree.
UX/staging, unrelated work and frozen physical Sandbox remain preserved.

**Next bounded executable consumer:** opt-in Tool scope forwarding through the
existing typed InstructionProgram/InstructionHook adapter.

InstructionInput already stores HookContext privately and exposes context(); no
new input DTO or accessor is needed. InstructionProgram currently only defines
project, and InstructionHook inherits tool_scope=None. Add an optional default
tool_scope method to the program and forward it through the adapter's existing
Extension implementation. Trusted host code supplies the program's exact original
ToolSelection; original preflight, current checks, one on_hook/project call and
auxiliary None behavior remain authoritative.

Qualify a real capability-aware instruction program whose bounded authored prefix
uses inspected visible Tool names across A→B→revoked-empty, checking actual provider
messages and existing declaration evidence. A forwarding-only test is insufficient.
Keep default programs unchanged and preserve instruction prefix/history bounds.

set_visible/call, wider role ports, complete invocation scopes/causal budgets and
Process ABI3 remain open. ABI2's single locked request/reply cannot accept nested
ctx calls; retain separately selected ABI3 scope/correlation/re-entry contracts and
HP-6 dispatcher/real-process qualification. No existing request-cache or mutable
Extension State consumer was found; do not invent one to close those gates.

Independent auxiliary selection, admitted old/new overlap, generalized retirement,
State values/CAS/recovery/migration, broader Route/Context, pipeline/controller
Strategy and full HP-1–3/V1–V7 remain open. Pinned Rust1.98.1 and broad workspace/
platform/performance qualification remain unrun.

### Signed native inspection and typed instruction consumer — 2026-11-30

**Entry commit:** `e5c25ddee14d43f6e86a03859944221e30165495`
(`feat(harness): expose scoped native tool inspection`), exact parent
`09e28578038ca82dde1eab6493f304fdb2388fdb`; author time
**2026-11-30 02:41:47 +08:00**. All 21 owned hashes matched the prior validated
13-test checkpoint. SSH signature, exact-path tree and expected-parent publication
verified; unrelated index entries remained opaque. No fetch or push.
Existing main is 18 ahead / 0 behind locally recorded origin/main at
`f33c8c29219836ad76092e8ccc7b71d10bfed8f7`.

**Delivered after commit, uncommitted:**

- InstructionProgram adds optional tool_scope, default None; InstructionHook
  delegates through its existing Extension implementation. The program reads
  metadata through existing InstructionInput::context. No new constructor, input
  field, callback, scope owner, registry or paid-work port.
- Original builder/registration/preparation and callback owner/registration checks
  apply to the forwarded exact ToolSelection. Scope probing is distinct from
  project evaluation: preparation never evaluates authored instructions.
- Original prefix construction, combined message/byte limits, immutable input and
  accepted-history validation, timeout/cancellation and continuation custody remain.
  Programs without an explicit scope retain None; generic/auxiliary dispatch
  remains tool-free. This turn adds no positive auxiliary selection qualification.
- Core's actual authored prefix changes from `Available tools: a` to b to none
  across native Toolset selection/current revocation. Scope A/B/C excludes a
  separately granted hidden Tool. Both original provider rounds contain exactly
  one current prefix, unchanged accepted history and the original User prompt.
  Authored prefixes never enter accepted history or add model rounds.
- Availability rereads, cached schema count, actual declaration evidence,
  whole-batch denial before validation/Hooks/intents, original grants/revocation,
  execution and receipts remain checked in that same scenario.
- Host's independent native program derives registered/visible metadata guidance
  from native_probe, which remains ungranted. Actual requests qualify selected
  R1/R2, empty Hook selection, rollback and exact restarted-owner capture, while
  fixed-first order and original Store/authority/history assertions remain.
- Adapter boundary coverage refuses a foreign scope before project, despite
  identical empty registrations, and strips incoming metadata in generic dispatch.
  Existing default absence, deadline, prefix bounds and accepted-tail tests pass.

**Focused validation — Rust/Cargo 1.95.0, locked/offline:**

| Boundary | Exact command/filter | Result |
|---|---|---|
| Typed instructions, original scope, generic absence, bounds and deadline | `cargo test -p aw-agent-core --no-default-features --lib --locked --offline instructions::tests:: -- --test-threads=1` | 6 passed |
| Actual authored instructions across A/B/revoked-empty, original evidence/effects | `cargo test -p aw-agent-core --no-default-features --test parallel_read_waves --locked --offline native_toolset_restricts_declarations_without_creating_or_revoking_grants -- --exact --test-threads=1` | 1 passed |
| Selected native author, Store/CAS/order/rollback/restart | `cargo test -p aw-host --no-default-features --features harness,service --test harness_admission --locked --offline frozen_native_activation_drives_original_turns_and_recovers_exact_provenance -- --exact --test-threads=1` | 1 passed |
| Original driver with shared Control/attached Rust/MCP | `cargo test -p aw-cli --no-default-features --features mcp-server,client --lib --locked --offline agent_lifecycle::driver_tests::original_root_driver_coalesces_wakes_and_detaches_without_cancelling_work -- --exact --test-threads=1` | 1 passed |

**9 distinct tests pass.** Prior native inspection's 13 tests are signed and are
not added to this turn's count. No intermediate test failure occurred.

Strict/build checks all pass:

```sh
cargo clippy -p aw-agent-core --no-default-features --lib --locked --offline --no-deps -- -D warnings
cargo clippy -p aw-agent-core --no-default-features --features routing,planner,reviewer --lib --locked --offline --no-deps -- -D warnings
RUSTFLAGS='-D warnings' cargo check -p aw-host --no-default-features --features harness --lib --locked --offline
RUSTFLAGS='-D warnings' cargo check -p aw-host --no-default-features --features service --lib --locked --offline
RUSTFLAGS='-D warnings' cargo check -p aw-host --no-default-features --features harness,service --lib --locked --offline
cargo check -p aw-cli --bin aw --locked --offline
cargo check -p aw-cli --bin aw --no-default-features --features minimal --locked --offline
cargo check -p aw-agent-kernel --no-default-features --features alloc --locked --offline
```

Minimal retains only configured_agent_options/local_provider_account known warnings.
Normal dependency names were checked using `cargo tree -p <package>
--no-default-features --features <feature> -e normal --prefix none --format '{p}'
--locked --offline`: host+harness 94, CLI+minimal 249, kernel+alloc 1.
Host/minimal exclude aw-store/rusqlite/libsqlite3-sys; kernel also excludes
tokio/aw-agent-core. All three Rust files pass edition2021 rustfmt with
skip_children=true; scoped whitespace passes. Manifests/lockfile unchanged.

Independent review found no blocker. It identified ambiguous trait documentation
about callbacks during preparation; this now explicitly says project is not
evaluated, while the optional scope getter remains part of original preflight.

All owned durable jobs completed; full stdout/stderr consumed and ACKed:

| Job | Result |
|---|---|
| `3f9b9ccb-a2ee-41a0-80af-bc31d9fa6c2b` | Signed exact entry commit, exit 0 |
| `07a94e34-d554-4260-aea0-eb491e9083ed` | Actual Toolset/instruction scenario, 1 passed |
| `41f8f5ed-5f0d-4e32-aec0-10817ac4f6db` | Native activation/restart scenario, 1 passed |
| `ac27b02f-a7cd-4436-9dfc-9f7ac587548c` | Instruction units 6, two strict core and three strict host cuts, exit 0 |
| `a5e948ba-287d-4588-a3e7-bcd0fc989f7d` | Original driver 1, CLI/default/minimal/kernel checks, exit 0 |

**Owned checkpoint:** 10 tracked paths, unstaged, owned index empty; no new files.
Three Rust paths: core src/instructions.rs, core tests/parallel_read_waves.rs and
host tests/harness_admission.rs. Seven docs: live-plan README/TODO/API_AND_PROTOCOLS/
FOUNDATIONS and existing CURRENT_HANDOFF/FULL-COMPREHENSIVE-HANDOFF/NEXT-AGENT.

No Store/schema, wire/Process ABI, manifest/lockfile or normal dependency change.
Product 0.15.0 and Store71/conditional archive5/replica6/JSONL2/portableAW2 remain.
Full handoff §12 and Appendix A stay byte-identical to entry HEAD. No second
commit, push, tag, release, deploy, history rewrite or new worktree.
UX/staging, unrelated work and frozen physical Sandbox remain preserved.

**Next bounded executable boundary:** explicitly authorized native Prompt Tool
visibility selection, corresponding to DL-200's `ctx.tools.set_visible`.

Keep NativeToolInspection and InstructionProgram read-only. A separately granted,
narrow capability should contribute a bounded visibility proposal to the original
Agent's existing Prompt preparation. Define composition with the retained harness
Toolset explicitly; the initial slice should only restrict that selected set,
never expand it implicitly or create grants. Original final `visible_selected` /
`allows_bound` filtering and ToolDeclarationEvidence construction remain together
after awaited Hooks.

Qualify a real Hook that hides and restores actual provider declarations while
original ToolPolicy grants remain unchanged. Out-of-declaration provider proposals
must still fail before Tool validation, callbacks, intents and effects; current
revocation wins after an await. Reuse the original preparation/admission path,
fixed-first ordering, exact dependencies, CAS and replay. No new registry, generic
scope manager, invocation ledger or Process protocol is needed for that slice.

Tool invocation (`call`), wider role ports, complete invocation scopes/causal
budgets and Process ABI3 remain open. ABI2's locked request/reply cannot accept
nested ctx calls; retain the separately selected ABI3 correlation/re-entry contract
and HP-6 real-process qualification. No existing request-cache or mutable Extension
State consumer was found; do not manufacture one to close those gates.

Independent auxiliary selection, admitted old/new overlap, generalized retirement,
State values/CAS/migration, broader Route/Context, pipeline/controller Strategy and
full HP-1–3/V1–V7 remain open. Pinned Rust 1.98.1 and broader workspace/platform/
performance qualification remain untested.

### Signed typed instructions and native Prompt visibility — 2026-11-30

**Entry commit:** `08970703e95431b8c262431ffa5d11589de02976`
(`feat(harness): expose scoped tools to instruction programs`), exact parent
`e5c25ddee14d43f6e86a03859944221e30165495`; author time
**2026-11-30 03:11:26 +08:00**. All 10 owned hashes matched the prior nine-test
checkpoint. SSH signature, exact tree and expected-parent publication verified;
unrelated staging stayed opaque. No fetch or push. Existing main is 19 ahead /
0 behind locally recorded origin/main at `f33c8c29219836ad76092e8ccc7b71d10bfed8f7`.

**Delivered after commit, uncommitted:**

- Original ToolBindingAuthority::authorize_tool_visibility creates a distinct
  private-constructed ToolVisibilityScope. Metadata ToolSelection cannot elevate
  itself. Extension's optional getter and original preflight/callback checks
  preserve exact owner/registrations before publication or callback entry.
- NativeToolVisibility::restrict_visible validates bounded/distinct requested
  names against scope, selected Toolset, current allows_bound and existing
  restrictions. Invalid requests change nothing. Atomic intersection hides only
  omitted names within the capability; unrelated registrations remain unchanged.
  Explicit empty hides that scope. Concurrent calls cannot restore earlier bits.
- One preparation-local AtomicU32 reuses the original immutable 32-Tool registry
  order. Fresh Prompt preparation resets it; rejection, timeout or cancellation
  drops it with original preparation. No registry, durable state, grant snapshot,
  global lock, invocation ledger or lifetime owner was added.
- Inspection visible reads that same mask while registered/callable retain their
  prior semantics. Original Agent repeats final authority checks after awaited
  Hooks, then constructs exact provider declarations and typed evidence together.
  This is scoped monotone restriction, not unrestricted set_visible replacement.
- HookContext.tool_visibility is Prompt-only and separately authorized.
  Generic/auxiliary/other-stage/observation dispatch clears it. InstructionHook
  remains read-only, including direct trusted on_hook calls; external context
  literals add tool_visibility:None. Existing single callback, fixed-first order,
  CAS/replay, unchanged dependencies and self-MCP busy refusal remain.
- Actual core consumer now executes four Turns: A declared → selected B hidden →
  B restored on fresh preparation → B revoked. It checks actual declarations,
  evidence and authored instructions, unchanged original grants, accepted history
  and model-round count. Hidden-B proposals reach no validation, Tool Hook,
  intent or effect. Out-of-cap A, granted-but-unselected hidden, availability
  change after await and same-Prompt restoration attempts refuse.
- Native host consumer receives the independent capability only on its selected
  audit Hook; fixed Hook and typed instruction program receive None. Reconstructed
  owner captures a fresh capability. Stale Toolset, Route and visibility scope
  each refuse independently. native_probe stays ungranted; this fixture qualifies
  scope/custody, while the core scenario proves changed actual declarations.

**Focused validation — Rust/Cargo 1.95.0, locked/offline:**

| Boundary | Exact command/filter | Result |
|---|---|---|
| Original native Tool inspection, visibility and dispatcher ownership | `cargo test -p aw-agent-core --no-default-features --lib --locked --offline native_tool_ -- --test-threads=1` | 4 passed |
| Original Hook chain, observation, recursion, Defer and scope checks | Same core lib command with `hooks::tests::` | 6 passed, two overlap above |
| Read-only typed instructions, direct/generic scopes, bounds and deadline | Same core lib command with `instructions::tests::` | 6 passed; rerun after direct-port correction |
| Actual Toolset/visibility/evidence/effects | `cargo test -p aw-agent-core --no-default-features --test parallel_read_waves --locked --offline native_toolset_restricts_declarations_without_creating_or_revoking_grants -- --exact --test-threads=1` | 1 passed |
| Native activation, scope/Store authority, rollback/restart | `cargo test -p aw-host --no-default-features --features harness,service --test harness_admission --locked --offline frozen_native_activation_drives_original_turns_and_recovers_exact_provenance -- --exact --test-threads=1` | 1 passed |
| Original shared/attached/MCP driver | `cargo test -p aw-cli --no-default-features --features mcp-server,client --lib --locked --offline agent_lifecycle::driver_tests::original_root_driver_coalesces_wakes_and_detaches_without_cancelling_work -- --exact --test-threads=1` | 1 passed |

**17 distinct tests pass:** core scope/dispatcher 8, instruction 6, actual Toolset 1,
native activation 1 and original driver 1. Overlapping filters and reruns are not
counted twice. Prior nine-test instruction qualification is signed, not recounted.

Strict/build checks all pass:

```sh
cargo clippy -p aw-agent-core --no-default-features --lib --locked --offline --no-deps -- -D warnings
cargo clippy -p aw-agent-core --no-default-features --features routing,planner,reviewer --lib --locked --offline --no-deps -- -D warnings
RUSTFLAGS='-D warnings' cargo check -p aw-host --no-default-features --features harness --lib --locked --offline
RUSTFLAGS='-D warnings' cargo check -p aw-host --no-default-features --features service --lib --locked --offline
RUSTFLAGS='-D warnings' cargo check -p aw-host --no-default-features --features harness,service --lib --locked --offline
cargo check -p aw-cli --bin aw --locked --offline
cargo check -p aw-cli --bin aw --no-default-features --features minimal --locked --offline
cargo check -p aw-agent-kernel --no-default-features --features alloc --locked --offline
```

Minimal retains only configured_agent_options/local_provider_account warnings.
Normal dependency names were checked with `cargo tree -p <package>
--no-default-features --features <feature> -e normal --prefix none --format '{p}'
--locked --offline`: host+harness 94, CLI+minimal 249 and kernel+alloc 1.
Host/minimal exclude aw-store/rusqlite/libsqlite3-sys; kernel additionally excludes
tokio/aw-agent-core. All 14 Rust files pass edition2021 rustfmt with
skip_children=true; owned whitespace and unchanged manifests/lockfile verified.

**Corrections/review:** the first compilation could not infer the dispatcher
closure's Result error type. Explicit Result<_> resolved it; the same failure
appeared in both concurrent consumer builds. No runtime validator was weakened.
Independent review found one direct-adapter consistency issue: InstructionHook
could pass an incoming visibility port to project outside normal native dispatch.
It now clears that port; the existing instruction scenario covers direct, generic
and foreign-scope cases. Six instruction tests and strict cuts passed again.
Final source review found no remaining blocker.

Owned durable jobs completed; stdout/stderr fully consumed and ACKed:

| Job | Result |
|---|---|
| `a926ab2b-c3b5-4fa3-8324-33067fbf6f18` | Signed exact entry commit |
| `27448e80-1164-499a-a8ca-cf0f9c285313` | Initial Result inference compile failure |
| `eeb9f47d-b471-448e-abd4-4e9e7ce8e3e0` | Same initial core consumer compile failure |
| `0ca7a289-15f1-41bc-ace7-a56bbe8a478b` | Same initial host consumer compile failure |
| `edcaa3ab-872c-472d-931f-100ab522aa57` | 14 distinct core/instruction tests and strict core cuts passed |
| `0584ff3c-9c07-401a-890b-18321c275596` | Actual four-Turn consumer passed |
| `48554461-69a5-493d-8d06-c3fc3d727f64` | Native activation/restart passed |
| `fb4b23b9-f503-48d0-b2b0-49e1db535074` | Final instruction 6, driver 1, all strict/build checks passed |

**Owned checkpoint:** 21 tracked paths, unstaged, owned index empty; no new files.
Fourteen Rust: core src/{agent,auxiliary,context,extension,hooks,instructions,lib,
planner,reviewer,routing,tool}.rs; core tests/parallel_read_waves.rs; host
src/source_process.rs and tests/harness_admission.rs. Seven docs: live-plan
README/TODO/API_AND_PROTOCOLS/FOUNDATIONS plus CURRENT_HANDOFF/FULL/NEXT.

No Store/schema, wire/Process ABI, manifest/lockfile or normal dependency change.
Product 0.15.0 and Store71/conditional archive5/replica6/JSONL2/portableAW2 remain.
Full handoff §12 and Appendix A stay byte-identical to entry HEAD. No second
commit/push, tag, release, deploy, history rewrite or new worktree.
UX/staging, unrelated work and frozen physical Sandbox remain preserved.

**Next bounded executable boundary:** scoped read-only Tool inspection on the
original ToolCall and ToolResult callbacks.

Borrow the existing `specs` vector for the originating provider invocation.
Tool-stage visible() must mean explicit inspection scope intersected with those
actual declarations and current allows_bound; Prompt keeps its prospective
Toolset/mask semantics. Original authority-segment reprojection already replaces
specs before later model work. No new owner, cache or retention table is needed.

Keep visibility mutation Prompt-only. Tool-stage dispatch must neither probe nor
provide tool_visibility_scope: a Hook may handle Tool events and separately
declare a Prompt mutation capability. Generic/direct/auxiliary dispatch remains
unavailable. Qualify a real owner-authored policy that requires a declared
companion capability before permitting a proposed Tool call, including a Prompt
restriction that leaves the companion callable but undeclared. A denied batch
must retain zero intents/effects; a ToolResult projection must preserve its
factual receipt and original result budget. Current revocation still wins.

Tool invocation (`call`) remains a separate open gate. Prompt preparation occurs
before original journal admission and TurnMachine creation; even post-admission
does not authorize arbitrary nested batches. A later invocation consumer must
reuse original prepare_tool → acknowledged ToolStarted → intent_recorded →
current authority → start_effect → factual settlement, with original causal
limits, cancellation and execution ownership. Do not call `Tool::execute` as a new effect path or add a second ledger.

General visibility replacement, wider role ports, complete invocation scopes/
causal budgets and Process ABI3 remain open. ABI2 cannot accept nested ctx calls.
No existing request-cache or mutable Extension State consumer was found; do not
manufacture one to close those gates.

Independent auxiliary selection, admitted old/new overlap, continuation/State
retirement, State values/CAS/migration, broader Route/Context, pipeline/controller
Strategy and full HP-1–3/V1–V7 remain open. Pinned Rust 1.98.1 and broader
workspace/platform/performance qualification remain untested.

### Signed Prompt visibility and native Tool callback inspection — 2026-11-30

**Entry commit:** `cf510a25f01dc11dc2587a932a051582eb5b7e4e`
(`feat(harness): restrict native prompt tool visibility`), exact parent
`08970703e95431b8c262431ffa5d11589de02976`; author time
**2026-11-30 03:39:00 +08:00**. All 21 owned hashes matched the prior 17-test
checkpoint. Exact tree, configured SSH signature and expected-parent publication
verified; unrelated staging stayed opaque. No fetch or push. Main is 20 ahead /
0 behind locally recorded origin/main at `f33c8c29219836ad76092e8ccc7b71d10bfed8f7`.

**Delivered after commit, uncommitted:**

- A crate-private Copy NativeToolDeclarations distinguishes prospective Prompt
  selection/mask from a borrowed actual originating invocation ToolSpec slice.
  NativeToolInspection's public shape stays unchanged. Its Tool-stage visible
  intersects actual declarations, explicit metadata scope and current allows_bound;
  empty declarations stay empty. registered/callable retain independent semantics.
- Original Agent ToolCall and both serial/parallel ToolResult callbacks borrow
  the existing specs vector. Original authority-segment reprojection replaces
  specs/evidence together before later model work. No new owner, cache or registry.
- Dispatch verifies actual event kind, rather than only stage. Tool callbacks
  never probe tool_visibility_scope and receive no mutation port. Prompt keeps its
  existing separately authorized restriction. Generic/auxiliary/Step/observation
  dispatch remains absent; original owner/registration proof and callback
  timeout/panic/cancellation/continuation handling remain.
- ToolCall remains after original whole-batch declaration/authority/argument
  validation and before intents/effects. ToolResult remains after factual receipts;
  parallel execution seals every wave receipt before any result Hook.
  Original result budgets and current publication authority remain in place.
- The real companion policy requires a declared companion before allowing proposed
  a/b Tools. Prompt hides only that companion while original grants remain valid.
  Exact intended-verdict markers prove the metadata-driven veto ran for both
  declared proposals; no Tool intent/effect occurs. A separately granted hidden
  registration remains outside the explicit inspection scope.
- Fresh preparation restores the companion. Serial and actual two-read-wave
  execution redact model-visible outputs while factual receipts remain unchanged.
  Oversized projection passes the general Hook ceiling but fails the original
  per-call ceiling. Availability revocation after an await stops publication,
  preserves completed receipts and permits no later model call. Current reads
  also reflect temporary revocation/restoration during ToolCall.
- No public input/context field, invocation grant, Store schema, wire/Process ABI,
  manifest, lockfile or dependency change. Exact unchanged components, original
  CAS/replay/admission, fixed-first order and self-MCP busy refusal remain.

**Focused validation — Rust/Cargo 1.95.0, locked/offline:**

| Boundary | Exact command/filter | Result |
|---|---|---|
| Native inspection/visibility and dispatch modes | `cargo test -p aw-agent-core --no-default-features --lib --locked --offline native_tool_ -- --test-threads=1` | 4 passed |
| Original Hook chain, observation, recursion, Defer and scopes | Same core lib command with `hooks::tests::` | 6 passed; two overlap above |
| Original typed instruction scopes, bounds and deadline | Same core lib command with `instructions::tests::` | 6 passed |
| Actual Tool callback companion policy, serial/parallel receipts and publication | `cargo test -p aw-agent-core --no-default-features --test parallel_read_waves --locked --offline scoped_tool_hooks_use_actual_declarations_and_preserve_receipts -- --exact --test-threads=1` | 1 passed, final source recompiled |
| Existing post-effect refusal and factual receipts | Same integration command with `post_read_hook_veto_does_not_erase_completed_effect_receipts_or_call_model` | 1 passed |
| Existing Toolset/visibility/evidence/effect boundary | Same integration command with `native_toolset_restricts_declarations_without_creating_or_revoking_grants` | 1 passed |
| Native activation, Store authority and exact restart | `cargo test -p aw-host --no-default-features --features harness,service --test harness_admission --locked --offline frozen_native_activation_drives_original_turns_and_recovers_exact_provenance -- --exact --test-threads=1` | 1 passed |
| Original shared/attached/MCP driver | `cargo test -p aw-cli --no-default-features --features mcp-server,client --lib --locked --offline agent_lifecycle::driver_tests::original_root_driver_coalesces_wakes_and_detaches_without_cancelling_work -- --exact --test-threads=1` | 1 passed |

**19 distinct tests pass:** scope/dispatcher 8, instruction 6, core scenarios 3,
native activation 1 and original driver 1. Overlapping filters and reruns are
not counted twice. Prior visibility qualification is signed, not recounted.

Strict/build checks all pass:

```sh
cargo clippy -p aw-agent-core --no-default-features --lib --locked --offline --no-deps -- -D warnings
cargo clippy -p aw-agent-core --no-default-features --features routing,planner,reviewer --lib --locked --offline --no-deps -- -D warnings
RUSTFLAGS='-D warnings' cargo check -p aw-host --no-default-features --features harness --lib --locked --offline
RUSTFLAGS='-D warnings' cargo check -p aw-host --no-default-features --features service --lib --locked --offline
RUSTFLAGS='-D warnings' cargo check -p aw-host --no-default-features --features harness,service --lib --locked --offline
cargo check -p aw-cli --bin aw --locked --offline
cargo check -p aw-cli --bin aw --no-default-features --features minimal --locked --offline
cargo check -p aw-agent-kernel --no-default-features --features alloc --locked --offline
```

Minimal retains only configured_agent_options/local_provider_account warnings.
Normal dependency names checked with `cargo tree -p <package>
--no-default-features --features <feature> -e normal --prefix none --format '{p}'
--locked --offline`: host+harness 94, CLI+minimal 249, kernel+alloc 1.
Host/minimal exclude aw-store/rusqlite/libsqlite3-sys; kernel additionally excludes
tokio/aw-agent-core. All six Rust paths pass edition2021 rustfmt with
skip_children=true; owned whitespace and manifest/lockfile checks pass.

**Review:** independent source review verified all three original callback seams,
whole-batch fences, all-wave receipt persistence, original publication budgets,
current authority and segment reprojection. One test-proof gap was corrected:
an assertion panic inside ToolCall can become ordinary denial. Intended-policy
markers immediately before the companion veto now prove that specific branch
ran for a and b. A queued intermediate rerun was not used as final proof because
edit/build ordering was uncertain; a fresh run explicitly recompiled final source
and passed. No production failure or remaining review blocker was found.

Owned durable jobs completed; stdout/stderr fully consumed and ACKed:

| Job | Result |
|---|---|
| `7c07a0c3-aa03-4398-a6c1-2d8105a324df` | Signed exact entry commit |
| `51c08acb-9476-4055-9b67-5eec1f260e30` | 15 distinct core/instruction/driver tests and all strict/build checks passed |
| `6af49ad5-023e-4c05-95d9-93608f598d2b` | Three core integration scenarios passed |
| `39a3dc52-9eae-4d0e-9c24-66a4bf67c48d` | Callback-entry proof rerun passed |
| `3241b3b9-0f3f-4bcf-a77e-2ea5a63bf1d0` | Intermediate queued rerun passed; not final proof |
| `5cbe160f-9df3-4f14-bf44-dd17510d917b` | Final intended-verdict proof recompiled and passed |
| `0c6b8ad1-6cbb-4667-a8e4-36a31623f711` | Native activation/restart passed |

**Owned checkpoint:** 13 tracked paths, unstaged, owned index empty; no new files.
Six Rust: core src/{agent,extension,hooks,instructions,tool}.rs and
tests/parallel_read_waves.rs. Seven existing docs: live-plan
README/TODO/API_AND_PROTOCOLS/FOUNDATIONS plus CURRENT_HANDOFF/FULL/NEXT.

Product 0.15.0 and Store71/conditional archive5/replica6/JSONL2/portableAW2 remain.
Full handoff §12 and Appendix A are byte-identical to entry HEAD. No second
commit/push, tag, release, deploy, history rewrite or new worktree.
UX/staging, unrelated work and frozen physical Sandbox remain preserved.

**Next bounded executable boundary:** scoped read-only Tool inspection for an
existing native ContextProgram, with a capability-aware context recipe as the
real consumer.

ContextInput already borrows the original prompt, identity and authorized
pending ContextBlocks. Add a default-absent ContextProgram::tool_scope and a
read-only tools accessor on that existing input. Reuse original
NativeToolInspectionHost in Prompt mode with the retained Toolset and no mask;
Context evaluation precedes Prompt Hooks, so visible is prospective, never a
claim about final provider declarations. No mutation or invocation port belongs
in this slice.

Validate exact owner/registrations at fixed builder/fresh-execution configuration,
selected FrozenHarnessInstallation::with_context_program preparation before CAS,
retained Context in unchanged replacement, and each callback. Scope-getter panic
handling must be explicit; the existing context_program::project catch protects
authored project construction/polling,
not an earlier getter. Preserve original timeout/cancellation and current
authority checks. Propagate selected preparation failure through original host
initial/restoration and activation paths rather than publishing invalid custody.

Extend an existing native Context scenario: choose/order/prefix already captured
Tool-specific documentation according to current scoped callable/selected Tools.
Assert actual model context and original selected/discarded/prefix evidence;
cover default absence, foreign/stale scope refusal, revocation across await and
fresh original-owner captures after restart. Retain original ContextFlow capture,
admission and source authority; later authority segments reuse admitted Context
without rerunning the recipe. No new source lookup, registry, cache or ledger.

Native Tool invocation remains a separate open gate. Prompt preparation precedes
journal admission and TurnMachine creation; ToolCall is inside original
whole-batch validation, and ToolResult follows factual settlement. Adding a
borrowed field to owned Clone ToolContext would require a separate audit of
detached operation custody. An eventual call consumer must reuse original prepare_tool →
acknowledged ToolStarted → intent_recorded → current authority → start_effect →
factual settlement, with original causal limits, cancellation and execution
ownership. Do not add a direct Tool::execute path or a second ledger.


Source seams for that next slice: core context_program.rs ContextInput,
ContextProgram and project; AgentBuilder::build, fresh_execution_identity and
prepare_provider_projection; core harness.rs with_context_program and retained
replacement preparation; host service/harnesses.rs initial/restoration and
activate_installed_inner. Existing context_program tests and the native
context-selection/activation scenarios provide real consumers. Reuse existing
ContextFlow selected/discarded/prefix checks only when needed; no storage change.

General visibility replacement, wider role ports, complete invocation scopes/
causal budgets and Process ABI3 remain open. ABI2 cannot accept nested ctx calls.
No existing request-cache or mutable Extension State consumer was found; do not
manufacture one to close those gates.

Independent auxiliary selection, admitted old/new overlap, continuation/State
retirement, State values/CAS/migration, broader Route/Context, pipeline/controller
Strategy and full HP-1–3/V1–V7 remain open. Pinned Rust 1.98.1 and broader
workspace/platform/performance qualification remain untested.

### Signed Tool callback inspection and scoped ContextProgram consumer — 2026-11-30

**Entry commit:** `9477781d702d843212f96758ccfbcc6ca8508109`
(`feat(harness): inspect tools in native tool callbacks`), exact parent
`cf510a25f01dc11dc2587a932a051582eb5b7e4e`; author time
**2026-11-30 04:12:27 +08:00**. All 13 owned hashes matched the prior 19-test
checkpoint. Exact tree, configured SSH signature and expected-parent publication
verified; unrelated staging stayed opaque. Main 21 ahead / 0 behind locally recorded
origin/main at `f33c8c29219836ad76092e8ccc7b71d10bfed8f7`; no fetch/push.

**Delivered after commit, uncommitted:**

- Default-absent ContextProgram::tool_scope supplies an exact original
  ToolSelection. Existing ContextInput privately holds optional borrowed
  NativeToolInspection and exposes tools(); no mutation or invocation port.
- Builder and fresh execution check fixed scope. Selected with_context_program
  now returns Result<Self> before binding CAS; original host initial/restoration
  and activation paths propagate refusal. Common preparation checks the current
  effective Context before retaining it. A getter that becomes invalid refuses
  replacement too until restored; no alternate recovery API or project execution.
- Existing project dispatch uses the same panic-caught getter at callback entry,
  validates original scope and lends Prompt-mode registry/actor/policy/gate/
  Toolset inspection without a mask. Generic dispatch clears inspection without
  probing scope; invocation-mode hosts refuse. Original project panic/deadline/
  cancellation handling remains.
- visible is prospective before Prompt Hooks. Recipes still select/order/prefix
  originally captured authorized blocks under original full-set capture,
  selected/discarded/prefix evidence and current source authority. Later segments
  retain admitted Context without reevaluation; no source lookup or new ledger.
- Core coverage proves A/B guidance, explicit disclosure versus granted hidden
  Tools, live availability after await, default absence, foreign/getter-panic
  refusal, selected/retained preflight and exact Arc/custody retention.
- Native Context R1/R2 use an identical 15-byte policy but empty/probe disclosure
  scopes. Actual R2 context is compact with [15] evidence; restored R1 is full
  with NULL prefix metadata. Original ContextFlow supplies both existing Turns'
  attachments. An independently stale empty Context capture refuses with all
  other captures fresh; native_probe remains registered and ungranted.

**Focused validation — Rust/Cargo 1.95.0, locked/offline:**

| Boundary | Exact command/filter | Result |
|---|---|---|
| Context projection, scopes, current authority, original admission/cancel | `cargo test -p aw-agent-core --no-default-features --lib --locked --offline context_program::tests:: -- --test-threads=1` | 6 passed |
| Original native Context/Route staging and custody | Same core lib command with `agent::native_context_tests::` | 2 passed |
| Original full pending-set authority | `cargo test -p aw-store --no-default-features --test context_flow --locked --offline context_program_admission_rejects_invalid_or_changed_pending_selection -- --exact --test-threads=1` | 1 passed |
| Atomic disposal and retained selection evidence | Same Store command with `context_subset_disposal_is_atomic_and_preserves_selected_evidence` | 1 passed |
| Native metadata-driven context, Store evidence, activation/restart | `cargo test -p aw-host --no-default-features --features harness,service --test harness_admission --locked --offline frozen_native_activation_drives_original_turns_and_recovers_exact_provenance -- --exact --test-threads=1` | 1 passed; final source recompiled |
| Original shared/attached/MCP driver | `cargo test -p aw-cli --no-default-features --features mcp-server,client --lib --locked --offline agent_lifecycle::driver_tests::original_root_driver_coalesces_wakes_and_detaches_without_cancelling_work -- --exact --test-threads=1` | 1 passed |

**12 distinct tests pass.** Reruns are not counted twice. Prior Tool callback
qualification is signed, not recounted.

Strict/build checks pass:

```sh
cargo clippy -p aw-agent-core --no-default-features --lib --locked --offline --no-deps -- -D warnings
cargo clippy -p aw-agent-core --no-default-features --features routing,planner,reviewer --lib --locked --offline --no-deps -- -D warnings
RUSTFLAGS='-D warnings' cargo check -p aw-host --no-default-features --features harness --lib --locked --offline
RUSTFLAGS='-D warnings' cargo check -p aw-host --no-default-features --features service --lib --locked --offline
RUSTFLAGS='-D warnings' cargo check -p aw-host --no-default-features --features harness,service --lib --locked --offline
cargo check -p aw-cli --bin aw --locked --offline
cargo check -p aw-cli --bin aw --no-default-features --features minimal --locked --offline
cargo check -p aw-agent-kernel --no-default-features --features alloc --locked --offline
```

Minimal retains only configured_agent_options/local_provider_account warnings.
Normal dependency names checked with `cargo tree -p <package>
--no-default-features --features <feature> -e normal --prefix none --format '{p}'
--locked --offline`: host+harness 94, CLI+minimal 249, kernel+alloc 1.
Host/minimal exclude aw-store/rusqlite/libsqlite3-sys; kernel additionally excludes
tokio/aw-agent-core. All five Rust paths pass edition2021 rustfmt with
skip_children=true; owned whitespace and manifest/lockfile checks pass.

**Review/correction:** independent source review found no remaining blocker.
It identified the conservative current-getter replacement behavior, now explicit
and tested. The host consumer was strengthened so metadata alone chooses full
versus compact text under the same policy. That refinement reused a manual-summary
request ID across two original ContextFlow plans; the existing idempotency check
correctly refused it. The helper now derives distinct manual-artifact request IDs
from existing attachment request IDs. No validator changed; final source recompiled and passed.

Owned durable jobs completed; stdout/stderr fully consumed and ACKed:

| Job | Result |
|---|---|
| `b567df95-f589-43a2-a7e4-d590e2d9f6ea` | Signed exact entry commit |
| `b57c3e36-348c-470e-a740-bdd0e3a3686f` | Nine core/staging/driver tests and all strict/build checks passed |
| `2cf210a8-579f-4abe-a0c8-bf10324efff5` | Two original Store regressions passed |
| `45a2843e-95ad-4271-868c-cef3d59acba2` | Initial host consumer passed |
| `e810ab26-f2e3-4c5f-8f1c-0040eecf6c00` | Refined fixture request-ID collision, correctly refused |
| `fcee9ac9-a5cd-4da8-8409-661f0e77de42` | Definitive metadata-driven host scenario recompiled/passed |

**Owned checkpoint:** 12 tracked paths, unstaged, owned index empty; no new files.
Five Rust: core src/{agent,context_program,harness}.rs; host
src/service/harnesses.rs and tests/harness_admission.rs. Seven existing docs:
live-plan README/TODO/API_AND_PROTOCOLS/FOUNDATIONS plus CURRENT_HANDOFF/FULL/NEXT.

No manifest/lockfile/dependency, Store/schema, wire or Process ABI change.
Product 0.15.0 and Store71/conditional archive5/replica6/JSONL2/portableAW2 remain.
Full handoff §12 and Appendix A are byte-identical to entry HEAD. No second
commit/push, tag, release, deployment, history rewrite or new worktree.
UX/staging, unrelated work and frozen physical Sandbox remain preserved.

**Next bounded step:** settle a native Tool operation capability against an
existing owner-backed peer operation before exposing a generic call API.

Start with JobRuntime::payload_read_authorized/live_auxiliary_tool in
crates/aw-tools-adapter/src/job_runtime.rs and ToolContext::authorize_peer_tool
in core tool.rs. These already use the current exact ToolBindingAuthority binding
and live Actor Envelope. Audit the real jobs_get optional-tail/jobs_read consumer
and choose the narrow read capability, if its existing lifetime/authority contract
can be retained. Then consider ACK/Finish only through existing
with_control_commit, with_revalidated_binding and with_peer_tool_commit, original
control replay/fingerprints and factual uncertainty handling.

Resolve invocation identity, Session/branch and execution-owner binding, scope
generation, cancellation/deadline and causal/resource limits against original
current_host/current_host_for_admission, runner and JobManager custody. Metadata
scope and a peer grant check alone do not authorize an arbitrary Tool execution.
Original source-authority Graph admission provides another existing specialized
pattern; it is not a generic nested-call permit.

No safe generic ctx.tools.call admission seam has been established. Prompt
precedes journal admission/TurnMachine; ToolCall is whole-batch preflight and
ToolResult follows settlement. ToolContext is owned/Clone and retained by existing
Process/Graph work; AuxiliaryExecutor has no original ToolRegistry/ToolPolicy
borrow. Do not copy the borrowed inspection port into either, call Tool::execute
directly, or create a second scope/execution ledger to bridge this gap. Any eventual
call must retain original intent-before-effect, current authority, causal limits,
cancellation and factual settlement. This is an explicit next design gate, not
an implemented invocation capability.


Read the DL-200 Typed ToolRegistry/runtime ctx.tools contract and Process
Extension scope/re-entry rules, plus live-plan API_AND_PROTOCOLS typed host-port
boundaries and §10. Existing peer lifetime/authority tests should be selected only
after choosing the operation; do not run a broad matrix as a substitute for that
decision. Independent policy-guardian/delegated selection remains open.

General visibility replacement, wider role ports, complete invocation scopes/
causal budgets and Process ABI3 remain open. ABI2 cannot accept nested ctx calls.
No existing request-cache or mutable Extension State consumer was selected.

Independent auxiliary selection, admitted old/new overlap, continuation/State
retirement, State values/CAS/migration, broader Route/Context, pipeline/controller
Strategy and full HP-1–3/V1–V7 remain open. Pinned Rust 1.98.1 and broader
workspace/platform/performance qualification remain untested.

### Signed ContextProgram inspection and finite Job payload-read lifetime — 2026-11-30

**Entry commit:** `3486a5affa91b9c6a8b657d1aee9619b68c76faf`
(`feat(harness): expose scoped tools to context programs`), exact parent
`9477781d702d843212f96758ccfbcc6ca8508109`; author time
**2026-11-30 04:42:29 +08:00**. All 12 owned hashes matched the prior 12-test
checkpoint. Exact tree, configured SSH signature and expected-parent publication
verified; unrelated staging stayed opaque. Main 22 ahead / 0 behind recorded
origin/main at `f33c8c29219836ad76092e8ccc7b71d10bfed8f7`; no fetch/push.

**Delivered after commit, uncommitted:**

- Private JobPayloadRead borrows original JobRuntime/ToolContext and retains
  existing namespace generation, JobHost Arc, Job ID and exact jobs_read snapshot.
  Scope/owner/invocation-and-causal-cancellation, exact peer, live Actor and
  original producer checks precede repeated peer and scope/cancellation checks.
- The capability retains no runtime/authority guard between Actor and producer
  checks; original owner locking remains. The second binding check follows
  producer availability because the original Agent Graph Tool can change authority.
  Revoke/regrant and A→B→A replacement cannot renew an already-captured read.
- Canonical finite jobs_read keeps the capture across waits and projection, then
  checks after complete bounded ToolOutput validation before original delivery
  credit. Original rendering, raw byte accounting and JobManager remain.
- Process status tails share the boundary without minting credit. Default denied
  tails retain their marker, explicit denied tails refuse; cancellation/protocol
  errors propagate. Closing still permits retained-result inspection.
- ACK/Finish, control replay/fingerprints, producer plans and factual uncertainty
  remain on original paths. The final read check and delivered-prefix recording
  remain separate; no new atomic disclosure transaction is claimed.
- This is internal canonical finite-read support, not a generic Tool call, Hook
  port or detached-ToolContext expiration contract. Agent-history and legacy
  job_output paths remain outside this slice; no new owner/scope table/ledger.

**Regression evidence and corrections:**

All three new finite_payload_ tests compiled and failed against the old production
source (0 passed / 3 failed). The scope A→B→A and jobs_read revoke/regrant cases
returned retained secret bytes; an already-cancelled observer also received output.
The final tests require refusal and inspect original JobManager delivered-prefix/
ACK proof. They additionally cover live-gate cancellation, cancelled causal scope
with parent still live, fresh independent grant/read and post-close inspection.

The first post-fix run passed all three, then an existing Process-tail fixture
failed before Job creation: AW_BASH was unset and neither /bin/bash nor
/usr/bin/bash exists on this host. Rerunning with the fixture's existing AW_BASH
input set to the observed executable below passed. No fixture source change,
receipt parser change or production workaround was made. Source review moved the
second peer revalidation after original producer availability callbacks. The
definitive run explicitly recompiled that final source.

**Focused validation — Rust/Cargo 1.95.0, locked/offline:**

Shell fixtures used:

```sh
AW_BASH=/nix/store/9g53s4a9kv7k5xbfjhyaxjymgw62di6r-bash-interactive-5.3p9/bin/bash
```

All tests use
`cargo test -p aw-tools-adapter --no-default-features --lib --locked --offline <filter> -- --test-threads=1`.
Individual filters below include the `job_tools::tests::` prefix and add
`--exact`; module filters do not.

| Filter | Result |
|---|---|
| `finite_payload_` | 3 passed |
| `job_tools::tests::jobs_get_tail_requires_independent_live_read_envelope` | 1 passed |
| `job_tools::tests::revoking_read_during_stream_wait_prevents_secret_delivery_or_credit` | 1 passed |
| `job_tools::tests::finite_jobs_read_only_credits_the_final_bounded_page` | 1 passed |
| `job_tools::tests::finite_jobs_read_waits_for_bytes_then_eof_without_ack` | 1 passed |
| `job_tools::tests::finite_job_wait_cancellation_does_not_cancel_the_underlying_process` | 1 passed |
| `job_tools::tests::finite_job_namespace_is_single_agent_audience_and_actor_bound` | 1 passed |
| `jobs_tools::delivery_tests::` | 3 passed |

**12 distinct tests passed.** Reruns are not counted twice. Prior ContextProgram,
Store, host feature and original-driver qualification is signed, not recounted.

Strict/build checks passed:

```sh
cargo clippy -p aw-tools-adapter --no-default-features --lib --locked --offline --no-deps -- -D warnings
cargo check -p aw-cli --bin aw --locked --offline
cargo check -p aw-cli --bin aw --no-default-features --features minimal --locked --offline
cargo check -p aw-agent-kernel --no-default-features --features alloc --locked --offline
```

Minimal retains only configured_agent_options/local_provider_account warnings.
Normal dependency names checked with `cargo tree -p <package>
--no-default-features --features <feature> -e normal --prefix none --format '{p}'
--locked --offline`: host+harness 94, CLI+minimal 249, kernel+alloc 1.
Host/minimal exclude aw-store/rusqlite/libsqlite3-sys; kernel additionally excludes
tokio/aw-agent-core. All three Rust files pass edition2021 rustfmt;
scoped whitespace, historical handoff and manifest/lock checks pass.

Independent source review found no blocker; public lifetime and atomic-disclosure
limits are explicit. All owned durable-job stdout/stderr were consumed and ACKed:

| Job | Result |
|---|---|
| `bd0e57eb-d530-4c3f-892b-b940a04ab9b3` | Signed exact entry commit |
| `9119cfea-3295-48dd-abc9-51a8d96c93c3` | All three new regressions failed against old production |
| `9ce00d92-2fc0-4644-b478-fe5c9df4793a` | New three passed; existing shell prerequisite missing |
| `f9182629-cfb2-4c74-b878-2f960537b637` | Strict adapter and CLI/kernel checks passed |
| `ade899ee-9d54-40f4-b11c-2db99be9d7ea` | Definitive final-source 12-test pass with observed AW_BASH |

**Owned checkpoint:** 10 tracked paths, unstaged, owned index empty; no new files.
Three Rust: adapter src/{job_runtime,jobs_tools,job_tools}.rs. Seven existing docs:
live-plan README/TODO/API_AND_PROTOCOLS/FOUNDATIONS plus CURRENT_HANDOFF/FULL/NEXT.
No manifest/lock/dependency, Store/schema, wire or Process ABI change.
Product 0.15.0 and Store71/conditional archive5/replica6/JSONL2/portableAW2 remain.
Full handoff §12 and Appendix A are byte-identical to entry HEAD. No second
commit/push, tag, release, deployment, history rewrite or new worktree.
UX/staging, unrelated work and frozen physical Sandbox remain preserved.

**Next bounded step:** extract the existing finite JobsKind::Read operation into
one typed original-owner helper, shared by JobsTool and an actually admitted
native Tool consumer. Start after Agent-history routing and finite-field
validation; retain host.resolve_job_ref, job_profile.resolve_read_page,
ToolContext.extended_result_budget, stream_for/conditional_snapshot/
wait_for_output, graph_result_page/render_output_page, complete output validation
and original record_delivered_output. Reuse OutputPosition, OutputStream,
OutputPage and SerializedResultBytes; retain JobPayloadRead across the operation.

Keep Agent-history routing and transport parsing with their original owners.
No public signature or native callback port is selected yet. Establish the real
admitted ToolContext, lifetime and root resource limits before exposing one.
The internal borrow does not expire every cloned/detached ToolContext on callback
completion. Prompt precedes admission, ToolCall is whole-batch preflight and
ToolResult follows settlement; none supplies a generic nested Tool admission slot.

ACK/Finish remain on original with_control_commit, exact authority/Actor commit,
control replay/fingerprints and factual uncertainty paths. Do not broaden them
while extracting reads. No direct Tool::execute shortcut, duplicate ledger,
Hook Job port or generic ctx.tools.call. Wider role ports, complete invocation
scopes/causal limits and Process ABI3 remain open.

General visibility replacement, broader roles/Route/Context, pipeline/controller
Strategy, State values/CAS/migration, independent auxiliary selection, admitted
old/new overlap, continuation/State retirement and full HP-1–3/V1–V7 remain open.
Pinned Rust 1.98.1 and broader workspace/platform/performance checks remain
unqualified.

### Signed finite-read lifetime and typed native operation — 2026-11-30

**Entry commit:** `90c3ff9d23487b6e24e41f96de637799d7bf969b`
(`fix(jobs): retain exact payload read lifetime`), exact parent
`3486a5affa91b9c6a8b657d1aee9619b68c76faf`; author time
**2026-11-30 08:36:00 +08:00**. All ten owned hashes matched the prior twelve-test
checkpoint. Exact tree, configured SSH signature and expected-parent publication
verified; unrelated staging stayed opaque. Main 23 ahead / 0 behind recorded
origin/main at `f33c8c29219836ad76092e8ccc7b71d10bfed8f7`; no fetch/push.

**Delivered after commit, uncommitted:**

- Public finite_job_read exports FiniteJobRead<'a>, JobReadEncoding and original
  OutputPosition/OutputStream. new(reference) defaults to natural view, offset0,
  configured raw-page size, text and no wait. JobRuntime::read_finite borrows
  original ToolContext and returns existing ToolOutput without JSON dispatch.
- The semantic operation validates bounded reference, configured raw page and
  wait, Tail+wait and Graph-root constraints, and original captured serialized
  budget. Original renderer, Graph projection, stream/status waits and selection
  move into one leaf; Get/ACK reuse shared helpers.
- JobsTool retains Agent-history routing and wire parsing, then passes the host
  captured before the router await into the shared private entry. Native entry
  captures its own original host. No namespace retargeting across that await.
- Existing JobPayloadRead remains through waits/projection, complete result
  validation and final authority check before original delivered-prefix credit.
  Successful native return certifies that caller's received bytes, not later
  model disclosure. Reading never ACKs; original Control effects are unchanged.
- Public integration code runs original Agent::prompt with configured batch and
  an independently registered native Tool. Source-bearing ToolStarted is
  acknowledged before native entry. The 512-byte registration ceiling bounds
  base64 output and exact raw credit; excess bytes cannot be ACKed.
- Four typed requests refuse before delivery: zero raw page, page above profile,
  wait above narrowed profile, Tail+wait. Independent jobs_read revocation
  refuses despite the wrapper grant; original Interrupted/no-output/failed-Turn
  facts remain. Fresh grant permits another read. Ready data accepts the actual
  configured 2,000 ms wait and rejects 2,001 ms.

**Focused validation — Rust/Cargo 1.95.0, locked/offline:**

Shell fixtures used the observed executable through their existing AW_BASH input:
`/nix/store/9g53s4a9kv7k5xbfjhyaxjymgw62di6r-bash-interactive-5.3p9/bin/bash`.

Library tests use
`cargo test -p aw-tools-adapter --no-default-features --lib --locked --offline <filter> -- --test-threads=1`.
Individual fully qualified filters add `--exact`; module filters do not.

| Filter | Result |
|---|---|
| `finite_payload_` | 3 passed |
| `job_tools::tests::jobs_get_tail_requires_independent_live_read_envelope` | 1 passed |
| `job_tools::tests::revoking_read_during_stream_wait_prevents_secret_delivery_or_credit` | 1 passed |
| `job_tools::tests::finite_jobs_read_only_credits_the_final_bounded_page` | 1 passed |
| `job_tools::tests::finite_jobs_read_waits_for_bytes_then_eof_without_ack` | 1 passed |
| `job_tools::tests::finite_job_wait_cancellation_does_not_cancel_the_underlying_process` | 1 passed |
| `job_tools::tests::finite_job_namespace_is_single_agent_audience_and_actor_bound` | 1 passed |
| `job_tools::tests::unknown_journal_get_returns_promptly_and_read_wait_does_not_claim_eof` | 1 passed |
| `job_tools::tests::late_attached_graph_result_wakes_reader_and_only_credits_delivery` | 1 passed |
| `job_tools::tests::unified_jobs_read_omitted_limit_uses_shared_page_default` | 1 passed |
| `jobs_tools::delivery_tests::` | 3 passed |

Public native consumer:

```sh
cargo test -p aw-tools-adapter --no-default-features --test finite_job_read --locked --offline -- --test-threads=1
```

**16 distinct tests passed:** fifteen library regressions and one public native
consumer. Reruns are not counted twice; prior Store/host-driver qualification
remains signed and was not rerun for this adapter-only change.

Strict/build checks passed:

```sh
cargo check -p aw-tools-adapter --no-default-features --lib --locked --offline
cargo clippy -p aw-tools-adapter --no-default-features --lib --locked --offline --no-deps -- -D warnings
cargo check -p aw-cli --bin aw --locked --offline
cargo check -p aw-cli --bin aw --no-default-features --features minimal --locked --offline
cargo check -p aw-agent-kernel --no-default-features --features alloc --locked --offline
```

Minimal retains only configured_agent_options/local_provider_account warnings.
Normal dependency names checked with `cargo tree -p <package>
--no-default-features --features <feature> -e normal --prefix none --format '{p}'
--locked --offline`: host+harness 94, CLI+minimal 249, kernel+alloc 1.
Host/minimal exclude aw-store/rusqlite/libsqlite3-sys; kernel additionally excludes
tokio/aw-agent-core. All four Rust files pass edition2021 rustfmt with
skip_children=true; scoped whitespace, manifest/lock and historical-map checks pass.

**Fixture corrections:** the first public test expected an error ToolOutput;
the original Agent instead retained an Interrupted ToolFinished with no output
and a failed Turn. The assertion now checks those factual outcomes. The next
fixture tried a 60,000 ms wait profile; original AW LocalToolLimits correctly
refused widening its built-in ceiling. A narrowed 2,000 ms profile now proves the
typed operation uses actual host configuration. No production error handling,
limit, authority or validation rule was weakened. The final test recompiled and passed.

Independent source review found no blocker. All owned durable-job stdout/stderr
were consumed from offset zero and ACKed:

| Job | Result |
|---|---|
| `06649718-4f78-4fb5-8c84-e64260be7113` | Signed exact entry commit |
| `91edaa37-9b1f-4f98-8d46-958c84c78dd1` | Initial adapter library check passed |
| `90783118-2e9e-4774-ab46-7a4102033463` | Native fixture error-output assumption failed |
| `1573afdf-3a1a-425b-ab68-bc1c000107d1` | Original AW wait ceiling refused widened fixture |
| `874f0511-b473-4716-ae75-2a90987d6ad7` | Final public native test passed |
| `5d34be8f-aeda-466c-933f-3a58a23c62c8` | Fifteen library tests and strict/build checks passed |

**Owned checkpoint:** eleven paths, owned index empty. Nine tracked modifications:
adapter src/{jobs_tools,lib}.rs and seven existing docs. Two new untracked files:
adapter src/finite_job_read.rs and tests/finite_job_read.rs. The signed runtime
lifetime implementation and its tests remain unchanged.

No dependency/manifest/lock, Store/schema, wire or Process ABI change.
Product 0.15.0 and Store71/conditional archive5/replica6/JSONL2/portableAW2 remain.
Full handoff §12 and Appendix A are byte-identical to entry HEAD. No second
commit/push, tag, release, deployment, history rewrite or new worktree.
UX/staging, unrelated work and frozen physical Sandbox remain preserved.

**Next bounded step:** qualify and extract typed Through-ACK through the original
Job owner, then handle Finish separately. Start with JobsKind::Ack,
JobRuntime::with_control_commit and JobManager::acknowledge_delivered_output.
Keep exact OutputOwner, contiguous delivered-prefix proof, monotonic ACK and
journal/transition fences. Require the original jobs_ack Control grant and
appropriate outer Tool effect admission; a Read wrapper must not describe this
mutation.

Before exposing it, bind the existing runtime host/generation and cancellation
through the original commit boundary. Preserve factual outcomes if physical
cleanup or receipt/provenance rendering fails after logical ACK: the current
manager can commit acknowledgment before cleanup returns an error, and the
adapter's broad Denied mapping must not imply proven no effect. Reuse existing
with_revalidated_binding/with_peer_tool_commit and post-entry uncertainty handling.

ACK does not use the Send/Cancel/Subscribe replay ledger. Reuse its original
idempotent manager receipt; do not add a second ledger for extraction. Finish's
all-target/known-terminal validation and physical cleanup need separate coverage.
Select existing Control revocation, post-effect gate, delivered-prefix and
journal-unknown tests only when implementing that mutation boundary.

Generic ctx.tools.call, Hook/Context invocation ports, callback-completion expiry,
complete root causal limits and Process ABI3 remain open. The typed read method
does not supply missing nested Tool admission to Prompt/ToolCall/ToolResult.

General visibility replacement, broader roles/Route/Context, pipeline/controller
Strategy, State values/CAS/migration, independent auxiliary selection, admitted
old/new overlap, continuation/State retirement and full HP-1–3/V1–V7 remain open.
Pinned Rust 1.98.1 and broader workspace/platform/performance checks remain
unqualified.

## 2026-11-30 checkpoint — typed finite Through-ACK

### Signed entry

- Signed `9db1145abcce328c48c7ade1f1046509d3d39a13`,
  `feat(jobs): expose typed finite reads through the original owner`.
- Exact parent `90c3ff9d23487b6e24e41f96de637799d7bf969b`;
  author time **2026-11-30 09:56:43 +08:00**.
- All eleven owned hashes matched the prior sixteen-test checkpoint. A temporary
  index selected exactly those paths; exact tree, configured SSH signature and
  expected-parent publication verified. Only owned real-index entries advanced.
  Unrelated staging remained opaque. No fetch/push or second commit.

### Current implementation

Public `finite_job_ack::FiniteJobAckThrough` and synchronous
`JobRuntime::ack_finite_through` use the original Control context, JobRuntime,
JobHost and JobManager. Fields are reference, optional view and absolute through;
the constructor selects the natural stream. JobsTool parses wire arguments and
delegates the offset-present branch with the host retained before router awaits.
Original provenance helpers moved unchanged into the shared leaf. Finish stays
on its original path.

The operation requires factual outer Control and independent exact jobs_ack
authority. It captures original generation/host and binding before Actor and
producer callbacks. At commit, original BindingAuthority/Actor serialization
encloses a nonblocking original runtime state guard. Exact generation, host,
scope, owner and invocation/causal cancellation are checked before the manager;
the guard remains through mutation. Contention refuses before effect, avoiding
waiting under authority against existing Graph admission's lock order.
Producer proof stays the original preflight, not a broader atomic grant fence.

The original manager still owns delivered-prefix proof, exact OutputOwner,
monotonic watermarks, idempotent replay and journal/transition fences. Its new
`OutputAckCommitted(OutputAck)` error distinguishes logical ACK followed by
failed physical cleanup. Adapter failures after ACK preserve commitment or
post-entry uncertainty, including mandatory provenance and serialized result
projection. Busy and journal uncertainty remain truthful Conflict outcomes.
No new owner, replay ledger, admission, schema, wire method or dependency.

### Executed focused validation

**13 distinct tests passed** (counts exclude retries):

| Group | Tests | Result |
| --- | ---: | --- |
| Original manager: cleanup-after-ACK, delivered-prefix proof, journal uncertainty | 3 | pass |
| New adapter: cancellation/namespace round trip, exact peer revoke/regrant, post-ACK factual outcomes | 3 | pass |
| Original exact policy commit, post-effect gate uncertainty, independent read/ACK Actor envelope | 3 | pass |
| Legacy start/list/get/output/ACK/cancel/restart | 1 | pass |
| Existing skipped-node Finish while a sibling runs | 1 | pass |
| Public native Through-ACK and signed finite-read consumer | 2 | pass |

Exact new test names:

- `filesystem::job_manager::tests::delivered_ack_cleanup_failure_preserves_committed_owner_watermark`
- `job_tools::tests::finite_ack_commit_rejects_cancelled_and_replaced_scopes`
- `job_tools::tests::finite_ack_keeps_exact_peer_grant_across_preflight_regrant`
- `job_tools::tests::finite_ack_post_commit_failures_preserve_factual_watermark`
- `admitted_native_ack_uses_original_credit_and_independent_control_authority`

The manager regression forces cleanup failure after valid delivery and checks the
factual committed receipt, retained watermark/bytes, unchanged retry and refusal
beyond proof. Adapter regressions cover A→B→A namespace replacement, invocation
and causal cancellation at commit, stale grant after regrant, post-effect gate
failure, committed projection failure and original wire delegation.

The external native consumer uses actual Agent::prompt and source-bearing
ToolStarted admission. It proves bounded delivery without ACK, Read-effect and
over-prefix refusal, partial ACK/replay, ACK after jobs_read revocation, separate
jobs_ack refusal and fresh-grant recovery. An interrupted Control creates the
original reconciliation requirement; after inspecting the unchanged manager
watermark, the test uses original journaled Agent::acknowledge_reconciliation
and verifies its note before continuing.

Two fixture corrections are recorded, not hidden: the first native run correctly
refused a later Turn until interrupted Control reconciliation; the first
projection test used a one-byte budget that correctly refused before effect.
The corrected projection case uses bounded 64-byte original Agent handles,
a valid 512-byte ACK budget and mandatory provenance too large for that budget.
It verifies ACK commitment and replay with a sufficient 4096-byte budget.
No runtime authority, recovery rule or limit was relaxed. An unused import left
by extraction was removed.

Executed checks, all `--locked --offline`:

- `cargo clippy -p aw-tools-adapter --no-default-features --lib --no-deps -- -D warnings`
- `cargo clippy -p aw-tools --no-default-features --features rw,async,durable,batch --lib --no-deps -- -D warnings`
- `cargo check -p aw-tools --no-default-features --lib`
- `cargo check -p aw-cli --bin aw`
- `cargo check -p aw-cli --bin aw --no-default-features --features minimal`
- `cargo check -p aw-agent-kernel --no-default-features --features alloc`

Rust/Cargo **1.95.0**. Minimal CLI retains only the existing
configured_agent_options/local_provider_account warnings. Dependency-tree cuts:
host+harness **94**, CLI+minimal **249**, kernel+alloc **1** unique package names.
Host/minimal exclude aw-store, rusqlite and libsqlite3-sys; kernel additionally
excludes tokio and aw-agent-core. No dependency or manifest changes.

All owned durable stdout/stderr were consumed before ACK:
`3febe062-5cb6-433d-b3fa-4b8eb064683b`,
`57943549-2fdb-4940-ba0f-fb1952b7a6fd`,
`f685141b-5f5c-491a-a34b-1079304eb61f`,
`fdb78e00-1617-444f-b373-7772259a42c0`,
`e7a9de45-9e1f-48b8-a5f4-16efa7e9ba9b`,
`b53700bc-5049-445b-948d-0508c0fa50bc`,
`b8c6b608-f597-409c-996e-4a1c7ba4e0dd`.
No remaining owned jobs. The two failed fixture runs above are included in that
consumed history; final focused runs passed.

### Git and remaining boundary

Main is **24 ahead / 0 behind** recorded origin/main
`f33c8c29219836ad76092e8ccc7b71d10bfed8f7`. Fourteen owned uncommitted paths:
twelve tracked modifications and two new Rust files, owned index empty.

Rust paths:

- `crates/aw-tools/src/filesystem/job_manager.rs`
- `crates/aw-tools-adapter/src/finite_job_ack.rs` (new)
- `crates/aw-tools-adapter/src/job_runtime.rs`
- `crates/aw-tools-adapter/src/job_tools.rs`
- `crates/aw-tools-adapter/src/jobs_tools.rs`
- `crates/aw-tools-adapter/src/lib.rs`
- `crates/aw-tools-adapter/tests/finite_job_ack.rs` (new)

Seven existing plan/handoff documents accompany the source. Owned rustfmt and
whitespace pass. The initial recursive rustfmt invocation produced no additional
tracked adapter source diffs; all later formatting used skip_children=true.
Signed finite-read source/test and Cargo manifests/lock remain unchanged.
Full handoff §12 through Appendix A retain their exact bytes. Product 0.15.0,
Store71/conditional archive5/replica6/JSONL2/portableAW2 remain unchanged.
No new worktree, UX/staging or frozen physical Sandbox change.

Next: qualify and extract typed Finish under original all-target owner/known-
terminal validation and namespace/cancellation/Control commit. Preserve factual
logical completion if later cleanup or projection fails; reuse existing owner
replay and journaled reconciliation. Generic Tool invocation, Hook/Context ports,
callback expiry, root causal limits, ABI3, independent auxiliary selection,
admitted old/new overlap, continuation/State retirement and full HP-1–3/V1–V7
remain open. Pinned Rust 1.98.1 and broader workspace/platform/performance checks
remain unqualified.

## 2026-11-30 checkpoint — comprehensive handoff consolidation

This turn changes documentation only. The new
[comprehensive handoff](../../archive/2026-q4/notes/AW-LIVE-HARNESS-FULL-COMPREHENSIVE-HANDOFF-2026-11-30.md)
and [copy-ready next-agent prompt](../../archive/2026-q4/notes/AW-LIVE-HARNESS-NEXT-AGENT-2026-11-30.md)
consolidate original AW design, the DL-200 specification/decision chain, all
143 retained archived plan records, all 50 exact live-harness commits and the
current native foundation. Current implemented behavior, proposed contracts,
historical qualification and remaining gates have separate explicit descriptions.

The history audit checks every full commit identity, order, Singapore author
timestamp and subject against first-parent Git history. All 50 commit objects
carry SSH signature headers; this is not a fresh cryptographic verification of
every signature. The old comprehensive handoff's 218 local links / 201 unique
targets resolve, and its archive inventory exactly matches the 143 retained
records. Three old source/index references have verified exact replacement Git
objects. Missing standalone early-phase documents and the unlocated off-repository
pre-rewrite bundle remain explicit limitations, not invented recovered history.

All fourteen entry hashes matched the preceding Through-ACK checkpoint. All seven
Rust files remain byte-identical; no runtime tests were rerun. The prior 13 distinct
tests, strict adapter/aw-tools cuts, CLI/kernel checks and dependency counts
94/249/1 remain the source qualification. The November 29 comprehensive document
is unchanged: whole-file SHA-256
`092d1f36c22965fac93be3294b53d0e6b132e6dee57ae5e1b0de0cca768aa26f`;
its original §12/Appendix A block remains 25,616 bytes, SHA-256
`959a35e3be0d4e8e834a96f80b684a0bc7eaba3aaf114f2544889ae5dc712cc8`.
Final documentation validation passes: 307 Markdown links across the six
changed docs (255 in the new comprehensive handoff), valid internal/cross-file
anchors, Markdown fences/newlines, new-file and scoped Git whitespace, source
identities and the exact final owned Git scope/index.

This turn adds two docs and updates CURRENT_HANDOFF, the earlier next-agent
prompt, this plan README and this TODO: six documentation files. Final owned
scope is sixteen paths (seven Rust and nine docs), twelve tracked modifications
and four new files, with an empty owned index. Exact paths and source hashes are
in the new handoff Appendix D.

HEAD remains `9db1145abcce328c48c7ade1f1046509d3d39a13` on main,
24 ahead / 0 behind recorded origin/main
`f33c8c29219836ad76092e8ccc7b71d10bfed8f7`. No commit, fetch, push,
tag, release, deployment, history rewrite or new worktree. Source, dependency,
manifest, lock, Store/schema and wire/Process ABI remain unchanged. Reserved
UX/staging, unrelated work and the frozen physical Sandbox remain untouched.

Next executable boundary remains **typed Finish through the original owner**.
It may release unread retained output, so it must preserve its own all-target
owner/known-terminal validation and honest post-logical cleanup/projection
outcomes rather than reuse Through-ACK's delivered-prefix semantics as a loop.
The new §10 maps the concrete audit and tests. Generic Tool invocation and
callback lifetime, full shared ports, independent auxiliary selection, admitted
old/new overlap, continuation/State retirement, HP-1–3/V1–V7 and wider qualification
remain open. This documentation checkpoint closes none of those implementation
gates.

## 2026-11-30 checkpoint — typed finite Finish

### Entry and implementation

HEAD remains signed `9db1145abcce328c48c7ade1f1046509d3d39a13`, exact parent
`90c3ff9d23487b6e24e41f96de637799d7bf969b`. Before editing, all seven preserved
Rust SHA-256 values matched the comprehensive handoff Appendix D. The sixteen-path
owned scope and empty owned index matched; the prior thirteen-test Through-ACK
checkpoint remained valid entry evidence. No commit was requested or made.

Public `finite_job_ack::FiniteJobFinish<'a> { reference, view }` and synchronous
`JobRuntime::finish_finite` now share the original omitted-offset wire operation.
The constructor omits view. Node/no-view selects that node's streams; root/no-view
selects streams in the same Job, not independent child Jobs. Graph root with an
explicit stream refuses. The existing receipt stays `ack=all` plus original
changed/released facts and canonical provenance.

Finish explicitly releases unread retained output. It never loops over
Through-ACK and requires no delivered-prefix proof. The original factual Control
context and independent exact jobs_ack grant remain mandatory. The wire caller
retains its pre-router host. Both ACK modes use the existing
`with_finite_ack_commit` namespace/owner/cancellation fence; the superseded
`with_control_commit` is removed after its last production caller migrates.
Its two original policy/fault-gate tests now exercise the current helper with a
real retained Job. Producer authority remains preflight; no broader atomic
producer-authority guarantee is claimed.

The original manager preserves all-target known-terminal/writer/exact-owner
validation, stable stream locking, same-Job scope and empty-Skip replay. It now
refuses an in-flight journal transition before logical acknowledgment, including
when a selected node is terminal but a sibling journal callback is unresolved.
Unknown journal outcomes remain fenced.

Every selected logical watermark advances before physical cleanup. Existing
`OutputAckCommitted(OutputAck)` now also carries Finish cleanup failure, with
factual changed state and incomplete aggregate release even if earlier streams
already released. A later receipt/provenance/whole-result-budget failure reports
committed Finish through Transport; a faulty post-entry Actor gate retains
uncertainty. Original owner replay can retry cleanup without acknowledging twice.
No new owner, ledger, schema, manifest, dependency, wire method or Process ABI.

### Executed validation and corrected fixture

**23 distinct tests passed**, including seven new Finish tests. Reruns are not
counted twice; this is not a whole-workspace qualification.

| Group | Distinct tests | Result |
|---|---:|---|
| New manager Finish: all-target preflight, partial cleanup facts, sibling journal fence | 3 | pass |
| Existing manager: unknown node, empty Skip, mixed Graph, every output owner, journal uncertainty, Through-ACK cleanup facts | 6 | pass |
| New adapter Finish: cancellation/namespace, exact regrant, factual post-commit failures | 3 | pass |
| Preserved adapter Through-ACK regressions | 3 | pass |
| Original policy/fault-gate, live Envelope, skipped-node wire Finish, legacy controls | 5 | pass |
| Public admitted native Finish, Through-ACK and finite-read consumers | 3 | pass |

Manager command shape:

```sh
cargo test -p aw-tools --no-default-features --features rw,async,durable,batch --lib --locked --offline <filter> -- --test-threads=1
```

The module filter `filesystem::job_manager::tests::finish_` runs the three new
tests. These exact filters additionally use `--exact`:

- `filesystem::job_manager::tests::terminal_graph_with_unknown_node_preserves_known_results_and_blocks_root_finish`
- `filesystem::job_manager::tests::terminal_skipped_node_without_stream_has_idempotent_noop_finish`
- `filesystem::job_manager::tests::fully_settled_heterogeneous_graph_remains_mixed_and_allows_explicit_finish`
- `filesystem::job_manager::tests::process_tail_is_aggregate_and_quick_finish_waits_for_settlement_and_every_owner`
- `filesystem::job_manager::tests::journal_unknown_fences_both_output_ack_paths_before_release`
- `filesystem::job_manager::tests::delivered_ack_cleanup_failure_preserves_committed_owner_watermark`

Adapter command shape:

```sh
cargo test -p aw-tools-adapter --no-default-features --lib --locked --offline <filter> -- --test-threads=1
```

Module filters `finite_finish_` and `finite_ack_` run three tests each. These exact
filters additionally use `--exact`:

- `job_tools::tests::job_control_commit_orders_exact_policy_revocation_and_rejects_stale_grant`
- `job_tools::tests::control_gate_failing_after_effect_reports_uncertain_not_denied`
- `job_tools::tests::live_envelope_independently_gates_finite_read_and_ack`
- `job_tools::tests::skipped_node_read_does_not_wait_for_sibling`
- `job_tools::tests::job_controls_cover_start_list_get_output_ack_cancel_and_restart`

Public integration commands:

```sh
cargo test -p aw-tools-adapter --no-default-features --test finite_job_ack --locked --offline -- --test-threads=1
cargo test -p aw-tools-adapter --no-default-features --test finite_job_read --locked --offline -- --test-threads=1
```

The new native Finish scenario uses actual Agent::prompt and source-bearing
ToolStarted acknowledgment, terminal metadata without payload reads/credit,
independent jobs_ack refusal, original Interrupted reconciliation after inspecting
unchanged retention, fresh ACK authority while jobs_read stays revoked, Read-effect
and unread Through-ACK refusal, unread release, bounded provenance and replay.

The first adapter run passed the new tests and native consumers, then failed the
existing live-Envelope fixture: it still passed an Unknown-effect synthetic
context and expected the old wrapper's flattened error. The direct fixture now
supplies Control, matching original Agent admission, and expects the original
Actor-gate denial. The skipped-node direct fixture likewise supplies Control.
The corrected three remaining regressions passed. No production grant, error
fence, reconciliation rule or result limit was weakened.

Strict/build checks passed, all with `--locked --offline`:

```sh
cargo clippy -p aw-tools-adapter --no-default-features --lib --locked --offline --no-deps -- -D warnings
cargo clippy -p aw-tools --no-default-features --features rw,async,durable,batch --lib --locked --offline --no-deps -- -D warnings
cargo check -p aw-tools --no-default-features --lib --locked --offline
cargo check -p aw-cli --bin aw --locked --offline
cargo check -p aw-cli --bin aw --no-default-features --features minimal --locked --offline
cargo check -p aw-agent-kernel --no-default-features --features alloc --locked --offline
```

Rust/Cargo **1.95.0**. Shell tests resolve AW_BASH from the installed Bash.
Minimal CLI retains only the existing configured_agent_options and
local_provider_account warnings. Scoped rustfmt uses edition2021 and
skip_children=true. Manifest/lock/toolchain and signed finite-read source/test
match HEAD. Prior dependency-tree cuts **94/249/1** remain retained evidence;
they were not rerun because dependency/feature inputs are unchanged.
Final scoped format/whitespace checks pass. All seven current source hashes
match this record; both November 29 handoff files match entry. Seven changed
documents pass fence/newline checks and all 333 local Markdown targets resolve.

### Jobs and exact checkpoint

All three owned jobs are terminal; stdout/stderr were fully read and ACKed:

- `e49c0c48-aa0b-4071-9e16-2bb0e229262b`: nine manager tests passed.
- `070fb455-8c39-4f23-8b1b-7e50ed436a07`: eleven adapter/native tests passed,
  then the direct live-Envelope fixture failed as described above.
- `d673372f-8d60-45fe-8e99-f4f641d6754e`: corrected live-Envelope, skipped-node
  and legacy controls passed; both strict checks and all four build cuts passed.

Source SHA-256 after this checkpoint:

| Path | SHA-256 |
|---|---|
| `crates/aw-tools/src/filesystem/job_manager.rs` | `1defe0debb9cd165573b07757862a2fa589791a55b48f31c20c7dd9ceddbf689` |
| `crates/aw-tools-adapter/src/finite_job_ack.rs` | `794e9756bf1e2dc2bdd06403d9d41b155fd5dc8ed86b37945d722b9dcae4d244` |
| `crates/aw-tools-adapter/src/job_runtime.rs` | `084ce7f9fcc90c7231a34ae760953704b46618925f18786735ccfe038abd812d` |
| `crates/aw-tools-adapter/src/job_tools.rs` | `7a7923a909e205de1d20814fe38551d6e3741479f2541e15e420cebb157f1743` |
| `crates/aw-tools-adapter/src/jobs_tools.rs` | `cc89ef93d6a805718241c2964309bb948a228c6ce4e8404fc321e976024203d0` |
| `crates/aw-tools-adapter/src/lib.rs` | `75353ec033600c54469e07181cde7ff0832b9108474fcd2422b36f8035a1bb6b` |
| `crates/aw-tools-adapter/tests/finite_job_ack.rs` | `94dca4e649bbf91a9a7895227c53daa21504e82620f7c0cf5b7d80c4a266ab2f` |

Scope remains the exact sixteen paths in the comprehensive handoff Appendix D:
seven Rust plus nine docs, twelve tracked modifications and four new files;
owned index empty. This turn changes six Rust files and seven docs within that
existing scope. The November 29 comprehensive/prompt and lib.rs are unchanged
from entry. Main remains **24 ahead / 0 behind** recorded origin/main
`f33c8c29219836ad76092e8ccc7b71d10bfed8f7`. No commit, fetch, push, tag,
publication, deployment, history rewrite, new branch or worktree. UX/staging,
unrelated work and the frozen physical Sandbox remain opaque and untouched.

### Remaining boundary

Typed Finish is complete at this focused checkpoint; Through-ACK remains intact
and uncommitted. Select the next concrete original-owner operation or actual
native host-port consumer from the foundation queue; the plan does not prescribe
another mandatory leaf immediately after Finish. Do not invent a generic nested
invocation port from the typed API or expose additional wire methods implicitly.

Generic Tool invocation, Hook/Context execution ports, callback-completion expiry,
root causal limits, wider Route/Strategy/State, independent auxiliary selection,
admitted old/new overlap, continuation/State retirement, full HP-1–3/V1–V7 and
pinned Rust1.98.1/workspace/platform/performance qualification remain open.
DL-200 SPEC §27.5 retains older delivered-only ACK shorthand; the current explicit
Finish contract/source governs. Coordinator reconciliation remains pending; its
plan and root queue were not edited.

## 2026-11-30 checkpoint — signed ACK/Finish and typed finite Get

### Entry commit and isolation

The current user explicitly requested: "commit and let's go, next". Revalidated
the preserved sixteen-path checkpoint and all seven source hashes, exact main HEAD
9db1145, configured signing and empty owned index before creating a scoped tree.

- Signed HEAD: `e434b0fc76889a5681f6aa24311e670e3e1f5d79`.
- Subject: `feat(jobs): expose typed finite output acknowledgment`.
- Exact parent: `9db1145abcce328c48c7ade1f1046509d3d39a13`.
- Exact tree: `3b71160ab75c4305d2f16e95491377682b960308`.
- Author/committer time: **2026-11-30 11:21:05 +08:00**.
- Main: **25 ahead / 0 behind** recorded origin/main
  `f33c8c29219836ad76092e8ccc7b71d10bfed8f7`; no fetch or push.

The configured SSH signer produced the commit. Verification initially stopped
because `/home/pvl/.config/git/allowed_signers` was absent; HEAD had not advanced.
A temporary verification file used the existing configured public signing key
and principal pvl@prasannavl.com. Signature verification then passed with
fingerprint `SHA256:4aB+NvRb1shCx4xjtZDr2Y7FzfHGph80eFtpF+pHuCI`.
No Git configuration or signing preference was changed. Expected parent, exact
tree and exact sixteen paths were checked before atomic main publication.
Only those sixteen index entries were updated; unrelated staging remained opaque.

### Implemented next boundary

1. New public borrowed `FiniteJobGet<'a>` and async `JobRuntime::get_finite`
   share finite status, provenance, settlement waits and Process-tail projection
   with the wire Get branch. Agent/Turn routing stays at the existing edge, and the
   branch passes its original pre-router host. Revision remains nonzero
   compatibility input; it does not turn finite waits into revision watches.
2. Private `JobReadScope` shares the existing payload lifetime's exact binding,
   namespace/generation/host, execution-owner and cancellation checks. The status
   lifetime captures independent jobs_get Read authority before the wait, with no
   producer or jobs_read requirement. Closing metadata inspection and composition
   from an admitted Control context remain supported.
3. Optional Process tails capture original jobs_read and producer proof before
   waiting. Revoke/regrant cannot reopen an old observation. Both invocation and
   causal cancellation promptly stop the observation without stopping its producer.
   Default denied tail access returns metadata plus tail=denied; explicit denied
   tails refuse. Graph roots still do not concatenate logs.
4. Final status-plus-tail Actor authorization uses the original combined peer gate
   after payload callbacks, then callback-free exact binding/scope checks. Runtime
   locks are not held under the Actor gate. Metadata-only custom Read gates keep
   working; tail disclosure requires conjunction support, otherwise default tails
   fall back and explicit tails refuse. Producer proof remains preflight; no
   broader atomic producer-authority/delivery fence is claimed.
5. Original same-node/root settle-or-deadline waiting, journal-unknown inspection,
   compact status receipts, tail byte/UTF-8 budgets and markers remain. Complete
   result validation includes metadata and provenance with tail=0. Get never
   grants delivered-prefix credit and never acknowledges output.
6. The actual admitted native Finish consumer replaces its raw manager wait with
   typed Get(tail=0), proves zero delivery credit, and tests independent jobs_get
   denial before explicit unread Finish. Original Interrupted Control reconciliation,
   fresh grant and manager replay remain unchanged.

Signed manager/Through-ACK/Finish production source and typed Read source/test are
unchanged. No wire method, manifest, lockfile, dependency, Store/schema, owner or
second ledger was added. Product 0.15.0 and Store 71/conditional archive 5/replica 6/
JSONL 2/portable AW 2 remain unchanged.

### Executed validation

**20 distinct focused tests passed** on Rust/Cargo 1.95.0:

| Group | Count | Evidence |
|---|---:|---|
| New borrowed status lifetime | 2 | exact regrant, A→B→A, original cancellation, closing inspection, callback-free final checks |
| New typed Get scenarios | 5 | pending-wait grant lifetime, cancellation without producer cancellation, namespace round trip, independent metadata/budget, cross-callback Actor authority/custom-gate compatibility |
| Preserved payload lifetime | 3 | exact regrant, namespace round trip, cancelled ready reads and post-close inspection |
| Existing finite wait/tail/catalog/journal/Control regressions | 7 | settle rather than revision/output, observation cancellation, independent tail Envelope, configured catalog, skipped-node read, unknown-journal wait, independent read/ACK Envelope |
| Public admitted native consumers | 3 | typed Read, Through-ACK, and Get composed with unread Finish |

The final custom-gate assertions reran their one test after the main eighteen-test
pass; the two additional original regressions make twenty distinct tests, not
twenty-one. No unrelated broad suite was run.

Executed commands (the library filters are listed exactly below):

```sh
export AW_BASH=/nix/store/9g53s4a9kv7k5xbfjhyaxjymgw62di6r-bash-interactive-5.3p9/bin/bash
cargo test -p aw-tools-adapter --no-default-features --lib --locked --offline finite_get_ -- --test-threads=1
cargo test -p aw-tools-adapter --no-default-features --lib --locked --offline finite_status_read -- --test-threads=1
cargo test -p aw-tools-adapter --no-default-features --lib --locked --offline finite_payload -- --test-threads=1
cargo test -p aw-tools-adapter --no-default-features --lib --locked --offline finite_jobs_get_waits_for_settlement_not_output_or_revision -- --test-threads=1
cargo test -p aw-tools-adapter --no-default-features --lib --locked --offline finite_job_wait_cancellation_does_not_cancel_the_underlying_process -- --test-threads=1
cargo test -p aw-tools-adapter --no-default-features --lib --locked --offline jobs_get_tail_requires_independent_live_read_envelope -- --test-threads=1
cargo test -p aw-tools-adapter --no-default-features --lib --locked --offline shared_toolset_builder_configures_real_aw_job_catalog -- --test-threads=1
cargo test -p aw-tools-adapter --no-default-features --lib --locked --offline skipped_node_read_does_not_wait_for_sibling -- --test-threads=1
cargo test -p aw-tools-adapter --no-default-features --test finite_job_ack --locked --offline -- --test-threads=1
cargo test -p aw-tools-adapter --no-default-features --test finite_job_read --locked --offline -- --test-threads=1
cargo clippy -p aw-tools-adapter --no-default-features --lib --locked --offline --no-deps -- -D warnings
cargo check -p aw-cli --bin aw --locked --offline
cargo check -p aw-cli --bin aw --no-default-features --features minimal --locked --offline
cargo test -p aw-tools-adapter --no-default-features --lib --locked --offline job_tools::tests::finite_get_tail_callback_cannot_revoke_mandatory_status_and_deliver -- --test-threads=1 --exact
cargo test -p aw-tools-adapter --no-default-features --lib --locked --offline job_tools::tests::unknown_journal_get_returns_promptly_and_read_wait_does_not_claim_eof -- --test-threads=1 --exact
cargo test -p aw-tools-adapter --no-default-features --lib --locked --offline job_tools::tests::live_envelope_independently_gates_finite_read_and_ack -- --test-threads=1 --exact
```

Strict adapter Clippy, default CLI and minimal CLI passed. Minimal retains only its
existing configured_agent_options/local_provider_account dead-code warnings.
Final scoped verification matched all six source hashes, all thirteen owned paths
and empty owned index. All 314 local documentation targets checked successfully;
Appendices A–D and both November 29 handoff documents match signed HEAD. All six
owned durable jobs were independently rechecked terminal with zero retained bytes.
Scoped rustfmt and whitespace checks passed. Actual tools:
rustc 1.95.0 (59807616e 2026-04-14), cargo 1.95.0 (f2d3ce0bd 2026-03-21).
Pinned 1.98.1 was not used and remains unqualified.

**Corrections:** the first runtime-test launch omitted required AW_BASH and both
tests stopped during fixture setup. The corrected launch passed. The initial
metadata budget fixture selected fewer than 512 bytes; the original Config refusal
was correct. It now uses long bounded original execution-owner provenance and valid
512/4096 ceilings to test actual overflow. Review found a final Actor Envelope
gap after payload callbacks; combined original status/read authority and a focused
regression closed it. No production minimum or authority rule was weakened.

**Retained evidence, not reruns:** the preceding full 23-test Finish checkpoint,
strict aw-tools, minimal aw-tools, kernel alloc, and dependency-tree counts 94/249/1.
The affected adapter and CLI cuts above were rerun. Exact Cargo manifests, Cargo.lock,
rust-toolchain.toml and unchanged typed ACK/read/manager source were compared with
signed HEAD. Wider workspace/platform/performance and pinned 1.98.1 gates remain open.

### Owned jobs

All stdout and stderr below were completely consumed and ACKed; all six are
terminal and retain zero unacknowledged bytes. No owned job remains live.

| Job | Outcome |
|---|---|
| `58e8a5c9-fb22-4aec-a3da-7451f6635a07` | Signed commit created; verification stopped for missing configured allowed-signers file; HEAD unchanged |
| `993b9a1e-06b9-484e-945c-9d8ce2add830` | Existing-key verification, exact tree/parent/path checks and atomic publication succeeded |
| `00e75c40-f1b0-4f40-9383-21996a4ed8cd` | Two status tests stopped at missing AW_BASH fixture prerequisite |
| `1ddd5864-6d34-4aa9-95da-2bb35c2d8fec` | Status lifetime 2 + typed Get 3 passed; invalid below-minimum budget fixture stopped the group |
| `eb0db9fa-6e21-4adc-9838-cc42ab96cc1c` | Eighteen focused tests, strict adapter Clippy and default/minimal CLI passed |
| `d81dc306-012f-4b9b-b726-2a0be208b358` | Custom-gate follow-up plus journal-unknown and original read/ACK Envelope regressions passed; toolchain versions recorded |

### Exact current uncommitted scope and hashes

Thirteen paths: **six Rust + seven docs**, twelve tracked modifications and one
new file (`finite_job_get.rs`). Owned index empty; unrelated staging stayed opaque.
All paths below are relative to AW:

- `crates/aw-tools-adapter/src/finite_job_get.rs`
- `crates/aw-tools-adapter/src/job_runtime.rs`
- `crates/aw-tools-adapter/src/job_tools.rs`
- `crates/aw-tools-adapter/src/jobs_tools.rs`
- `crates/aw-tools-adapter/src/lib.rs`
- `crates/aw-tools-adapter/tests/finite_job_ack.rs`
- `.agents/docs/CURRENT_HANDOFF.md`
- `.agents/archive/2026-q4/notes/AW-LIVE-HARNESS-FULL-COMPREHENSIVE-HANDOFF-2026-11-30.md`
- `.agents/archive/2026-q4/notes/AW-LIVE-HARNESS-NEXT-AGENT-2026-11-30.md`
- `.agents/plans/live-programmable-harness-2026-11-28/README.md`
- `.agents/plans/live-programmable-harness-2026-11-28/API_AND_PROTOCOLS.md`
- `.agents/plans/live-programmable-harness-2026-11-28/FOUNDATIONS.md`
- `.agents/plans/live-programmable-harness-2026-11-28/TODO.md`

| Source | SHA-256 |
|---|---|
| `crates/aw-tools-adapter/src/finite_job_get.rs` | `9296954bbaff767c5c65dc8252692162c11ec470c5c0a03bd3a97ce9713c1b4c` |
| `crates/aw-tools-adapter/src/job_runtime.rs` | `ec384f1c15040bc5018dd11c65cabb52055fa2cadb8f9b4591b13dd94ee62283` |
| `crates/aw-tools-adapter/src/job_tools.rs` | `da3d9f273645fa00c418ce58638756d9c0fab1b6c5ba65099c993ba49a1bef6a` |
| `crates/aw-tools-adapter/src/jobs_tools.rs` | `a4d0974aab8ec2e187a04b655bb5c891ae288f4f5bc14e66ff91a52050d92ccd` |
| `crates/aw-tools-adapter/src/lib.rs` | `39c89187998f90e4477c1d53396920ec1235341f033c9e7ebe40983f918ec290` |
| `crates/aw-tools-adapter/tests/finite_job_ack.rs` | `fa6b227da23bffb02494e98b3be66f7f27d7c2858c38906873c5792bf7c30ea4` |

No second commit, fetch, push, tag, release, publish, deploy, history rewrite,
branch or worktree. Reserved UX files/staging were never listed/read/modified.
Physical Sandbox remains frozen. November29 handoff/prompt remain unchanged.

### Next executable boundary and open gates

First revalidate this exact scope/hashes against e434b0f. Preserve typed Get's
metadata/payload separation, captured lifetimes, causal observation cancellation,
final Actor conjunction, complete budgets and zero delivery credit. Preserve
signed Through-ACK/Finish, original journaled reconciliation, fixed Hooks first,
exact unchanged dependencies, CAS/replay/current authority and self-MCP busy refusal.

Then choose the next concrete original-owner operation/native consumer. Typed
Cancel is a bounded candidate but needs its own audit of existing control replay,
target resolution, async runner cancellation and factual unknown outcomes before
extraction. No generic invocation port or new ledger should be inferred.

Typed Cancel's next audit starts at JobsKind::Cancel, control_fingerprint /
claim_control_replay / bind_control_replay_target / finish_control_error,
JobRuntime::cancel_checked and JobHost::cancel_control. Reuse existing
Pending/Ready/Unknown replay and claim-before-resolution order, optional revision
checks and node refusal. Current Cancel recaptures a host and later selects a
runner token without the new exact namespace fence; qualify both against captured
generation/host and independent jobs_cancel Control authority. Await original host
preparation outside authority locks, then retain original transition/intent owner.
Cancellation intent is not terminality or output release. Preserve factual effect
and original replay after projection failure or caller interruption; stopping work
must not require payload/producer-read authority.

Generic invocation, Hook/Context ports, callback expiry, root causal limits,
broader Route/Strategy/State, independent auxiliary selection, admitted old/new
overlap, continuation/State retirement and full HP-1–3/V1–V7 remain open.
Coordinator queue/DL-200 ownership were not edited. Commit only on a current user
request, with configured signing, expected parent and the exact owned paths.

## 2026-11-30 checkpoint — signed Get and typed finite Cancel

### User-authorized entry commit

The current user requested "commit and let's go, next". The exact thirteen-path
Get scope, empty owned index and all six preserved source hashes matched before
signing. No runtime tests were repeated merely to commit byte-identical source.

- Signed HEAD: `60a28403b798a2e40e42decefbbf1098bb649b8a`.
- Subject: `feat(jobs): expose typed finite status through the original owner`.
- Exact parent: `e434b0fc76889a5681f6aa24311e670e3e1f5d79`.
- Exact tree: `e7804f9936db996f022d18f34c063f25f22d337b`.
- Author/committer: **2026-11-30 11:45:11 +08:00**.
- Main: **26 ahead / 0 behind** recorded origin/main
  `f33c8c29219836ad76092e8ccc7b71d10bfed8f7`.

Configured SSH signing was preserved. Verification used a temporary file with
the existing configured public key and principal; no Git configuration changed.
The signature fingerprint remains
`SHA256:4aB+NvRb1shCx4xjtZDr2Y7FzfHGph80eFtpF+pHuCI`.
Exact tree, parent and thirteen-path set were verified before atomic main
publication. Only those owned index entries advanced; other staging stayed opaque.

### Implemented Cancel boundary

1. Public borrowed FiniteJobCancel { reference, revision } and async
   JobRuntime::cancel_finite expose the original finite cancellation owner.
   The wire path delegates its finite branch with the original pre-router host
   and already-claimed replay key. Agent/Turn routing remains at its existing edge.
2. Original Pending/Ready/Unknown replay remains the sole ledger. Lookup precedes
   contextual resolution and new effect admission. The original literal reference
   and wire object fingerprint remain, including omitted-versus-null rev.
   Native None means omitted rev. Shared private job_control helpers move the
   original encoding/receipt functions without changing Send/Subscribe policy.
3. Exact jobs_cancel Control binding and original namespace/generation/host/owner
   are captured before Actor/router callbacks and before async queue preparation.
   The private borrowed JobScope reuses status/payload scope checks; ACK fencing
   and payload producer checks are unchanged. Read-effect contexts refuse.
4. Both invocation and causal cancellation interrupt the original host control
   queue wait without cancelling the target. After preparation, original Tool
   authority and Actor commit enclose nonblocking runtime and host transition
   locks. They avoid the existing reverse authority lock order; no authority or
   runtime lock crosses the async wait.
5. Optional revision checks, nonrunning idempotence, original revision reservation
   and manager cancellation intent remain. The original runner token is selected
   from that same verified runtime namespace and signalled only after successful
   intent, before any fallible snapshot. Legacy internal cancel is unchanged;
   public cancel_checked now delegates to the checked original-owner foundation.
6. Cancel requires neither jobs_read/jobs_ack nor producer payload permission.
   Cancellation intent is not Process terminal settlement or output release.
   Original Process stop/reap/drain and Job settlement remain owners. Get observation
   and Cancel/replay create no output-delivery credit and never ACK retained bytes.
7. Failure after public revision reservation reports uncertainty. A successfully
   committed intent followed by missing snapshot or receipt/provenance/budget
   failure retains a compact factual Ready receipt. Known static completion and
   unchanged receipts survive later row expiry under current original Control and
   namespace authority; ordinary receipts still resolve the stored target.
   Faulty post-entry Actor gates and uncertain original transitions remain Unknown.
   Interrupted Control continues to require original journaled reconciliation.

No second ledger, manager implementation, dependency, Store/schema, ABI or generic
invocation port was added. Product 0.15.0 and Store71/conditional archive5/replica6/
JSONL2/portableAW2 remain unchanged. Signed finite ACK/Finish/Get/Read production
modules, original manager, manifests, lock and toolchain declaration match HEAD.

### Executed qualification

**26 distinct focused tests passed.** Nine are new: eight Cancel library tests
and one actual admitted public native Cancel scenario.

| Group | Count | What it qualifies |
|---|---:|---|
| New host Cancel tests | 3 | transition contention/stale revision before effect; successful intent then missing snapshot; revision-reserved original journal uncertainty |
| New runtime wire test | 1 | exact grant retained before router callback for both New and Existing finite fallback |
| New adapter Cancel tests | 4 | target/revision/null/literal replay; real queued wait with duplicate Pending and grant/cancellation changes; A→B→A; factual post-effect/expired Ready versus Unknown |
| Retained Get/status/payload lifetime tests | 10 | unchanged original observation/authority/cancellation behavior through shared private scope |
| Original cancellation/control-replay tests | 4 | actual Process stop proof, before-runner cancellation, legacy controls, Subscribe claim-before-resolution replay |
| Public native consumers | 4 | admitted typed Read, Through-ACK, Get+Finish, and Cancel |

The native Cancel consumer verifies original ToolStarted admission, independent
jobs_cancel denial and factual denial replay, fresh revision-checked cancellation,
typed Get terminal observation, exact accepted replay despite subsequent revision
changes, and unchanged unacknowledged output ownership. jobs_read/jobs_ack remain
absent. Producer revocation automatically stops active Process work under its
existing policy, so the deterministic original-manager library test separately
proves Cancel without producer permission.

Commands executed for the final passing source (all library tests one thread):

```sh
export AW_BASH=/nix/store/9g53s4a9kv7k5xbfjhyaxjymgw62di6r-bash-interactive-5.3p9/bin/bash
cargo test -p aw-tools-adapter --no-default-features --lib --locked --offline finite_cancel_ -- --test-threads=1
cargo test -p aw-tools-adapter --no-default-features --lib --locked --offline finite_status_read -- --test-threads=1
cargo test -p aw-tools-adapter --no-default-features --lib --locked --offline finite_payload -- --test-threads=1
cargo test -p aw-tools-adapter --no-default-features --lib --locked --offline finite_get_ -- --test-threads=1
cargo test -p aw-tools-adapter --no-default-features --lib --locked --offline job_runtime::tests::shell_node_cancel_uses_process_stop_proof_and_settles_job -- --test-threads=1 --exact
cargo test -p aw-tools-adapter --no-default-features --lib --locked --offline job_runtime::tests::immediate_shell_job_cancel_before_runner_poll_never_launches_process -- --test-threads=1 --exact
cargo test -p aw-tools-adapter --no-default-features --lib --locked --offline job_tools::tests::job_controls_cover_start_list_get_output_ack_cancel_and_restart -- --test-threads=1 --exact
cargo test -p aw-tools-adapter --no-default-features --lib --locked --offline job_runtime::tests::jobs_subscribe_replay_claim_precedes_parent_ref_reresolution -- --test-threads=1 --exact
cargo test -p aw-tools-adapter --no-default-features --test finite_job_ack --locked --offline -- --test-threads=1
cargo test -p aw-tools-adapter --no-default-features --test finite_job_read --locked --offline -- --test-threads=1
cargo clippy -p aw-tools-adapter --no-default-features --lib --locked --offline --no-deps -- -D warnings
cargo check -p aw-cli --bin aw --locked --offline
cargo check -p aw-cli --bin aw --no-default-features --features minimal --locked --offline
```

Strict adapter Clippy and default/minimal CLI passed. Minimal retains only the
existing configured_agent_options/local_provider_account warnings. Final scoped
verification matched all eight source hashes, fifteen owned paths and the empty
owned index. All 316 local documentation targets passed; historical Appendices
A–D and both November 29 handoffs match HEAD. All six owned jobs were independently
rechecked terminal with zero retained bytes. Scoped formatting and whitespace
checks passed. Rust/Cargo 1.95.0 remains the executed toolchain;
pinned 1.98.1 is unqualified. Earlier aw-tools Clippy, minimal aw-tools, kernel alloc
and dependency-tree cuts 94/249/1 remain retained evidence, not reruns. Broader
workspace/platform/performance qualification remains open.

**Corrected fixture failure:** the first native test emitted eight bytes and kept
stdout open, but the original Capture sink batches up to 64 KiB and flushes a smaller
tail at EOF. Its retained-output wait correctly timed out. The fixture now uses
`printf retained; exec 1>&-; while :; do sleep 0.01; done`, keeping the Process
running while flushing stdout through its original owner. The 2 s deadline and all
production buffering stayed unchanged. Focused rerun and the complete public suites
passed. Diagnostics confirmed Running, attached streams and zero retained bytes.

**Review corrections:** the first extraction captured finite authority after the
router callback and could accept a replacement grant. Both New and Existing wire
paths now retain it before callback. Factual completion replay originally resolved
a missing Job row; known static factual errors now retain original namespace/Control
authorization without depending on the row whose loss caused the original error.
Both cases have meaningful regressions. Final review found no remaining blocker.

### Owned durable jobs

All six jobs below are terminal. Both streams were completely consumed and ACKed;
none has retained/unacknowledged bytes. No owned job remains live.

| Job | Outcome |
|---|---|
| `4fdb6047-a6ce-42a7-b822-9151b7918526` | Exact signed Get commit and publication succeeded |
| `ddef4aa4-8ccf-4934-a8be-c28c8cb155e8` | Initial seven Cancel library tests passed; two native tests passed, new native readiness fixture timed out |
| `caf84821-061a-4ea8-b4a7-d48866fd4c2d` | Focused diagnostic reproduced original short-output buffering |
| `4731df68-9aae-4f02-86f9-0deb228d16d3` | Final 22 library tests, strict adapter and default/minimal CLI passed |
| `4f3d8209-d52b-4a9e-ba77-0e766971110a` | Corrected native Cancel test passed |
| `4b3ac34d-8718-4cab-ab7a-3ab94c3d22e5` | All four public native consumers passed |

### Exact current scope and source identities

Fifteen paths: **eight Rust + seven docs**, thirteen tracked modifications and
two new Rust modules. Owned index empty; unrelated staging remains opaque.

- `crates/aw-tools-adapter/src/finite_job_cancel.rs`
- `crates/aw-tools-adapter/src/job_control.rs`
- `crates/aw-tools-adapter/src/job_host.rs`
- `crates/aw-tools-adapter/src/job_runtime.rs`
- `crates/aw-tools-adapter/src/job_tools.rs`
- `crates/aw-tools-adapter/src/jobs_tools.rs`
- `crates/aw-tools-adapter/src/lib.rs`
- `crates/aw-tools-adapter/tests/finite_job_ack.rs`
- `.agents/docs/CURRENT_HANDOFF.md`
- `.agents/archive/2026-q4/notes/AW-LIVE-HARNESS-FULL-COMPREHENSIVE-HANDOFF-2026-11-30.md`
- `.agents/archive/2026-q4/notes/AW-LIVE-HARNESS-NEXT-AGENT-2026-11-30.md`
- `.agents/plans/live-programmable-harness-2026-11-28/README.md`
- `.agents/plans/live-programmable-harness-2026-11-28/API_AND_PROTOCOLS.md`
- `.agents/plans/live-programmable-harness-2026-11-28/FOUNDATIONS.md`
- `.agents/plans/live-programmable-harness-2026-11-28/TODO.md`

| Source | SHA-256 |
|---|---|
| `crates/aw-tools-adapter/src/finite_job_cancel.rs` | `529795056e80619bb4d8e2031a7911bcf08808757202ca199874647cac2af492` |
| `crates/aw-tools-adapter/src/job_control.rs` | `28b0ca04acaa7dcd9ec50ae513cee4485a349a9ae4ca02627ebba313085e7a1a` |
| `crates/aw-tools-adapter/src/job_host.rs` | `d4d18037c5d6fff5c375f6bddd2cb40ee6f18fa65daa486e51cfda9edf73a4fa` |
| `crates/aw-tools-adapter/src/job_runtime.rs` | `c1f291d7f3661d57dae5f14ed4aeb43f468363d6c7b42bd42b29a7207d285be9` |
| `crates/aw-tools-adapter/src/job_tools.rs` | `8776517fcb82d6a592f43c9cb11b9f91da59748c3ac96033f7be45667d9cc222` |
| `crates/aw-tools-adapter/src/jobs_tools.rs` | `57da4299830d21a93d6c02e4a7577b017f25b5da8525630bced2d2c91be9b62d` |
| `crates/aw-tools-adapter/src/lib.rs` | `fd0dce59dff1b88bfc7daa1757ccfabd640e2d4e26af78d2c2a490863522b98f` |
| `crates/aw-tools-adapter/tests/finite_job_ack.rs` | `4b8c8455537f4fa7df7e4bf10ffbdfff6580ffe1ecc5ae78d90ef4981029ec5f` |

No second commit, fetch, push, tag, release, publish, deploy, history rewrite,
branch or worktree. Reserved UX files/staging were never listed/read/modified.
Physical Sandbox stays frozen. Historical Appendices A–D and November 29 handoff
documents remain unchanged.

### Next executable boundary

Revalidate this exact fifteen-path scope and eight hashes against 60a2840. Preserve
Cancel's exact grant before callbacks, original async control queue and nonblocking
commit locks, namespace/cancellation through intent and original runner selection,
original request fingerprints/replay and factual outcomes. Preserve signed
Through-ACK/Finish/Get/Read and original Interrupted Control reconciliation.

Select the next concrete original-owner operation/native consumer. Finite Send is
a candidate after auditing JobsKind::Send and JobHost::send_process_input. Preserve
original control replay/optional revision, Process stdin ownership, independent
jobs_send Control and factual partial/uncertain writes. Do not infer atomic async
stdin writes from the Cancel fence or add a second ledger.

Fixed host Hooks first, exact unchanged dependencies, original CAS/replay/current
authority and self-MCP busy refusal remain. Generic invocation, Hook/Context ports,
callback expiry, root causal limits, broader Route/Strategy/State, independent
auxiliary selection, admitted old/new overlap, continuation/State retirement and
full HP-1–3/V1–V7 remain open. Coordinator ownership/queue were not changed.
Commit only upon a current user request, preserving signing, expected parent and
exact owned paths; no push/deploy authority is implied.

## Signed Cancel and typed Send checkpoint — 2026-11-30

The prior fifteen-path Cancel checkpoint and all eight source hashes matched.
The user-authorized commit is `5abaf42f23ee8ff9c350fef80c6bfd7555e3e94f`,
`feat(jobs): expose typed finite cancellation through the original owner`,
at **2026-11-30 12:20:37 +08:00**.

Exact parent: `60a28403b798a2e40e42decefbbf1098bb649b8a`.
Exact tree: `2db2ce222aa5b5c460c56a4a344927e32a85c900`.
Configured SSH signing was preserved. Signature verification used the existing
configured public key/principal in a temporary allowed-signers file; Git config
was unchanged. Exact tree/parent/path and source checks preceded atomic main
publication. Only the fifteen owned real-index entries advanced. Unrelated
staging remained opaque. No fetch or push occurred.

### Implemented boundary

- Public borrowed FiniteJobSend/FiniteJobInput and JobRuntime::send_finite share
  finite Text/EOF with JobsKind::Send. Process roots map to node 1; explicit
  interactive nodes retain their owner. Graph roots refuse before mode validation.
  Text is bounded to 64 KiB; empty text is distinct from EOF. Native mode is Auto.
- Original control replay retains Pending/Ready/Unknown, literal request identity
  and canonical target. Lookup precedes resolution/admission. Native input/ref/rev
  serialization matches the existing wire hash; raw null/omitted/mode distinctions
  remain at the wire edge. Agent routing remains at its original owner.
- Exact jobs_send Control, independent process.input capability and original
  namespace/generation/host/owner/cancellation are captured before router callbacks
  and async waits. One original authority publication guard checks both grants
  plus the original node Tool; original Actor and nonblocking state/transition/
  input-registry guards fence revision reservation and same-endpoint handoff.
- Original Process queue reservation is inert and cancellable before commit.
  Its synchronous permit sends the original command/reply; the original Process
  alone writes stdin or closes it. No authority/runtime guard crosses an await.
  The original async control queue remains held during the response wait.
- Handoff is fenced; OS writes can partially complete. Producer runtime proof
  remains preflight, and no broader atomic shell-runtime fence is claimed.
  Post-handoff errors/interruption, including InputClosed, remain Transport/Unknown.
  An available factual Process reply wins over subsequent queue-owner closure;
  an Actor gate error after handoff cannot discard that reply.
- Successful input plus later status/provenance/budget failure stores factual
  committed Ready output. Static completion survives row expiry under current
  original scope/authority. Interrupted Control still needs original journaled
  host reconciliation. No input ledger, output read grant, delivery credit, ACK
  or output release is introduced.

### Executed qualification and corrections

**25 distinct focused tests passed (12 new):** four original-queue preparation/
owner-loss tests; two mixed Tool/capability authority tests; four grouped Send
tests; one adapter error-boundary test; eight preserved Cancel tests; the original
stdin-boundary test; and five admitted native consumers across finite_job_ack and
finite_job_read. The latter includes the new admitted native Text/replay/EOF
consumer with jobs_read/jobs_ack absent. Grouped Send cases cover exact regrant,
queued invocation/causal cancellation, Pending replay, revision and UTF-8 bounds,
native/wire identity, Process node/Graph root behavior, factual projection and
Actor-gate failures, and post-handoff cancellation/Unknown with exactly one write.

Strict Clippy passed for aw-agent-core, aw-process and aw-tools-adapter libraries
with no default features and -D warnings. Default and minimal CLI checks passed;
minimal retains only configured_agent_options/local_provider_account warnings.
Rust/Cargo 1.95.0 were re-read. Pinned 1.98.1 remains unqualified.

The initial Process test exposed a real receiver-loss hang: an owned permit could
outlive the receiver, while another sender retained an undeliverable reply. The
receipt now observes the original sender's closed signal and prioritizes an
already available owner response. The cancelled initial job was consumed/ACKed;
all four Process tests then passed. An unused extraction import was removed.
Review also corrected discarded factual replies after Actor gate return failure
and restored Graph/kind validation before finite mode refusal. Final focused and
strict checks passed after those corrections; no authority or output limit relaxed.

Prior strict aw-tools/minimal aw-tools/kernel alloc and dependency cuts 94/249/1
remain retained evidence, not reruns. Manifests, lock/toolchain, original manager
and signed finite Read/Through-ACK/Finish/Get/Cancel modules remain unchanged.
Broader workspace/platform/performance and pinned-toolchain qualification stay open.

### Exact Git state, scope and continuation

HEAD is `5abaf42f23ee8ff9c350fef80c6bfd7555e3e94f` on main, **27 ahead / 0 behind**
recorded origin/main `f33c8c29219836ad76092e8ccc7b71d10bfed8f7`.
Typed Send is qualified and uncommitted: **17 paths, ten Rust + seven docs;
sixteen tracked modifications, one new Rust module, empty owned index**.
All six owned durable jobs are terminal, fully consumed and ACKed. No owned job
remains live. Exact source identities and job IDs are in the latest plan TODO.
No fetch/push, second commit, tag/release/deployment, new branch/worktree or history
rewrite. Unrelated work/staging stays opaque; reserved UX and physical Sandbox
remain untouched. Historical Appendices A–D and November 29 handoffs are preserved.

Revalidate this exact Send slice before the next commit or continuation. Preserve
its queue handoff/response distinction, exact captured grants/namespace, original
replay and factual versus uncertain outcomes. Preserve all signed finite operations
and original reconciliation. Select the next concrete original-owner operation or
actual native consumer from the foundation queue; Send is not a generic execution port.

Generic invocation, Hook/Context execution ports, callback expiry, root causal
limits, broader Route/Strategy/State, independent auxiliary selection, admitted
old/new overlap, continuation/State retirement and full HP-1–3/V1–V7 remain open.
Fixed host Hooks first, exact unchanged dependencies, original CAS/replay/current
authority and active-Turn self-MCP busy refusal remain. Commit only on a current
user request with configured signing, expected parent and exact owned paths.

### Commands executed

```sh
export AW_BASH=/nix/store/9g53s4a9kv7k5xbfjhyaxjymgw62di6r-bash-interactive-5.3p9/bin/bash
cargo test -p aw-process --lib --locked --offline prepared_process_input_ -- --test-threads=1
cargo test -p aw-agent-core --lib --locked --offline mixed_authority_fence_ -- --test-threads=1
cargo test -p aw-tools-adapter --no-default-features --lib --locked --offline finite_send_ -- --test-threads=1
cargo test -p aw-tools-adapter --no-default-features --lib --locked --offline process_input_distinguishes_prepare_refusal_from_committed_owner_loss -- --test-threads=1
cargo test -p aw-tools-adapter --no-default-features --lib --locked --offline finite_cancel_ -- --test-threads=1
cargo test -p aw-tools-adapter --no-default-features --lib --locked --offline stdin_is_explicit_bounded_and_closed_by_default -- --test-threads=1
cargo test -p aw-tools-adapter --no-default-features --test finite_job_ack --locked --offline -- --test-threads=1
cargo test -p aw-tools-adapter --no-default-features --test finite_job_read --locked --offline -- --test-threads=1
cargo clippy -p aw-agent-core -p aw-process -p aw-tools-adapter --no-default-features --lib --locked --offline --no-deps -- -D warnings
cargo check -p aw-cli --bin aw --locked --offline
cargo check -p aw-cli --bin aw --no-default-features --features minimal --locked --offline
```

The Send/native and strict/build commands were rerun after the final wire-order
correction. Other focused results above apply to their unchanged source. Earlier
full Get/status/payload regression counts are retained from the prior checkpoint.

### Owned durable jobs

All streams were consumed completely before ACK; all six jobs are terminal with
zero retained bytes. Only the initial receiver-loss diagnostic was cancelled.

| Job | Outcome |
|---|---|
| `92ccd4ca-78c4-483f-a28f-2ae6d255b49a` | Exact signed Cancel commit and publication succeeded |
| `a533bdc0-64c9-4150-9382-0bfef0ddfe30` | Initial Process owner-loss test hung; cancelled, diagnosed and corrected |
| `475b168f-0d91-47bb-975a-7c56862dd138` | Four Process + two authority tests and new admitted native Send passed |
| `36a08906-7f80-42fe-a90e-150d38cb6528` | Strict core/Process/adapter and default/minimal CLI passed |
| `54439836-0c14-4704-94ed-bbfd5441b9f8` | Initial 18 adapter/native focused tests passed |
| `0e1de8b7-3071-4d69-8e3f-3ca21254bcda` | Final four Send groups, all four finite_job_ack consumers and strict/default/minimal checks passed |

### Exact owned paths and SHA-256 identities

Final scoped verification matched all ten source hashes, the seventeen-path
worktree and empty owned index. All 225 distinct local documentation targets
checked from the seven owned documents exist; no protected path was inspected.
Historical Appendices A–D and both November 29 handoffs match HEAD. All six owned
jobs were rechecked terminal with zero retained/unacknowledged bytes. Scoped
formatting and whitespace checks passed.

- `crates/aw-agent-core/src/tool.rs`
- `crates/aw-process/src/lib.rs`
- `crates/aw-tools-adapter/src/finite_job_send.rs`
- `crates/aw-tools-adapter/src/job_host.rs`
- `crates/aw-tools-adapter/src/job_runtime.rs`
- `crates/aw-tools-adapter/src/job_tools.rs`
- `crates/aw-tools-adapter/src/jobs_tools.rs`
- `crates/aw-tools-adapter/src/lib.rs`
- `crates/aw-tools-adapter/src/process.rs`
- `crates/aw-tools-adapter/tests/finite_job_ack.rs`
- `.agents/docs/CURRENT_HANDOFF.md`
- `.agents/archive/2026-q4/notes/AW-LIVE-HARNESS-FULL-COMPREHENSIVE-HANDOFF-2026-11-30.md`
- `.agents/archive/2026-q4/notes/AW-LIVE-HARNESS-NEXT-AGENT-2026-11-30.md`
- `.agents/plans/live-programmable-harness-2026-11-28/README.md`
- `.agents/plans/live-programmable-harness-2026-11-28/API_AND_PROTOCOLS.md`
- `.agents/plans/live-programmable-harness-2026-11-28/FOUNDATIONS.md`
- `.agents/plans/live-programmable-harness-2026-11-28/TODO.md`

| Source | SHA-256 |
|---|---|
| `crates/aw-agent-core/src/tool.rs` | `4f41d3ba3bd2a12af3713ab33717b7acb2bf17d8a979c6c1a154d6707a22fa2b` |
| `crates/aw-process/src/lib.rs` | `394a5ef73d62e1b4105314bed8b141b5b577bfa4dec0d61438dff88a571f3232` |
| `crates/aw-tools-adapter/src/finite_job_send.rs` | `1aca41dbefb945f60851c317c56dcb328a4e16096fe16ef8d4f439ba34bb3c9b` |
| `crates/aw-tools-adapter/src/job_host.rs` | `e20840fc488059b3b7c6d401bce2ec549dcd2f4f3dc6470af9c1531e1ca4455e` |
| `crates/aw-tools-adapter/src/job_runtime.rs` | `d8b1f450aad549bbb0077ccedba22b5ba91fd7cbd25e78aa16a292555005f1f9` |
| `crates/aw-tools-adapter/src/job_tools.rs` | `1df88c6d4e43c0414d3cdbd81469d6098588243624ad3fe2aa7575f06626c4bc` |
| `crates/aw-tools-adapter/src/jobs_tools.rs` | `119bd19ccaa8eef892989c4861f3b47909333352805e43fddabd01ce3e212a29` |
| `crates/aw-tools-adapter/src/lib.rs` | `d22b8af673599e3ea6605b36cf4be04dc0a16a6fc7a51bd56a7550e6dae6f664` |
| `crates/aw-tools-adapter/src/process.rs` | `a1493c7665b4e68d278f3761e85aff3911b0202b1ecda1c2c16ed51dfff2e83b` |
| `crates/aw-tools-adapter/tests/finite_job_ack.rs` | `03d8a508e76844520a5c5f36944794d5aff0098fc56705617ca98931bd5b0199` |


## Signed Send and typed List checkpoint — 2026-11-30

The prior seventeen-path Send checkpoint and all ten source hashes matched.
The user-authorized commit is `05ac5f3ef4749d6ac5bd21e5bc79b1110077b92b`,
`feat(jobs): expose typed finite input through the original owner`,
at **2026-11-30 12:53:05 +08:00** (Git records 04:53:05Z).

Exact parent: `5abaf42f23ee8ff9c350fef80c6bfd7555e3e94f`.
Exact tree: `7e88527b7b059f5445fdd66edc52ad7d68f82f78`.
Configured SSH signing was preserved. The existing configured public key/principal
verified the signature through a temporary allowed-signers file without changing
Git configuration. Exact parent/tree/path and unchanged source checks preceded
atomic main publication. Only the seventeen owned real-index entries advanced;
unrelated staging remained opaque. No fetch or push occurred.

### Implemented boundary

- Public borrowed `JobsList<'a> { cursor, limit }` and
  `JobRuntime::list_jobs(&ToolContext, request)` share unified exposed-root listing
  with JobsKind::List. The wire edge passes its already captured original host.
  Defaults remain min(20, configured ceiling); cursors remain opaque and bounded.
- `JobListRead` captures independent exact jobs_list Read, original generation,
  host, namespace and execution owner before router callbacks. It checks the
  original Actor gate and exact binding before and after each awaited list/get,
  observes invocation and causal cancellation promptly, and checks before output.
  Metadata needs no jobs_get/jobs_read/jobs_ack or producer payload grant.
- One retained original AgentJobRouter supplies mixed Store ordering and each
  Agent's current owner projection/ACL checks. The finite fallback retains the
  original ExposureIndex, cursor encoding/MAC and ownership. No second index,
  ledger, scheduler, all-owner atomic snapshot or new authority owner is added.
- Each original root now carries its own continuation position. Whole content
  bytes include provenance and continuation; a non-fitting row stays ahead of the
  returned cursor, including on the final fetched page. With no consumed position,
  an oversized first live row yields Limit. Known expired/unexposed roots advance; inaccessible mixed
  references retain their original non-disclosing skip behavior. Unexpected
  manager failures remain errors through the narrow listing lookup.
- A finite row's later provenance Limit stops before that row while retaining
  fitting earlier rows. A failed projection rechecks the original manager so
  retention between status/provenance reads consumes only known missing output.
  Legacy JobHost::list_jobs and the general reference resolver are unchanged.
- Listing grants no payload bytes, delivered-prefix credit, ACK, release or
  Process effect. Signed Read/Through-ACK/Finish/Get/Cancel/Send and original
  Interrupted Control reconciliation remain intact.

### Executed qualification and corrections

**17 distinct focused tests passed (eight new):** five grouped typed List tests;
one host cursor/retirement/reference test; three original exposure-index tests;
one original limit/schema test; five admitted native consumers in finite_job_ack;
one admitted native read consumer; and one new real Store-backed mixed consumer.

The 512-byte adapter consumer proves exact jobs_list-only authority, complete
newest-first pages and untouched payload/credit/ACK. The durable consumer uses
the actual SessionStore, AW Router, Agent and Store journal; its 1024-byte bound
accommodates original canonical identity and cursor size. It observes Agent B,
finite Job, Agent A in original publication order, including idle/running current
Agent status, and restores the successful native Read from the original journal.
Grouped tests cover exact grant revoke/regrant, namespace A→B→A, parked router
list/get, both cancellation sources, final-page truncation, unavailable roots,
oversized first/later rows and native/wire parity.

Strict adapter library Clippy with -D warnings and default/minimal CLI checks
passed. Minimal retains only configured_agent_options/local_provider_account
warnings. Rust/Cargo 1.95.0 were re-read; pinned 1.98.1 remains unqualified.

The initial adapter consumer incorrectly expected a denial error receipt. An
entered Read returning Err is recorded by the original Agent as Interrupted with
no output, unlike a known Control refusal receipt. Its fixture now exposes roots
in a completed prior Turn and derives expected refs from original AuditJournal
receipts, preserving failed-Turn context rules and no Read reconciliation.
Extraction-only unused import/budget warnings were removed. Review closed the
later-row Limit and status/provenance retirement gaps, preserved unexpected owner
errors, and retained the wire edge's original host. Final qualification passed
after these corrections; no output ceiling or authority requirement was relaxed.

Prior Send-specific queue/core/Process tests, strict aw-tools/minimal aw-tools,
kernel alloc and dependency cuts 94/249/1 remain retained evidence, not reruns.
Manifests, lock/toolchain, original manager, core/Process and signed finite operation
modules are unchanged. Wider workspace/platform/performance qualification remains
open.

### Exact Git state, scope and continuation

HEAD is `05ac5f3ef4749d6ac5bd21e5bc79b1110077b92b` on main, **28 ahead / 0 behind**
recorded origin/main `f33c8c29219836ad76092e8ccc7b71d10bfed8f7`.
Typed List is qualified and uncommitted: **16 paths, nine Rust + seven docs;
fourteen tracked modifications, two new files, empty owned index**.
All five owned durable jobs are terminal, fully consumed and ACKed. No owned job
remains live. Exact source identities and job IDs are in the latest plan TODO.
No second commit, fetch/push, tag/release/deployment, new branch/worktree or history
rewrite. Unrelated work/staging stays opaque; reserved UX and physical Sandbox
remain untouched. Historical Appendices A–D and November 29 handoffs are preserved.

First revalidate this exact List slice. Its delivered contract is exposed roots
with cursor/limit. DL-200 ref/scope=children|tree|turns selection, publication
high-water snapshots, Store restore fencing and full tuple/ancestor migration
remain open; no atomic multi-owner or final combined ACL snapshot is claimed.

The next bounded candidate is typed finite Subscribe through the original
JobHost::subscribe_finite/SourceEventBook owner. Qualify original canonical rules,
host-minted recipient, exact jobs_subscribe Control and namespace/cancellation
through commit, producer preflight and existing replay before extracting it.
The source audit identified a pre-recipient denial replay case requiring a test:
the Ready branch expects recipient fields even when an earlier denial had none.
Wake-recipient minting persists original Store admission; claim-before-mint and
admitted Control order therefore matter. Preserve canonical event-order/Auto/rev
replay normalization and the original stored recipient, source-book generation,
terminal checkpoint and later receiver ACL/Input admission. Qualify lock order:
the existing blocking subscribe method calls producer authority while holding
transition custody, so do not wrap it blindly in new authority/runtime guards.
Use original preflight plus compatible nonblocking commit composition; preserve
factual installed/cleared generation after later projection failure. Do not claim
an atomic Store/JobHost transaction or broader producer fence. Keep this separate
from generic events_subscribe, event registries and dispatch ports.

Generic invocation, Hook/Context execution ports, callback expiry, root causal
limits, broader Route/Strategy/State, independent auxiliary selection, admitted
old/new overlap, continuation/State retirement and full HP-1–3/V1–V7 remain open.
Fixed host Hooks first, exact unchanged dependencies, original CAS/replay/current
authority and active-Turn self-MCP busy refusal remain. Commit only on a current
user request with configured signing, expected parent and exact owned paths.

### Commands executed

```sh
export AW_BASH=/nix/store/9g53s4a9kv7k5xbfjhyaxjymgw62di6r-bash-interactive-5.3p9/bin/bash
cargo test -p aw-tools-adapter --no-default-features --lib --locked --offline native_jobs_list_ -- --test-threads=1
cargo test -p aw-tools-adapter --no-default-features --lib --locked --offline typed_jobs_list_host_ -- --test-threads=1
cargo test -p aw-tools-adapter --no-default-features --lib --locked --offline exposure::tests:: -- --test-threads=1
cargo test -p aw-tools-adapter --no-default-features --lib --locked --offline job_list_schema_and_default_narrow_to_runtime_retention_limit -- --test-threads=1
cargo test -p aw-tools-adapter --no-default-features --test finite_job_ack --locked --offline -- --test-threads=1
cargo test -p aw-tools-adapter --no-default-features --test finite_job_read --locked --offline -- --test-threads=1
cargo test -p aw-cli --test jobs_list --locked --offline -- --test-threads=1
cargo clippy -p aw-tools-adapter --no-default-features --lib --locked --offline --no-deps -- -D warnings
cargo check -p aw-cli --bin aw --locked --offline
cargo check -p aw-cli --bin aw --no-default-features --features minimal --locked --offline
```

All final commands passed on the final source. The initial single adapter List
consumer command failed on the fixture assumption described above, then passed
in the full finite_job_ack consumer run. Earlier unchanged checks are retained
evidence as identified above.

### Owned durable jobs

All streams were consumed completely before ACK; all five jobs are terminal with
zero retained bytes. The initial failed consumer fixture was corrected and rerun.

| Job | Outcome |
|---|---|
| `fefc3b82-9283-4ee7-ae37-7fcdca169072` | Exact signed Send commit and main publication succeeded |
| `24f17c38-b456-4965-98e0-0b55e01e3cbd` | Four initial List groups and host test passed; adapter fixture denial assumption failed |
| `4ff65e82-fa93-4408-9c07-bb92659a55a8` | Real Store-backed admitted mixed List consumer passed |
| `7560d358-f9db-4a91-bbae-73308d0cf426` | Strict adapter and default/minimal CLI passed |
| `27d6756e-49d8-44b2-b451-da65122aa3c5` | Final sixteen adapter/exposure/native tests passed |

### Exact owned paths and SHA-256 identities

Final scoped verification matched all nine source hashes, the exact sixteen-path
worktree and empty owned index. All 225 distinct local documentation targets
checked from the seven documents exist; no protected target was inspected. The
eighteen explicitly preserved source/manifest/historical paths match HEAD, and
historical Appendices A–D are byte-identical to HEAD. All five owned jobs were
rechecked terminal with zero unacknowledged bytes.

Nine Rust paths plus the seven documentation paths below form the sixteen-path
checkpoint. Fourteen tracked modifications, two new files, empty owned index.

| Rust path | SHA-256 |
|---|---|
| `crates/aw-tools-adapter/src/exposure.rs` | `be6684e0dce018c532051969bcdaf7eb329ff0d805565edaabf4b19c29b3db2c` |
| `crates/aw-tools-adapter/src/job_host.rs` | `b6dcc0cfefbc29813ac825dc366b157059b055325f79053fb4bac4c35134afec` |
| `crates/aw-tools-adapter/src/job_runtime.rs` | `ba7aac3c1b25603044f2afd95a28e3934d077ca9d3413a92e849606b58f01e48` |
| `crates/aw-tools-adapter/src/job_tools.rs` | `d52c52a1b59d315b7963fc32c79fff47b637ccb6fa5d3151d0d1661531a00987` |
| `crates/aw-tools-adapter/src/jobs_tools.rs` | `6f3621aebe65bea41a33628a24e84d06e5d04839db0e8c8eb7ca631f4d25595f` |
| `crates/aw-tools-adapter/src/jobs_list.rs` | `bc2337fe2450a2923f4a4023d580e6e328173df225cd6ed437db8c94600aee89` |
| `crates/aw-tools-adapter/src/lib.rs` | `b12ab29d8ebd7aabb57bc395a0956d9befb4f2d411d9c06eb4eef9cb41c1f1fb` |
| `crates/aw-tools-adapter/tests/finite_job_ack.rs` | `161d9066bfdc389370e95960b544163b78b8ff6a45ebf43e5e748d1601423b4e` |
| `tests/jobs_list.rs` | `fa4a071bf09fb29b561985e3b5dfe25c6cc4700f049a7a376dfa98e4c483c49b` |

Documentation:

- `.agents/docs/CURRENT_HANDOFF.md`
- `.agents/archive/2026-q4/notes/AW-LIVE-HARNESS-FULL-COMPREHENSIVE-HANDOFF-2026-11-30.md`
- `.agents/archive/2026-q4/notes/AW-LIVE-HARNESS-NEXT-AGENT-2026-11-30.md`
- `.agents/plans/live-programmable-harness-2026-11-28/README.md`
- `.agents/plans/live-programmable-harness-2026-11-28/API_AND_PROTOCOLS.md`
- `.agents/plans/live-programmable-harness-2026-11-28/FOUNDATIONS.md`
- `.agents/plans/live-programmable-harness-2026-11-28/TODO.md`

## Signed List and typed finite Subscribe

`main` at `99047726b5d48bb209a5922ec57512357d93e86a`, 29 ahead / 0 behind recorded `origin/main`. No fetch, commit or push in this turn.

- `JobRuntime::subscribe_finite(ctx, FiniteJobSubscribe { reference, revision, rules })` replaces or clears one original finite source's rules. The caller cannot choose a recipient. Native and model calls use the same canonical replay fingerprint; the finite API cannot dispatch an Agent subscription.
- Claim against the captured host before host-minted wake admission. A refusal before mint replays without a recipient. Otherwise revalidate the stored recipient and canonical source, never remint or re-resolve the requested contextual ref. Send and Cancel now also pass their already captured host to the original claim.
- Producer proof is preflight. At source replacement hold the exact `jobs_subscribe` Control and Actor grant; try-lock the original namespace and transition, check execution owner, revision and both cancellation sources. The constructor and terminal checkpoint still share the same source book. A late gate or projection failure retains the actual active/cleared generation. No cross-Store transaction or stronger producer fence is claimed.
- Next: review this slice before any requested commit. The wider DL-200 Jobs cursor/high-water and ancestor-authority work, generic invocation/Hook/Context ports, old/new overlap and HP-1–3/V1–V7 remain open. No change to original Interrupted Control reconciliation.

**Executed (Rust/Cargo 1.95.0, locked/offline):** 33 final-source tests passed:
22 adapter `--lib job_runtime::tests::`, five adapter `--test finite_job_ack`,
four `aw-tools --lib job_event::tests::`, the Store-backed `aw-cli --test jobs_list`
(native List then native Subscribe in separate journaled Turns), and
`aw-cli --lib group_membership_change_fences_wake_and_history_without_agent_rev_fanout`.
Five `native_jobs_list_` tests also passed during baseline revalidation.
Strict no-default adapter/aw-tools library Clippy (`--no-deps -- -D warnings`),
minimal CLI check and scoped rustfmt passed. Minimal CLI retains the two known
dead-code warnings; no test failures. Prior dependency cuts are retained, not rerun.
No 1.98.1, workspace-wide or platform qualification.

**Owned scope (empty index):** adapter `src/{finite_job_subscribe,finite_job_cancel,finite_job_send,job_host,job_runtime,jobs_tools,lib}.rs`,
`crates/aw-tools/src/job_event.rs`, `src/agent_jobs.rs`, `tests/jobs_list.rs`, this TODO,
`CURRENT_HANDOFF.md` and the comprehensive/next-agent November 30 handoffs in
`.agents/docs/`. Thirteen tracked modifications, one new Rust file. No live owned jobs.

## Durable root pagination

The mixed Store-backed exposed-root list now fixes membership at the first page's `commit_log.seq` high-water. An older reservation first **published** after that point stays out of all continuations; a fresh list can see it. The established root order (Agent creation / finite reservation position, unique in this projection) is unchanged. Status and View rights remain live; this is not a frozen list of grants or a snapshot of Job output.

First-page head and rows, or resumed cursor validation and rows, use one short read transaction. Resumed finite rows check the original indexed reservation/publication evidence. Per-row continuations seal the cut and scan position, binding the original router generation, exact caller/Agent, list grant, Store ID and restore generation. Old router tokens have no safe cutoff and are rejected. No cursor table, schema migration, Event reader, new authority or dependency. The adapter and Store use the same `aw_tools::jobs_list` page types.

This Store slice did not change the fallback or the low-level legacy position API. The [following slice](#in-memory-root-pagination) covers the in-memory fallback. Full `ref`/children/tree/turns tuple traversal, ancestor gates and broader harness foundations remain open.

**Qualification (locked/offline, Rust/Cargo 1.95.0):** the original mixed-router regression returned two rows on resume where one was eligible. Ten distinct tests passed after the fix: two Store integration tests (`--test store mixed_`, including a real owner backup/restore and live View revocation), the Store Event projection test, the mixed-router regression (including wrong origin/grant and tampering), the journaled CLI `--test jobs_list` consumer, and five adapter `native_jobs_list_` cases. Strict no-default Store/adapter/aw-tools library Clippy and scoped rustfmt passed. Minimal CLI passed with the two known dead-code warnings. No workspace-wide, performance or pinned 1.98.1 qualification. The previous Subscribe suite is retained evidence, not a full rerun.

**State at this checkpoint:** still on signed `99047726b5d48bb209a5922ec57512357d93e86a`, 29/0 vs recorded origin/main. In addition to the prior fourteen paths: Store `src/{lib,store_scope,event_projection,job_exposure,job_exposure/pager}.rs` and `tests/store.rs`; aw-tools `src/{lib,jobs_list}.rs`; adapter `src/agent_jobs.rs`. Combined: 23 owned paths (20 tracked modifications, three new Rust files), empty owned index. No live owned jobs or Git publication.

## In-memory root pagination

- [x] Keep the no-Store `jobs_list` publication cutoff across both page and per-row resumes. Reservation still determines order and consumes recoverability capacity; hidden release never reuses a position. Re-publishing is idempotent.
- [x] Bound page work without copying or filtering the full index. Each insertion records the older neighbor and changes at most one predecessor link. A continuation follows the links as of its first page, cloning at most `limit` rows; late insertions need at most a binary search per returned row. Total link history is linear in publications, not in traversals.
- [x] Keep cutoff and resume position in fixed-size, random-handle cursors authenticated for the original JobHost and current actor/grant. One grant fingerprint verifies the incoming cursor and signs every row; projection rechecks that same grant before returning. Uses the already locked `hmac 0.12.1`; old tokens fail closed. No snapshot table, new lifecycle owner, or persisted state.
- Verification: the old host returned two roots on resume instead of one. On final source, 17 tests passed locked/offline: adapter lib filters `fallback_list_` (2), `jobs_list_` (6), `exposure::tests::` (4), `job_host::tests::exposed_` (2), and `constructor_wake_precedes_fast_roots_and_is_replay_semantics` (1); CLI `--test jobs_list` and mixed-root router regression (1 each). Includes 62 overlapping cuts, tampering, host replacement and revoke/regrant during projection. Strict no-default adapter Clippy, scoped rustfmt, diff check and minimal CLI check passed (two existing dead-code warnings). Rust/Cargo 1.95.0 only; no workspace-wide qualification or benchmark.
- Scope beyond [durable paging](#durable-root-pagination): `crates/aw-tools-adapter/src/{exposure,job_host}.rs`, adapter `Cargo.toml` and root `Cargo.lock`. Combined: 26 unstaged owned paths on signed List `9904772`; three new Rust files. No commit or push.
- At this checkpoint explicit anchors and shared-position ties were not implemented. The first bounded case follows below. The separate legacy Store position API is unchanged.

## Explicit finite Job children

`jobs_list({"ref":"j:<id>","scope":"children","limit":2})` and native `JobRuntime::list_finite_children(ctx, reference, JobsList { cursor, limit })` list the direct children of an exposed finite Job on its original host. With a finite ref, `children` is the default. Without either selector the original mixed-root page is unchanged. Agent, Turn, Node, tree and turns selectors are not aliases for this operation. Legacy manager-only restart admissions do not publish unified roots; listing does not fabricate that missing fact.

- A Graph's Node coordinates are fixed when the Graph is published. Nodes tied at that position are ordered by canonical ref (1, 10, 11, …, 2). Pagination walks that order directly; it never clones the Graph plans. A Process returns empty only after the same visibility checks. Get and List share one compact Node receipt from the manager's single-lock status read; List does not read payloads or earn delivery credit.
- A continuation authenticates the original host, current actor/grant, canonical anchor, publication and last returned coordinate. A routed reservation cannot first publish with its router detached. A published routed anchor never downgrades to a local-only child lookup. The original Store independently checks current viewer access and original producer/publication evidence; Store restore and View replacement invalidate old cursors. Root and child cursors are not interchangeable.
- Scope: adapter `src/{agent_jobs,exposure,finite_job_get,job_host,job_tools,jobs_list,jobs_tools}.rs`; aw-tools `src/filesystem/job_manager.rs`; Store `src/job_exposure/pager.rs` and `tests/store.rs`; CLI `src/agent_jobs.rs` and `tests/jobs_list.rs`. No schema or dependency change for this slice.
- Qualification: 26 focused tests passed on final source with `--locked --offline`. Adapter lib filters: `finite_children_list_`, `exposure::tests::`, `fallback_list_`, `jobs_list_`, `finite_get_`, `job_host::tests::exposed_` (21). Manager terminal/Node facts (1); Store publication, View and real backup/restore (1); CLI exact caller binding, mixed-root regression and journaled `--test jobs_list` (3). The fixture pages 12 tied Nodes at 512 bytes; the journaled consumer detaches/reattaches the durable router and checks no output credit. Strict no-default Store/adapter/aw-tools library Clippy, scoped rustfmt, diff check and minimal CLI passed (two existing dead-code warnings). Rust/Cargo 1.95.0 only; no workspace-wide or cross-platform qualification.
- Still on signed `9904772`: 30 owned paths cumulatively (27 tracked modifications, three new files); empty owned index. No commit or push.
- Next bounded traversal candidate: direct finite Jobs of a local Turn. Distinguish inherited Turns (no fabricated destination Jobs); Agent direct children, recursive ancestor checks and turns timelines remain open.

## Direct finite Jobs of a Turn

`jobs_list({"ref":"t:3","scope":"children","limit":2})` and `JobRuntime::list_turn_children(ctx, "t:3", JobsList { cursor, limit })` list direct published finite Jobs of a Turn of the **current Agent**. A canonical Turn ref works too; `children` is the default with a ref. Without a ref or scope, the original mixed-root listing is unchanged.

- History proves locality from the original run and authorized prompt/result, not from a matching Job ref or the Session allocator. A visible inherited Turn returns **no destination-local rows and no cursor**, even if an exposure claims that parent. Missing, foreign or ambiguous Turns fail closed.
- Within the Turn, order is descending **original publication** sequence, not reservation time. Page and per-row cursors retain the first read transaction's cutoff. They bind the Store/restore, router generation, exact Agent/session/branch, Turn, viewer, View and original node disclosure generation, and list grant. Later publication of an old reservation cannot enter a resumed page.
- Without a Turn/publication index, each page may revisit the project's bounded published slice (at most 8,192 exposures in the live generation). The query excludes released reservations at the index, checks the Turn before probing original commits, and keeps at most `limit + 1` ordered candidates. No schema migration or new Job owner.
- Status comes from the original finite host; no payload read, producer-tool grant, output delivery credit or ACK. The Store proof, attached router and captured Read authority are rechecked before disclosure. No host-only fallback for a detached history router.
- A sealed prefix requires destination View, its bound HistoryGrant (user or live member of the exact Domain group), and original manifest disclosure. An independently authorized local continuation does not borrow its prefix's grant. Replacing View or original local history access invalidates an old cursor even after regrant.
- Qualification: **40 distinct focused tests** with `--locked --offline`: Store history, pager, query plan and cursor regressions (13); adapter Turn selector, malformed-page validation, budget/retirement, final authority checks, Graph/Get/root and exposure regressions (24); CLI exact caller, mixed roots and journaled integration (3). The journaled Turn creates two Jobs, resumes at `limit:1` using its canonical ref, rejects root/Graph cursor substitution and router detachment, and leaves all four Nodes' output delivery credit at zero.
- The full no-default adapter test run also passed (303 unit + 6 integration; overlaps the focused checks). Strict no-default adapter all-targets Clippy, Store library Clippy, scoped rustfmt, `git diff --check` and minimal CLI check passed (two existing CLI dead-code warnings). Rust/Cargo 1.95.0; no workspace-wide, cross-platform or performance pass claimed. Strict Store all-targets Clippy remains red outside this slice (`tests/context_flow.rs`, `src/host_operation.rs`). Pager reads were verified after restore; a separate membership write on a just-restored live Store reported a stale Event projection requiring reopen, not qualified here.
- Cumulative owned scope on signed `9904772`: 33 unstaged paths (28 tracked modifications, five new Rust files). This slice adds `crates/aw-store/src/history_owner.rs` to the tracked scope and creates `src/history_owner/turn_children.rs` and `src/job_exposure/turn_page.rs` under that crate. Owned index empty; no commit or push.
- Next: direct Agent children; recursive `tree` with ancestor reauthorization and `turns` timelines remain separate. The legacy Store position API is unchanged.

## Direct children of the current Agent

`jobs_list({"ref":".","scope":"children"})` and native `JobRuntime::list_agent_children(ctx, ".", JobsList { cursor, limit }).await` list the current Agent's immediate delegated Agents and published finite Jobs from all its Turns. `a:<current>` or the exact current Agent ref works too. Explicit `scope:"children"` alone selects the current Agent; omitting **both** ref and scope still lists mixed project roots. Other Agent anchors are not retargeted to the caller's finite host.

- Delegation and shared history are different relations. An Agent row needs the original local Session/branch publication, original delegation admission, matching creator/parent binding and current child View. A history fork, unrelated Agent, Turn or Graph Node is not a direct Agent child. Hidden targets do not occupy row or lookahead slots.
- The two owners share one publication order: original Agent creation or original finite Job publication, descending. The first read transaction fixes the cutoff for both membership and delegation evidence. A delayed publication is visible to a fresh listing only. No synthetic positions or cursor exchange with roots, Graphs or Turns.
- Cursors bind the parent, viewer, grant, Store/restore and live pager. Before returning, the adapter rechecks the page proof over the exact child Agents, including the private lookahead that justifies a continuation, and their current View generations, then the captured router and grant without another callback. Target revocation invalidates in-flight disclosure; resuming a cursor checks today's target visibility rather than restoring the old grant.
- A child Agent row exposes only its canonical ref, lifecycle and revision. A finite row comes from the original Job host and producer evidence. Neither reads history, queue contents or output; neither earns delivery credit. No schema migration or new dependency.
- Parent-edge discovery uses the existing parent index and bounded top-K memory, not a new publication-order index. A page can revisit 320,032 parent relations; the limit is a safety ceiling, not a latency claim. The finite scan checks the raw 8,192-exposure cap before probing immutable commits. Agent discovery and final Store proof run off the async executor and observe cancellation.
- A Store-published finite row can briefly precede its host's expose step. That window now returns a retryable conflict, not a consumed/retired cursor position. Caller-selected hidden anchors still appear unavailable.
- Qualification on L5, `--locked --offline`: all 316 no-default adapter tests (310 unit + 6 integration); 11 Store checks (`--lib job_exposure::`, integration filters `agent_children_`, `turn_children_page_`, `finite_children_scope_rechecks`, `mixed_root_cursor_rechecks`); 3 CLI tests including the real journaled list. The fixture pages two finite Jobs and a delegated Agent, excludes a history-only fork, rejects foreign anchors/cursors and checks zero output credit. Tests also cover revoking a lookahead-only View, corrupt projections, restore, the publish/expose gap, and cancellation while either Store worker is blocked.
- Strict no-default adapter all-targets and Store library Clippy, minimal CLI, scoped rustfmt and diff checks passed (two existing minimal CLI dead-code warnings). Rust/Cargo 1.95.0; no workspace-wide, cross-platform or performance qualification. The prior unrelated Store all-targets lint limitation is unchanged.
- Cumulative scope: 35 unstaged owned paths on signed `9904772` (28 tracked modifications, seven new Rust files); empty owned index. This slice adds `crates/aw-store/src/job_exposure/{agent_edges,agent_page}.rs`. No commit or push.
- Remaining: other-Agent anchors need routing to their original finite hosts; recursive traversal must reauthorize every relevant ancestor. Neither `tree`, `turns` nor the legacy Store position API changes in this slice.

## Direct children of another live Agent

`jobs_list({"ref":"a:<id>","scope":"children"})` and `JobRuntime::list_agent_children` accept a visible foreign Agent in the same Store. A relative Agent resolves in the caller's project; an exact canonical Agent can select another project. The caller remains the executing Agent. No change to `.`, no-anchor mixed roots, or local Turn and Graph children.

- The existing live-owner registration optionally carries a weak reader for the target's original finite Job host. Registration checks the same Store, exact Service/session/branch, original tool registry, journaled runtime, and router namespace. The reader pins the runtime generation, host instance and router slot epoch. A queue or wake handle alone cannot supply status, even for an empty page.
- The journaled caller needs its own `jobs_list` Read and current View of both Agents; neither target tool grants nor caller producer/payload grants substitute. The Store checks both bindings, View generations and target writer epoch in the page and final proof transactions. Child Agent rows and Agent lookahead need their own View. No target activation, wake, output read, ACK or delivery credit.
- A fresh constructor cannot adopt an existing Store reservation. Local exposure evidence binds the canonical finite ref, original host and publication router epoch through retirement. A stale/unprovable finite row or lookahead fails the page; only a proven published, retired Job can be skipped. In-flight publication is retryable. No scan of a replacement or caller manager.
- Cursors additionally bind the observing host and slot epoch, target registration and writer. Replacement invalidates old cursors even when ref strings, grants or router pointers match again. The worker rechecks Store proof and live registration; final local checks run without another availability callback. The current-Agent query's bounded scans and cooperative cancellation limits still apply.
- No schema or dependency change. Source-native hosts and targets without the original registered finite runtime are not supported by this route. Foreign Turn/finite child anchors, recursive `tree` (including ancestor reauthorization), `turns` timelines, and the legacy Store position API remain separate.

**Tests and verification (L5, Rust/Cargo 1.95.0, locked/offline):**

- `cargo test -p aw-tools-adapter --no-default-features`: **322 passed** (316 unit + 6 integration). Includes wrong target, pending/retired publication, router replacement and reattachment, host replacement, malformed lookahead, cancellation during page/proof work, and no disclosure after authority changes.
- `aw-store`: **16** focused checks across `--lib job_exposure::` and `--test store` filters `agent_children_`, `turn_children_page_`, `finite_children_scope_rechecks`, `mixed_root_cursor_rechecks`, `mixed_job_exposure_positions_`, `hidden_finite_exposure_release_`. Covers each View, target writer transfer and return, Store restore, and cross-traversal cursor rejection.
- `aw-cli`: **13 distinct tests** (6 `agent_jobs::tests::`, root close, host-create activation, 2 stable-Agent cases, original root driver, 2 journaled list tests). The real two-Agent fixture uses separate runtimes and producer/caller principals; native and wire resume the same target traversal with the target's own List grant revoked. `--test jobs_list` also passed 2/2 with `--no-default-features --features durable`. Host-create initially stopped on fixture privacy; rerun passed with a private `TMPDIR` and `umask 077`.
- Strict no-default adapter all-targets and Store library Clippy, minimal CLI build, scoped rustfmt and diff checks passed. Default CLI Clippy completed with one pre-existing `large_enum_variant` (`src/agent_lifecycle/driver.rs:7`); the strict default CLI run therefore did **not** pass. Source-native lifecycle is outside this slice: its fixture hit a private-directory precondition and was not requalified. No workspace-wide, cross-platform, performance or physical Sandbox qualification.
- Signed `9904772` on `main`; **40 cumulative unstaged owned paths** (33 tracked modifications, seven new Rust files), empty owned index. Five newly touched composition paths: `src/actor_owner.rs`, `src/agent_lifecycle.rs`, `src/agent_lifecycle/driver.rs`, `src/main_full.rs`, `src/subagents.rs`. No commit or push.

## Direct children of a foreign finite Job

Follow the exact `provenance.job` from a visible Agent's child row with `jobs_list({"ref":"<canonical job>","scope":"children"})` or `JobRuntime::list_finite_children_routed`. A Graph returns direct Node status in canonical ref order; a verified Process returns an empty page. Foreign Nodes carry the complete target ref, local Nodes retain `j:<id>/n:<coordinate>`. Flat Jobs never search foreign managers.

- The journaled caller keeps its own Agent, `jobs_list` Read and cancellation. The foreign path resolves the original registered host, checks manager exposure and publication there, then proves both exact Views, current writer(s) and the original finite reserve/publish pair in one Store read. The point proof compares the exact target Agent, Turn and initiating producer; it does not enumerate Jobs, read payload, ACK, or grant delivery credit.
- Missing, hidden, reserved/unpublished and retired selected roots share `finite child anchor unavailable`. Do not interpret a failed proof as an empty Process. Changes to the route, registration, caller grant, original Actor/Envelope, writer, either View or Store restore invalidate traversal. The Node projection (including a cursor or byte-budget error) is not disclosed until the final proof passes.
- Controlled callers retain read-only evidence from the original Actor runtime. The final local check does not call custom gates, availability hooks or the writer verifier. Gates without a concrete observation source fail closed. Ungated calls still need the journaled caller, grant and both Views. Admission records Graph/Process kind before exposing a finite Job; replay must match its original constructor.
- Raw JobManager restore/admission can still represent an untyped Job. The finite host does not guess its kind on replay or restart. No new production dependency, schema or live directory. Foreign Turn anchors, recursive `tree` (reauthorize ancestors), `scope=turns` (prove membership, original admission order and disclosure), and the legacy Store position API remain separate.

**Tests and verification (L5, Rust/Cargo 1.95.0, `--locked --offline`):**

- `cargo test -p aw-tools-adapter --no-default-features`: **329 passed** (323 unit + 6 integration). Includes canonical Node order, original grant and Actor replacement, empty Process, hidden/pending/retired roots, no output credit, cancellation during either proof, and a contended target namespace returning Conflict before the lock is released. Strict no-default all-targets Clippy passed; the real gated fixture uses the existing workspace kernel as a dev-dependency only.
- `aw-agent-core --lib`: **139 passed, 1 ignored**; the overlapping all-feature core run passed 307 with 1 ignored. Evidence tests cover writer proof, exact invocation, Envelope revoke/regrant, inactive Actor, unsupported gate, and replacement behind the same shared runtime mutex. `aw-tools --features rw,async,durable,batch --lib filesystem::job_manager::`: **80 passed**. The default-only manager filter selected zero and is not counted. A constructor probe saw the correct kind at first publication, before local exposure, for native Graph and shell/Graph handoffs.
- `aw-store`: **19 focused checks** (`--lib job_exposure::` plus `--test store` filters `finite_children_scope`, `agent_children_`, `turn_children_page_`, `mixed_root_cursor_rechecks`, `hidden_finite_exposure_release_`, `mixed_job_exposure_positions_`). Covers exact publication and producer, independent Views, caller and target writer transfer/return, Store restore, route/pager replacement and cancellation before connection acquisition. A wait can be abandoned immediately; an already-running SQLite statement is not interrupted.
- `aw-cli --test jobs_list`: **3/3** under default and again with `--no-default-features --features durable`. Real journaled Agents with distinct finite hosts: native follows the Graph and wire resumes the target’s next Node. Controlled Turns on the same Actor and writer share the cursor; ungated dispatch on the same Agent cannot resume it. Six CLI router regressions also passed.
- Strict core, Store and tools library Clippy, minimal CLI build, scoped rustfmt and diff checks passed. Default CLI Clippy retained the existing `DriverCommand` large-enum warning; minimal CLI retained two existing dead-code warnings. Not a pinned-1.98.1, workspace-wide, cross-platform, performance or physical Sandbox qualification.
- Signed `9904772`, existing `main`: **44 cumulative owned paths** (36 tracked modifications + eight new Rust files), empty owned index. New to the previous 40-path scope: `crates/aw-tools-adapter/src/jobs_list/finite_children.rs` and `crates/aw-agent-core/src/{control,runtime,tool}.rs`. No stage, commit or push.

## Direct children of a foreign Turn

`JobRuntime::list_turn_children_routed` and `jobs_list({"ref":"<canonical Agent>/t:1","scope":"children"})` list the finite Jobs the target published under that exact Turn, newest publication first. `t:1` and synchronous `list_turn_children` stay local. Same ordinal on another Agent, relative foreign anchors, and plausible Turn refs without an original execution or inherited membership do not qualify.

- The journaled caller keeps its own `jobs_list` Read. The registered target supplies status and original producer evidence, never a target ToolContext, activation or grant. Both Views, the target writer, any admitted caller writer, Turn disclosure, route, Store/restore and caller grant scope the page and cursor. A controlled caller must still have the original Actor/Envelope at disclosure. No answer, payload, ACK or delivery credit.
- The Store uses the original publication cut, not reservation time: a late publication enters a fresh traversal only. The adapter checks every returned ref and the unrendered continuation against the exact Turn and original host. A durable position still awaiting manager exposure is retryable, including lookahead. A proven retired position can advance navigation but contributes no status row. Empty pages, markers and projection errors all wait for the final proof.
- An inherited Turn returns no Jobs and mints no cursor. A legacy branch must contain the original node; its source View and node disclosure still apply. A sealed prefix needs actual span membership, the destination's bound HistoryGrant, a live reader and the original manifest. Unsupported sealed authority roots fail closed if their owner supplies only a decision and no evidence that survives revoke/regrant. Unrelated Store activity is not an authority generation.
- Workers check cancellation between page probes, history links and manifest dependencies. Dropping a wait does not cancel the caller or a target Job; an individual running SQLite statement is not interruptible. No schema, dependency or Git-history change. Recursive `tree`, full `scope=turns` timelines and the legacy Store position API remain separate.

**Tests and verification** (Rust/Cargo 1.95.0 on `pvl-l5`, locked/offline):

- `aw-tools-adapter --no-default-features`: **333 passed** (327 unit + 6 integration); strict all-targets Clippy passed. Covers malformed rows and lookahead, pending exposure, target replacement, caller Envelope withdrawal, and cancellation during either Store wait.
- `aw-store`: **32 focused checks passed** (9 history-owner, 5 exposure, 2 Agent Job Event, 15 children integration, 1 mixed-root cursor). Strict library Clippy passed. Covers both inherited forms staying valid across unrelated writes, relevant revoke/regrant, unsupported sealed roots, late publication, writer/grant separation, restore and cancellation between span links. The routed finite v1 proof layout was retained.
- `aw-cli --test jobs_list`: **3/3 default and 3/3 durable-only**; six router regressions passed. Both live Agents have Turn 1. Native and wire page the target’s Jobs only and resume the same cursor. Direct calls cannot reuse a controlled cursor; crossing the selected Turn, Agent or Graph is rejected. Output credit remains zero.
- Default CLI Clippy and minimal CLI check completed with the existing large-enum and dead-code warnings; the durable-only binary also reported dead code. Not a workspace-wide, pinned-1.98.1, physical Sandbox or cross-platform qualification.
- Signed `9904772`, existing `main`: **45 cumulative owned paths** (36 tracked modifications + nine new Rust files); 39 Rust sources format-checked, scoped diff clean of whitespace errors, owned index empty. New to the previous 44: `crates/aw-tools-adapter/src/jobs_list/routed.rs`. Nothing staged, committed or pushed.

## Finite-root tree listing

`JobRuntime::list_finite_tree` and `jobs_list({"ref":"j:<id>","scope":"tree"})` traverse one finite Job, excluding the root. A Graph's Nodes are leaves: they share its original publication position and page in canonical ref order (`1, 10, 2, …` for ten Nodes). A verified Process returns empty. For another visible Agent, a journaled caller must use the full canonical Job ref. No output read, ACK, producer grant, or delivery credit.

- Tree and children share the Node projector but authenticate cursors under different domains. An equivalent local ref (flat, contextual or canonical) can resume the same tree. Foreign rows retain the target prefix. Existing children cursors and the mixed-root default are unchanged.
- The selected root must still be exposed on the original host. A replacement registration—even the same router reinstalled—cannot adopt a tree publication. A controlled caller must retain its original Actor, Envelope and grant; if it has an admitted writer, the Store verifies it in the same transaction as View and original publication. Direct dispatch cannot resume that Actor’s cursor.
- Rows, empty pages, continuation markers and projection errors wait for the final checks. Local children now also recheck the live root before releasing a result or projection error. Tree traversal creates no directory, schema, scheduler or new stored state.
- **Still open:** Turn-root traversal needs one publication cut and an authenticated frontier that can resume inside a Graph while rechecking the Turn. Agent-root traversal additionally needs every relevant ancestor View rechecked before descent/resume. Neither can be implemented by concatenating independent children pages. Node roots and implicit tree roots are unsupported; `scope=turns` is separate.

**Tests and verification** (`pvl-l5`, Rust/Cargo 1.95.0, locked/offline):

- `aw-tools-adapter --no-default-features`: **336 passed** (330 unit + 6 integration); strict all-targets Clippy passed. Includes byte-limited resume across aliases, scope/Actor substitution, route replacement on an empty Process or Graph page, and retirement in the final foreign registration check.
- `aw-store`: **22 focused checks** (5 exposure unit; 17 integration across `finite_list_scope`, `children_`, `mixed_root_cursor_rechecks`). Strict library Clippy passed. Includes wrong writer, transfer away and back, direct-proof compatibility, and both invocation and causal cancellation.
- `aw-cli --test jobs_list`: **5/5 default and 5/5 durable-only**. Covers native/wire and cross-Turn resume on the same Actor, order across ten Nodes, local/foreign Graphs, untouched Process streams, and both directions of tree/children cursor rejection. Six router regressions passed. Minimal CLI check and default CLI Clippy completed with the previously recorded warnings. Not workspace-wide, pinned-1.98.1, cross-platform or physical Sandbox qualification.
- Signed `9904772` on `main`; same **45 cumulative owned paths** (36 modified + nine new files), 39 Rust sources format-checked, owned index empty. No stage, commit or push.

## Turn-root tree listing

`JobRuntime::list_turn_tree` and `jobs_list({"ref":"t:1","scope":"tree"})` visit the exact Turn's published finite Jobs, newest first. Each Graph status is followed by its Node statuses in canonical ref order before the next Job; a Process contributes only its status. For another visible Agent, supply its full canonical Turn ref. The listing uses the caller’s journaled `jobs_list` Read and the original finite host, never output, ACK, a producer grant or a target ToolContext.

- One Store transaction captures the initial publication cut. A subtree-complete cursor seeks strictly after its publication. An inside-Graph cursor revisits that **exact** original publication at the **same** cut and resumes after the last emitted coordinate. A later publication appears only on a fresh traversal. Between pages a proven retired Graph contributes no remaining Nodes; an unexposed/pending Job is not retirement.
- The host authenticates the Store’s encrypted position, canonical Turn, observer grant and traversal phase (at most 179 ASCII characters). An inclusive cursor also binds the expected Graph. The Store independently checks its seal against the current caller/target Views, writer(s), Turn disclosure, route and restore generation. No frontier table, schema or new dependency. The root window is bounded by the requested limit plus one; Node expansion shares the same row and byte ceilings.
- Even an empty inherited tree needs actual history membership and current disclosure. The local and foreign paths use the same strict evidence rules: supported sealed grants and legacy ancestry can prove empty; composite sealed roots without scoped revision evidence fail closed. Neither an ordinal match nor a shadow publication makes an inherited Job local.
- No page, marker or informative render error escapes on a stale proof. Failed unproven page/finite reads are private (cancellation stays cancellation). A captured registration has an irreversible retirement flag: routers must retire it under their owner lock before replacement/removal. The CLI does so even when the runtime, slot and Service stay the same. No router callback follows the final Turn proof.
- **Next:** Agent-root trees need one Store cut for delegated Agent edges and finite publications, plus a bounded pre-order frontier. Reauthorize every still-relevant ancestor Agent on descent and resume; never traverse a hidden branch via an independently visible descendant. Turns stay out of that work tree; `scope=turns` timelines remain separate.

**Tests and verification** (`pvl-l5`, Rust/Cargo 1.95.0, locked/offline):

- `aw-tools-adapter --no-default-features`: **351 passed** (345 unit + 6 integration); strict all-targets Clippy passed. Tests cover local/foreign byte-limited resume, Graph retirement, malformed or substituted cursors, ordered proof failures, withdrawal during the final registration check, cancellation, and zero output credit. A separate parallel run hit an unrelated shell-cancel failure; its isolated rerun and both complete adapter reruns passed.
- `aw-store`: **33 focused checks** (9 history-owner and 5 exposure unit; 19 integration across `children_`, `turn_tree`, `finite_list_scope`, `mixed_root_cursor_rechecks`). Strict library Clippy passed. Verified inclusive/exclusive seek, late publication, missing inclusive position, writer/route/restore changes, and inherited emptiness across group revoke/regrant.
- `aw-cli --test jobs_list`: **6/6 default and 6/6 durable-only**, plus **six router regressions**. Real journaled local and cross-Agent traversals resume natively or over the wire inside a Graph and continue to the next Job. Minimal CLI check and default CLI Clippy completed with the previously recorded warnings. No pinned-1.98.1, workspace-wide, cross-platform, performance or physical Sandbox qualification.
- Signed `9904772` on `main`; **46 cumulative owned paths** (36 modified + ten new Rust files), 40 Rust sources format-checked, owned index empty. New to the previous scope: `crates/aw-tools-adapter/src/jobs_list/turn_tree.rs`. No stage, commit or push.

## Agent-root tree listing

`jobs_list({"scope":"tree"})` and `JobRuntime::list_agent_tree(ctx, ".", page).await` traverse the current Agent’s work, excluding the root. An explicit Agent selects its own tree; `jobs_list({})` still lists mixed project roots. Siblings are ordered by original publication, newest first. A delegated Agent’s subtree or Graph’s Nodes precede the next sibling. Turns and history forks are not work children.

- The Store captures one publication cut for the entire walk. Both the original child Session creation **and** its delegation admission must be at or below that cut. A finite Job needs its original reservation/publication pair; the publication, not reservation, orders it. Agent status reads only lifecycle and revision by exact owner key.
- Each encrypted Store frontier retains ancestor creation positions and the last Store row. Resume re-proves each edge and current View from the selected root. A hidden ancestor drops its whole queued subtree, including a grandchild with an independent View. The parent resumes strictly after the pruned edge. An inside-Graph replay requires the exact publication, original finite host/registration and last public coordinate. A late publication is visible only on a fresh walk.
- Empty pages, markers and errors that could reveal a row are held until the disclosure proof. One final Store transaction checks the ordered paths (including lookahead), exact caller/root Views, and participating writer epochs. The adapter checks live manager provenance, registration retirement, Actor/Envelope, grant, router slot and cancellation without another policy callback. Neither a queue, an available caller host nor the target’s tool grants can substitute for the original finite host. No output read, ACK, activation or delivery credit.
- The Store seal is a fixed 147 ASCII characters with room for eight delegated edges. A distinct host MAC binds the selected root, observer and optional Graph phase (290 characters with the current Store seal; envelope maximum 307). No schema, dependency or server-side cursor table. Existing Turn v1 wrapper bytes and children cursor domains stay separate.
- Larger Store windows cap logical scan work at 65,536 candidate visits. If a dense page exceeds that bound, retry **the same cursor with `limit:1`**. That window needs at most ten parent scans, each bounded at 320,032 relations and 8,192 published finite entries. This avoids stranding a deep frontier on a full project slice. These are candidate bounds, not SQL instruction or latency bounds: View evaluation may examine nonmatching ACL entries; a running statement or a synchronous caller admission check is not interruptible.

**Tests and verification** (`pvl-l5`, Rust/Cargo 1.95.0, `--locked --offline`):

- `cargo test -p aw-tools-adapter --no-default-features`: **361 passed** (355 unit + 6 integration). Strict all-targets Clippy passed. Tests cover native/wire resume, same-runtime registration replacement between Node pages, false versus genuine pruning, final edge/host loss with a pending status/marker/size error, both cancellation points and zero delivery credit. Failed original tree verifiers hide private limits (including a foreign Turn route and a selected finite tree); cancellation remains distinct.
- `aw-store`: **43 distinct focused checks passed**: 11 exposure and 9 history-owner unit tests; 23 integration tests across `children_`, `turn_tree`, `finite_list_scope`, `mixed_root_cursor_rechecks`, `agent_tree_`. Includes sibling order across three Agent generations, delayed admission/publication, ancestor revoke/regrant, exact descendant writer return/transfer, restore and minimum-page scan bounds. Strict library Clippy passed.
- `aw-cli --test jobs_list`: **7/7 default and 7/7 durable-only**; six router regressions also passed. The journaled delegated child has a distinct host and its own List grant revoked. The caller resumes inside its Graph, returns to the parent’s older Graph, and gets no output credit. Default CLI library Clippy and minimal CLI check completed with the existing large-enum and dead-code warnings. No pinned-1.98.1, workspace-wide, performance, cross-platform or physical Sandbox qualification.
- Signed implementation: six units from `75a33c9` through `b375ea9`, parent baseline `9904772` (see Committed). The 46 implementation paths match the qualified checkpoint; 44 Rust sources format-checked. The remaining four paths are the owned plan and handoffs.

**Separate follow-ups (not Agent-tree guarantees):**

- [x] Direct children: [caller observations, writer transfer/return and private verifier failures](#direct-child-disclosure-authority) — qualified working tree on `f9afafd`.
- [ ] `scope=turns`: prove local admission order and actual inherited membership/disclosure. Native `llm.attempt_admitted` facts are useful but not complete coverage of old runs or imports. Never enumerate `1..next_turn` or equate timestamps, Agent revisions or a private node digest with public timeline identities.

## Direct-child disclosure authority

Working changes on signed `f9afafd`. Native and wire `scope:"children"` use the caller’s existing `jobs_list` Read grant and the original publication owners. No new grant, payload read, ACK, schema or cursor table.

- Local Graph and Process children retain the original Actor/Envelope through the last point proof and status check. Controlled cursors include its discriminator. An admitted writer requires the Store to verify that exact epoch with View and publication; a router that cannot do so fails closed.
- Agent children (local and routed) and local Turn children bind the same observer. The Store verifies the caller writer in both the page transaction and the final disclosure transaction. A routed Agent also requires its original registration and target writer; the adapter checks registration before the last Store proof and checks the retirement witness afterwards. Returning a writer to the original node at a new epoch cannot resume an old cursor.
- Ungated calls retain the prior grant and proof bytes, including qualified local finite children on same-router reattachment. Previously unbound cursors cannot be used by a controlled caller. Existing tree and foreign Turn/finite children cursor domains are unchanged.
- Failed owner verifiers no longer disclose their private errors; caller cancellation remains distinct. A genuine projection limit or retryable manager publication can still surface under a proved page. A cursor is navigation, not authority. These reads do not freeze independent owners into a single snapshot.

**Tests and verification** (`pvl-l5`, Rust/Cargo 1.95.0, `--locked --offline`; shell fixtures use the installed `AW_BASH`):

- `cargo test -p aw-tools-adapter --no-default-features`: **364 passed** (358 unit + 6 integration); strict all-targets Clippy passed. Includes withdrawal inside a successful final proof for a local Graph and an empty Process, observer replacement without changing the grant, routed Agent registration/writer order, and private verifier errors versus cancellation.
- `cargo test -p aw-store --test store` with filters `children_`, `finite_list_scope`, `agent_tree_`, `turn_tree`: **23 distinct integration tests passed**; strict Store library Clippy passed. The writer-transfer test moves only the caller’s workspace, checks both epochs while remote, returns it, then checks stale versus fresh cursors for local Agent, routed Agent and local Turn.
- `cargo test -p aw-cli --test jobs_list`: **7/7 default and 7/7 durable-only**. The same live caller resumed local Graph and routed Agent children across native and wire dispatches; ungated replay failed and delivery credit stayed zero. **6/6** CLI router regressions passed. Default CLI library Clippy and minimal binary check completed with the existing large-enum and dead-code warnings.
- A parallel CLI test run exposed colliding timestamp-based fixture paths: cleanup after failed creation could remove another test’s directory. The fixture now uses a process-local sequence and arms cleanup only after exclusive creation; both feature suites passed in parallel-test mode. Early adapter runs also required setting `AW_BASH` and settling a fixture before checking output credit.
- Twelve Rust sources and four plan/handoff files; scoped format, diff and owned-index checks. No stage/commit/push, workspace-wide test, pinned-1.98.1 or physical Sandbox qualification.

**Continuation:** [Turn timeline evidence](#turn-timeline-evidence).

## Turn timeline evidence

[Store design, evidence matrix and remaining gates](TURN_TIMELINE.md). **No `scope="turns"` API yet.** Changes are on signed `f9afafd` alongside the uncommitted direct-child checkpoint. No new schema, grant, history ID or cursor.

- Split `turn_observation::metadata_in` from the answer projection. It checks the original run/attempt and node disclosure after both Agent Views. It is a point read, not membership or admission evidence. Existing Get and conditional observations still use `turn_in`, which **does** read retained results through `result_in`.
- The test-only indexed branch window matches each native prompt-advance hint to its exact original run, attempt, operation and admission in the same journal transaction. A real retry fork shares the operation but not the Turn or order position. Query-plan checks are not worst-case bounds or a certificate of timeline coverage.
- Actual legacy/shared and sealed membership are independent of local runs. A seal over a legacy fork can include a Turn executed by a branch other than the sealer. A reviewed import can mix real history-only Turns with subsequent native admissions. Migration 003 can retain an attempt without any original admission commit. Neither missing case is EOF.

**Tests and verification** (`pvl-l5`, Rust/Cargo 1.95.0, `--locked --offline`, `job-3782-861`):

- `cargo test -p aw-store --lib history_owner::`: **15 passed**, including six new timeline probes. The payload trap allows status but makes the existing result reader fail, so dropping an already-read answer would not pass.
- Another **7 Store checks passed**: conditional observation (1), paid result across writer transfer (1), routed Turn children (4), and context revocation after checkpoints (1). Store library Clippy passed with `-D warnings`.
- The adapter’s current-Agent children/unsupported-selector regression passed; default CLI `--test jobs_list` passed **7/7** with the installed `AW_BASH`. These verify existing listing behavior, not a Turn timeline API. No workspace-wide, pinned-toolchain, worst-case paging or physical Sandbox qualification.

**Continuation:** [Committed Turn fact lookup](#committed-turn-fact-lookup).

## Committed Turn fact lookup

**Uncommitted on signed `f9afafd`.** [Design and limits](TURN_TIMELINE.md#implemented-one-committed-fact). The native **Store** method `SessionStore::committed_turn_fact` returns a single canonical timeline coordinate, stable fact ID, inherited flag and optional original provenance. No Jobs selector, grant, schema, server-side cursor or payload projection.

- Resolve exact local/legacy/sealed membership and the original settled run, prompt and final node in one read transaction. Nested and mixed forks preserve identity; the sealer is not necessarily the executor. A paid unattached result remains a local fact.
- A sealed reader may compare the ID even if the original is hidden. Only current original Agent View **and** original-node disclosure release the original canonical Agent, Turn, node actor and creation time. The ID cannot be used to read the source.
- Sharing membership code preserves the existing children proof bytes. Span Turn lookup now checks the sealed ordered link digest before trusting a link or a miss. An appended genuine sibling result is not a member. Exact fact lookup additionally limits total inherited directory entries and rejects competing destination ancestry nodes for the same ordinal.
- Regression found: a reviewed import plus a damaged allocator can contain two committed Turn nodes for ordinal 1 with only **one** native run. The first implementation adopted that run (`job-3782-901`); the point now rejects the ambiguous coordinate. It does not repair allocators or change admission.
- The prior batch `agent_turn_provenance` and existing Get projections have not been migrated to the new identity contract. Running/history-only Turns have no ID through this endpoint. Restore-epoch independence is not a backup/restore qualification.

**Tests and verification** (`pvl-l5`, Rust/Cargo 1.95.0, `--locked --offline`, `job-3782-906`):

- `cargo test -p aw-store --lib history_owner::`: **19 passed**, including four new point tests. Checked nested/mixed ownership, distinct same-ordinal executions, optional attribution across source and group revocation, read-only lookup, altered span membership, and import ambiguity. SQLite fixtures distinguish ordinal extraction from answer reads and trap unauthorized actor projection.
- `cargo test -p aw-store --test store` filters `turn_children_`, `turn_tree`, `paid_result_crossing_workspace_writer_epoch`: **6 + 2 + 1 passed**. The composite manifest case rejects the inherited fact while accepting the independently authorized original; a retained paid result with attachment conflict is resolvable without moving the head. `--test context_flow revocation_gates_imports_answers_and_later_checkpoints`: **1 passed**. Strict Store library Clippy passed.
- Existing adapter unsupported-selector regression passed; default CLI `--test jobs_list` **7/7** (installed `AW_BASH`). Six Rust sources and five plan/handoff files touched in this slice; scoped rustfmt, links, whitespace and owned-index checks. No full workspace, pinned-toolchain, physical Sandbox or worst-case latency qualification. Nothing staged, committed or pushed.

**Continuation:** [Fresh-cut Turn timeline order](#fresh-cut-turn-timeline-order).

## Fresh-cut Turn timeline order

Working tree on signed `f9afafd`. [Store contract and budgets](TURN_TIMELINE.md#implemented-complete-order-at-a-fresh-cut). `SessionStore::turn_timeline_order` returns a complete bounded order of canonical destination Turn refs from one read snapshot. It is **not** the native/wire Jobs selector. No cursor, schema, directory, new grant or payload read.

- Membership is the union of actual local executions (including running and unattached), exact shared-branch ancestry and verified sealed membership. One missing order/disclosure witness rejects the entire read. No truncation, ordinal enumeration or inference from an Agent work tree.
- Each row matches the original operation/attempt and native admission position plus the branch prompt advance in that journal transaction. The reverse branch check catches an extra/unresolved admission hint. A seal must have been published into this destination; sharing an old original admission is not evidence of publication at an earlier cut.
- Strict inherited-prefix authorization is shared with the point/children owners; existing children proof domains and hash inputs are unchanged. A usable sealed grant does not require the source’s live View to disclose a **destination** ref. A legacy fork still requires the original View and node authority. An empty success needs proof too. Failed or over-budget proofs return the same unavailable error; cancellation is separate.

**Tests and verification** (`pvl-l5`, Rust/Cargo 1.95.0, `--locked --offline`, `job-3782-945`, `job-3782-951`):

- `cargo test -p aw-store --lib history_owner::`: **25 passed**, including six new order tests. A real second SQLite connection held a read cut while the original Store attached pre-existing history and began new work: the held destination stayed empty; a fresh read returned `[t:2, t:1]`. Mixed/nested ownership, retry on another branch, a colliding local/immutable ordinal, missing admission/attachment events, source head/revision/epoch mismatch, and cancellation were exercised.
- Verified group-only sealed disclosure without source View, refusal after withdrawal, empty-prefix grant gating, and a SQL fixture with no answers and an actor-column read trap. Four raw range queries seek existing indexes without a temporary sort. 8,193 nonmatching operation events did not produce a partial success. Candidate limits are not wall-time or whole-SQL bounds.
- Another **10 Store checks passed**: `--test store` filters `turn_children_` (6), `turn_tree` (2), `paid_result_crossing_workspace_writer_epoch` (1), and one `--test context_flow` revocation regression. Includes legacy source View and node withdrawal/regrant, denial on an unsupported sealed manifest, and timeline inclusion of a paid result after attachment conflict.
- Strict Store library Clippy passed. The existing adapter rejection of `scope="turns"` passed; default CLI `--test jobs_list` **7/7** (installed `AW_BASH`). Scoped rustfmt, checkpoint links, whitespace and owned staging checked. No workspace-wide, pinned-toolchain, physical Sandbox or worst-case performance qualification. Nothing staged, committed or pushed.

**Next:** design the Store resume boundary for the supported subset: authenticate cut, exact anchor, observer and private ordering tuple; distinguish historical membership from current disclosure after late attachment/admission and restore. Keep `scope="turns"` closed until reauthorization, lookahead, status/fact projection, byte limits and native/wire cursor behavior are qualified. Do not cache this vector or call it with a caller-selected old position.

**Continuation:** [Fixed-cut Turn reference pages](#fixed-cut-turn-reference-pages).

## Fixed-cut Turn reference pages

Uncommitted on signed `f9afafd`. [Store contract and bounds](TURN_TIMELINE.md#implemented-fixed-cut-reference-pages) · [pager](../../../crates/aw-store/src/job_exposure/turn_timeline.rs) · [resume tests](../../../crates/aw-store/src/history_owner/tests/turn_pages.rs).

- [x] Add `JobRootPager::turn_timeline_page` for canonical destination refs only. First and resumed pages prove complete bounded membership and current disclosure in one read transaction. Gate every eligible execution by original admission, matched prompt advance and destination publication by the sealed cutoff. Require the entire original membership/disclosure commitment to match before exclusive resume, even for empty EOF. No cached vector, server cursor, schema or Store-wide authority generation.
- [x] Use a separate 112-character AES-GCM token: private cut, last consumed admission/Turn and complete-set proof. Bind pager/Store/restore identity, exact observer, Agent(s), supplied authority/registration fingerprints, View generations and supplied writer epochs. Keep earlier cursor formats and domains. Context release, legacy original View and sealed grant/group generations remain original-owner checks.
- [x] Reconstruct at the old cut even if a local prompt settled, later Turns were admitted, or older source history was attached after page one. Current ambiguity, hidden/unsupported history, lost proof or work overflow denies the whole page; no partial success. Current evidence verification can become too expensive even for an originally small cut. This is a Store snapshot, **not** a final host authorization or Jobs selector.

**Tests and verification** (`pvl-l5`, Rust/Cargo 1.95.0, `--locked --offline`; `job-3782-978`, `979`, `982`):

- **46 distinct Store tests passed:** `--lib history_owner::` (29), `--lib agent_tree_cursor::` (4); `--test store` filters `turn_children_` (6), `turn_tree` (2), `observed_children_fence`, `mixed_root_cursor`, `agent_tree_cursor_and_proof`, `paid_result_crossing_workspace_writer_epoch` (1 each); `--test context_flow revocation_gates_imports_answers_and_later_checkpoints` (1). The four final Turn page tests also passed separately.
- Real journals and later transactions: original page `[4,3]` resumes to `[2,1]` despite 4 settling and 5/6 arriving. Older source Turn 1 attached after `[3]` is absent from resume but present on a fresh traversal. Hiding the original prefix *and* its publication leaves the cursor row valid on today's timeline; the old page still denies instead of falsely ending. Revocation/regrant, caller-writer transfer/return, restore epoch, replacement pager/route, ciphertext tampering, mixed-root token rejection, cancellation, and 8,193 post-cut nonmatches covered. A sealed reader resumed without original View, answer or node-actor projection.
- Strict `aw-store --lib` Clippy passed. The adapter regression rejecting `scope="turns"` passed; default `aw-cli --test jobs_list` **7/7** with installed `AW_BASH`. No workspace-wide, pinned-toolchain, worst-case latency or physical Sandbox qualification.

**Next:** compose status, owning Agent revision and independently authorized committed-fact fields in a single Store page snapshot. Do not loop over public point reads. Then prove final rows, lookahead and byte-limit decisions under original host grant/Actor/Envelope/route and writer fences; qualify native ↔ wire resume before exposing `scope="turns"`. No stage, commit or push.

**Continuation:** [Single-snapshot Turn metadata](#single-snapshot-turn-metadata).

## Single-snapshot Turn metadata

Working tree on signed `f9afafd`. [Field contract and disclosure gates](TURN_TIMELINE.md#implemented-single-snapshot-turn-metadata) · [Store projection](../../../crates/aw-store/src/job_exposure/turn_timeline.rs) · [focused fixtures](../../../crates/aw-store/src/history_owner/tests/turn_pages/snapshot.rs).

- [x] `JobRootPager::turn_timeline_snapshot` projects only selected destination refs, status, destination Agent revision, optional committed fact and exclusive cursor. Borrow the original read snapshot and viewer for field projection. Share cut reconstruction and paging with reference-only reads, not the cursor domain. No schema change, navigation by fact ID or public Jobs selector.
- [x] Local rows report original run status. A running prompt has no fact. A settled final result remains a fact with attachment pending or conflicted. Inherited rows report the immutable outcome; they never import the source run's live status, revision, dispatch details or result payload. Point and page reads share exact fact-ID and provenance projection. A sealed reader may see the fact without the actor, original Agent/Turn or time.
- [x] Reference and metadata tokens reject substitution. Resume fixes membership but refreshes fields. Withdrawal of optional source access redacts attribution; withdrawal/regrant of required destination membership invalidates its cursor. Fail a malformed selected row privately without emitting a partial page.

**Tests and verification** (`pvl-l5`, Rust/Cargo 1.95.0, `--locked --offline`; `job-3782-1013`, `1020`, `1022`):

- **50 distinct Store tests passed:** `--lib history_owner::` (33), `--lib agent_tree_cursor::` (4), `--test store` (12: Turn children/tree, writer, mixed/Agent-tree cursor, paid result), `--test context_flow revocation_gates_imports_answers_and_later_checkpoints` (1). Strict Store library Clippy passed.
- Two SQLite connections: a held reader still projected Running/no fact after settlement and a new admission; a fresh read showed Completed/fact and a newer destination revision. Real owner restart yielded local Interrupted and inherited Failed through a legacy fork and its seal, with the same ID and original attribution. A blocked attachment transaction left the committed result readable and the original active pointer unchanged.
- Redacted answers and trapped actor/time columns, source View without node access, withdrawal/regrant, route/cursor-domain mismatch and cancellation exercised. The malformed enum object `{"failed":null}` initially appeared as Failed (`job-3782-1018`); requiring the journal's JSON string shape fixes it. Entire final HistoryOwner suite passed.
- Adapter selector rejection passed; default `aw-cli --test jobs_list` **7/7** with installed `AW_BASH`. No workspace-wide, pinned-toolchain, latency or physical Sandbox qualification. Changes unstaged and uncommitted.

**Next:** final Store disclosure proof for precisely the rows, optional provenance, lookahead and continuation/EOF or render boundary used in the response. A membership cursor or equal fact ID does not attest to the visibility of cached fields. Verify original host grant, Actor/Envelope, registration and writer fences; qualify byte limits and native ↔ wire resume before enabling `scope="turns"`.

**Continuation:** [Final Store Turn page disclosure](#final-store-turn-page-disclosure).

## Final Store Turn page disclosure

Uncommitted on signed `f9afafd`. [Contract and boundaries](TURN_TIMELINE.md#implemented-final-store-disclosure) · [final read](../../../crates/aw-store/src/job_exposure/turn_disclosure.rs) · [disclosure tests](../../../crates/aw-store/src/history_owner/tests/turn_pages/disclosure.rs).

- [x] Prepare a host-private, read-only preview with the exact request/window and measured-field evidence. Consume it in `JobRootPager::finish_turn_timeline`: verify current Views, supplied route/grant and writers, pager/restore scope, and the original complete membership commitment in a later transaction. No server table, new cursor or target grant. The existing Store point, reference and snapshot APIs remain independent.
- [x] Reproject every examined row, including rows discarded to fit a marker. Compare ref, status, destination revision and all fact/provenance fields. When sealed attribution is visible, pin its original View and node-disclosure generations in the draft only. Regrant cannot revive a draft with byte-identical attribution. Redaction is not permission to fetch actor or time.
- [x] Distinguish a non-fitting row from a natural continuation that forces a rewind. Prove the actual typed lookahead or EOF for natural boundaries, and the omitted measured row for a row stop. Partial pages resume after the last returned row. A private proof failure takes precedence over a byte-limit diagnostic; cancellation is distinct. Finalization issues no new seals and validates no renderer-supplied cursor.

**Tests and verification** (`pvl-l5`, Rust/Cargo 1.95.0, `--locked --offline`; `job-3782-1040`, `1041`, `1046`):

- **55 distinct Store tests passed:** `--lib history_owner::` (37), `--lib agent_tree_cursor::` (4), `--test store` (13: observed caller writer, routed target writer, Turn children/tree, mixed/Agent-tree cursor, original paid result), `--test context_flow revocation_gates_imports_answers_and_later_checkpoints` (1). Strict Store library Clippy passed.
- Tested same public revision/fact/provenance after source node or View revoke/regrant; unrendered measured attribution changed; only natural lookahead malformed; legitimate early stop, rewind/resume and no-fit; revoked/regranted sealed membership at resumed empty EOF; denied route/request/restore substitutions and cancellation. An empty first page stayed empty across later admissions. Both caller and target writer transfers away/back invalidated their prepared pages.
- Adapter selector rejection passed; default CLI `--test jobs_list` **7/7** with installed `AW_BASH`. No workspace-wide, pinned-toolchain, physical Sandbox or worst-case performance qualification. Nothing staged, committed or pushed.

**Next:** connect the Store pair to the original Jobs observer, router/registration and renderer. Capture the original Actor/Envelope and List grant, measure the actual rows and marker, make registration callbacks **before** the final Store read, and use callback-free checks after it for success, EOF and the limit diagnostic. Qualify withdrawal during projection, aliases, byte budgets, cancellation and native ↔ wire resume; keep `scope="turns"` closed until those tests pass.

**Continuation:** [Native and wire Turn timeline listing](#native-and-wire-turn-timeline-listing).

## Native and wire Turn timeline listing

Uncommitted on signed `f9afafd`. [Contract and examples](TURN_TIMELINE.md#implemented-native-and-wire-jobs-listing) · [renderer](../../../crates/aw-tools-adapter/src/jobs_list/turn_timeline.rs) · [original Store bridge](../../../src/agent_jobs/turn_timeline.rs).

- [x] Enable `JobRuntime::list_agent_turns` and `jobs_list(scope="turns")` for Agent anchors on journaled hosts. Use the caller’s List grant and original Actor/Envelope; pin caller/target bindings, slot, registration and supplied writers. Never use the target’s grants. No change to mixed roots, children or trees.
- [x] Measure real rows and marker bytes on the private draft. Share the render decision with the Store without making the adapter depend on the Store. Reauthorize the examined prefix and natural boundary as appropriate; finish registration callbacks before final Store verification. Require callback-free host checks for rows, empty EOF and zero fit.
- [x] Page between native and wire in both directions using the existing metadata seal. Keep membership at the original cut while projecting current state, destination revision, fact and optional attribution. No Get, payload read, ACK or credit.

**Tests and verification** (`pvl-l5`, Rust/Cargo 1.95.0, `--locked --offline`; installed `AW_BASH`):

- `aw-tools-adapter`: **367 passed** (361 unit + six integration); strict all-target Clippy passed. [Renderer and release tests](../../../crates/aw-tools-adapter/src/job_tools/tests/turn_list.rs) cover exact row/marker fit, one byte too few, rewind before a later oversized row, zero fit and empty EOF. Withdrew/regranted the caller’s Read during measurement and finalization; replaced the Actor and caller slot, retired the target, injected a private limit, and cancelled while either Store worker was blocked. Registration precedes final proof; a peer callback after it fails the test.
- `aw-store`: **39 focused tests passed** (`--lib history_owner::`: 37, two `--test store` caller/target writer regressions); strict library Clippy passed. Includes final Store decision checks across transfer/return, restore, source revoke/regrant and real lookahead. The bridge neither changes coverage bounds nor adds another cursor domain.
- [Journaled CLI](../../../tests/jobs_list.rs): **11/11 default and 11/11 durable-only**, plus **6/6** CLI router regressions. Cross-surface resume works across late admissions, equivalent Agent refs and a target without List/Get/Read. Exact marker bytes and one-byte rewinds resume with no skip. A captured empty routed draft cannot survive re-registration. Real sealed fork: its HistoryGrant alone cannot disclose a later local Turn; authorize the destination node and the reader receives the same inherited fact ID **without** source attribution. Output credit stays untouched.
- Fixed two obsolete selector-schema assertions. The sealed fixture initially tried the creator alias instead of the fork’s actual Session owner, then lacked destination-local node disclosure. The positive test supplies the real owner and required destination authority; the denial remains covered. No relaxation of the production checks.
- Runs: `job-3782-1085` (Store), `1109` (CLI/router), `1114` (final renderer), `1118` (minimal CLI build). CLI Clippy retains the existing `DriverCommand` size warning. No pinned-1.98.1, workspace-wide, cross-platform, physical Sandbox or worst-case latency qualification. Nothing staged, committed or pushed.

**Review:** [Findings and outstanding checks](#cumulative-jobs-list-review). Keep legacy Store-position APIs, wider invocation/Hook/Context ports and HP-1–3/V1–V7 separate. This does not establish support for every history format, general invocation or release readiness.

## Cumulative Jobs List review

Reviewed the 38 owned working-tree paths against signed `f9afafd`. **Checkpoint held at review.** No new finding in native/wire `scope="turns"`: the Store reconstructs the original cut, the renderer resumes after the last returned row, and the host checks its captured observer after Store finish. The review identified these **children / shared traversal** findings, not changes to timeline selection:

- [x] **Local finite lookahead.** [Turn pages](../../../crates/aw-store/src/job_exposure/turn_page.rs) drop the next finite ref; [Agent pages](../../../crates/aw-store/src/job_exposure/agent_page.rs) retain it only for a foreign route. A local `more cursor=` can therefore announce a Store-published Job before its original manager exposes it. Carry the private lookahead through both local paths and check it on the original host, distinguishing pending publication from proven retirement. Do not change cursor bytes.
- [x] **Inherited empty Turn.** In [direct membership](../../../crates/aw-store/src/history_owner/turn_children.rs), legacy and sealed inheritance both contribute the same all-zero witness to the local proof. The final read checks current access, but cannot distinguish source or prefix access withdrawn and restored between reads when destination View is unchanged. Bind the relevant generation to the in-flight empty result; deny when the owner cannot supply one. No inherited cursor or local Jobs.
- [x] **Routed final registration order.** [Finite children/tree](../../../crates/aw-tools-adapter/src/jobs_list/finite_children.rs) and [foreign Turn children](../../../crates/aw-tools-adapter/src/jobs_list/routed.rs) still invoke the router registration method after final Store proof. The built-in registry lookup checks identity, not Store disclosure; a custom implementation is an extension call at that point. Move it before final Store verification, leaving callback-free registration retirement, root, observer, slot and Read checks after it. Keep the existing root-retirement regression. No built-in stale-row release was observed.
- [x] **Inherited scan budget and cancellation.** [Turn membership](../../../crates/aw-store/src/history_owner/turn_children.rs) shares the directory-entry budget across spans only for committed facts. Children hash each ordered directory against a fresh per-span cap; the local path supplies a no-op cancellation check and wire calls it synchronously. Bound cumulative directory work, pass cancellation between spans, and keep synchronous native compatibility without blocking the async dispatch path. Budget exhaustion must not produce empty EOF.

**Tests and verification:** Rust/Cargo 1.95.0, `--locked --offline`, installed `AW_BASH`. Review runs `job-3782-1143` and `job-3782-1155`: 7 no-default adapter tests (three Turn renderer/release, four child/tree controls); 37 Store `--lib history_owner::`; 16 Store `--test store children_`; 11 default CLI `--test jobs_list`. All passed. These were controls, not regressions for the findings: the finite-tree fixture confirms registration can run after proof but changes the live manager, not Store View; the lookahead tests cover routed publication, not local pending lookahead. No timing or workspace-wide qualification. Review changed documentation only; nothing staged, committed or pushed.

**Implementation:** [Child page release fixes](#child-page-release-fixes).

## Child page release fixes

- **Local finite lookahead:** the observed Store page retains the first omitted finite ref, not just a cursor. The original host checks its exact publication and asks the manager only whether it is exposed. Pending → retry; missing without publication evidence → unavailable; proven retirement may advance the cursor. No lookahead status allocation, output read or credit.
- **Inherited empty Turns:** local and routed children use the same [membership proof](../../../crates/aw-store/src/history_owner/turn_children.rs). Legacy ancestry binds source View and node access; a sealed prefix binds its HistoryGrant and supported manifest generations. Withdrawal/regrant invalidates the old empty result. Unprovable membership denies rather than returning EOF. An inherited Turn still has no local Jobs or cursor.
- **One release path:** synchronous native and asynchronous Agent/Turn children share the [private draft and final proof](../../../crates/aw-tools-adapter/src/jobs_list.rs). Registration callbacks precede final Store verification, including on routed finite children/tree. Only local retirement, observer, slot and Read checks follow. The ref-only Store helper is not sufficient to release a Jobs continuation.
- **Bounded reads:** one budget of 10,000 directory entries across all spans for a Turn membership lookup. Hash borrowed node IDs and digests; check cancellation between spans. Async dispatch uses the existing cancellable Store worker for both reads; the synchronous API remains synchronous. An already-running SQLite statement is not interrupted.

No public Jobs selector, cursor format, schema or dependency change. The local proof for an inherited empty answer deliberately changes; locally executed Turn cursors keep their domain.

**Tests and verification** (`pvl-l5`, Rust/Cargo 1.95.0, `--locked --offline`):

- `aw-tools-adapter --no-default-features`: **367 passed**. Extended existing fixtures for local pending/retired lookahead, registration before proof and cancellation of local Turn reads on a single-thread executor. The retirement fixture uses an unpinned terminal Job; a replay-pinned Job correctly returned Busy.
- `aw-store`: **37 HistoryOwner + 16 child integration tests passed**. A two-span seal exceeds the budget even when the requested Turn was found in the first span. Local empty results reject source View/node or HistoryGrant group regrant and unsupported manifest evidence.
- **80 JobManager tests**, **11/11 journaled CLI** under both default and durable-only features, and **6/6 CLI router tests** passed. Strict adapter all-target, Store library and tools library Clippy passed; minimal CLI builds with its existing dead-code warnings.
- Runs: `job-3782-1202`, `1205`, `1209`. Scoped formatting, whitespace and owned-index checks passed. **42 cumulative unstaged paths** on signed `f9afafd`; no commit or push. No workspace-wide, pinned-toolchain, physical Sandbox or performance qualification.

## Signed Jobs listing checkpoint

Local `main`, base `f9afafd`; 42 owned paths. Implementation commits in dependency order:

| Commit | Unit | Focused tests on the isolated commit tree |
|---|---|---|
| `bb1006f` | Exact Turn membership, committed fact IDs and source attribution | 4 Store fact tests |
| `507e080` | Direct-child continuation, writer and disclosure checks | 28 adapter children tests; 7 journaled CLI tests |
| `8bcdcd9` | Store admission order, fixed-cut metadata pages and final disclosure | 12 Store page tests |
| `45913c6` | Native and wire Turn timeline listing | 11 journaled CLI tests |

`job-3782-1235`, Rust/Cargo 1.95.0, locked/offline. The attribution generation field is first consumed by the pager in the third unit. Earlier sections record the broader final-source checks and their limits. Signed local checkpoint only; no push or release.

## Live Store position compatibility

Keep `SessionStore::job_exposure_page`: it is public, although its only in-tree caller at `26dbb00` is a Store test. Its exclusive numeric position seeks **current** visible roots in reservation/Agent-creation order. A reservation published between calls may appear below the prior position. The authenticated `JobRootPager::page` cursor excludes that late publication. Neither kind of continuation grants View.

The [raw page](../../../crates/aw-store/src/job_exposure.rs) now checks the binding and reads both projections in one SQLite read transaction per call; the shared helper requires a transaction. No change to the API, wire format, cursor, schema or cross-call semantics.

**Verified** (`job-3782-1265`, Rust/Cargo 1.95.0, locked/offline): 2 Store `--test store mixed_` tests and 11 default CLI `--test jobs_list` tests passed; strict `aw-store --lib` Clippy and scoped rustfmt passed. The two Store fixtures compare late publication and View revocation across both APIs. No concurrent-writer stress or workspace-wide run.

**Next review finding:** mixed-root Agent rows still call `router.get` in [the adapter](../../../crates/aw-tools-adapter/src/jobs_list.rs). The [durable Agent snapshot](../../../src/agent_jobs.rs) rebuilds idle branch history to obtain `needs_reconciliation`; only status is returned. A metadata-only replacement must preserve idle/running/blocked state, revision, current Turn, queue count and their authority. The child-list lifecycle alone is not equivalent. This finding is separate from the position fix.

## Idle Agent status without history projection

Mixed-root List and root Get use the same [durable Agent status renderer](../../../src/agent_jobs.rs). It now calls `SessionStore::idle_agent_needs_reconciliation` instead of rebuilding the branch history to read one flag. The [Store read](../../../crates/aw-store/src/lib.rs) shares the full view’s exact branch ID, current Agent View and no-active-run checks in a read transaction. The [shared flag](../../../crates/aw-store/src/context/mod.rs) uses import review and unsettled hazards at the binding’s physical root, including the existing model-only child exception. No history node payload is needed. This is not history validation, admission or reconciliation.

No change to root state precedence, current Turn, revision, queued count, Queue/Control ownership, history Read, Turn Get or cursor bytes. The entire multi-owner root row is not a new atomic snapshot.

**Verified** (Rust/Cargo 1.95.0, locked/offline; `job-3782-1298`, `job-3782-1308`):
- 5 Store branch-view tests and 1 recovered-write test. A payload-read trap fails full history but not the flag. A real unsettled write blocks a different idle Session at the same root until explicit acknowledgement by the original owner.
- 6 CLI library router tests, including an imported Agent with the exact blocked status row; 11 journaled Jobs tests each in default and durable-only builds; 1 recursive model-only delegation test. The initial binary router filter selected zero tests; the 6 ran on the library target.
- Strict Store lib Clippy and scoped rustfmt/whitespace passed. CLI lib Clippy retained the existing `DriverCommand` size warning; durable-only retained its existing dead-code warnings. No workspace-wide or performance qualification.

**Next local review:** follow a finite Job owned by another Agent through the mixed-root page. The Store selects project-visible references; the adapter tries the caller’s finite host and treats a denied lookup like retirement. Verify returned and first-omitted rows against the original owner before changing behavior. Keep flat local refs and cursor bytes unchanged.

## Mixed-root foreign finite Job review

At `26dbb00` the selector-free list asked the caller’s JobHost about another Agent’s finite Job, treated the denial as retirement and discarded the first omitted ref. Two journaled Agents reproduced both the missing Graph on a wide page and a resume that returned only a new marker (`job-3782-1318`). That was an omission, not a demonstrated payload leak; the 15 compatibility controls in `job-3782-1320` did not cover it.

**Fixed locally:**
- [x] The [Store draft](../../../crates/aw-store/src/job_exposure/mixed_roots.rs) keeps the ordered window and its first omitted ref at the original publication cut. Before release it rechecks the examined prefix, any relied-on EOF, current View, finite publication, relevant writer epochs and access to rendered Agent metadata. The raw position API, v2 cursor domain, format and seek order are unchanged.
- [x] The [mixed renderer](../../../crates/aw-tools-adapter/src/jobs_list/mixed_roots.rs) uses the existing registered host and original manager for each examined foreign Job, including lookahead and byte decisions. Only proven retirement advances without a row. Missing registration denies the page; pending exposure requires retry. Foreign rows use canonical refs, caller-local rows stay flat. After the final Store check only local visibility, registration, observer, router slot and caller Read checks remain. No new directory, target grant, payload read or output credit.

**Verification** — Rust/Cargo 1.95.0, `--locked --offline` (`job-3782-1376`):
- 3 Store `--test store mixed_` cases, including View revoke/regrant and writer transfer/return between prepare and finish.
- 367 adapter tests (`-p aw-tools-adapter --no-default-features`), including pending lookahead, real manager expiry and byte-limit rewind.
- 6 CLI library router tests; 12 journaled `--test jobs_list` cases each with default and durable-only features. The two-host regression checks detached lookahead **and** returned row, resume and fresh wide order, absence of target List/Get/Read grants, untouched result streams and retirement. The native mixed listing also resumes a byte-limited prefix after reinstalling the same local router.
- Strict Store/tools library and adapter all-target Clippy passed; CLI lib Clippy retained its existing `DriverCommand` size warning. Durable-only retained two existing dead-code warnings. Scoped rustfmt and whitespace checks passed.

Unstaged on `26dbb00` alongside the live-position and idle-status changes. No schema change, commit or push. The page is not an atomic snapshot of every manager; no concurrent-writer stress, pinned-toolchain, workspace-wide or release qualification.

## Exact branch activity for Agent and Turn status

- [x] Mixed List and Agent/Turn Get no longer enumerate and hydrate every sibling branch to find one known branch ID. [`SessionStore::agent_branch_activity`](../../../crates/aw-store/src/turn_observation.rs) reads the Session's next Turn, the branch's active-run marker and its matching running Turn in one transaction. Requires both Session tree disclosure and exact Agent View. The name-or-ID Session lookup keeps its original policy and shares the running-Turn predicate.
- [x] The [status renderer](../../../src/agent_jobs.rs) keeps an unresolved active-run marker distinct from idle: no settled history read just because the running Turn could not be found. Revision, queue/control, idle reconciliation and settled history still come from their original owners. This is not an atomic snapshot across them; no wire, cursor or schema change.
- **Verified** on Rust/Cargo 1.95.0, locked/offline (`job-3782-1397`, `job-3782-1401`): 1 Store `--lib branch_activity` test (either gate alone denies; a test-only sibling projection error breaks directory enumeration but not the exact read), 5 `--lib branch_view_` tests including an unresolved active run, 6 CLI router and 4 actor-owner Jobs tests including Turn cancellation. All 12 journaled `--test jobs_list` cases passed each under default and durable-only features; the running Agent row reports the actual admitted Turn ID.
- Strict Store library Clippy and scoped rustfmt/whitespace passed. CLI library Clippy and durable-only build retain the existing size/dead-code warnings. No end-to-end latency measurement or workspace-wide qualification. Unstaged on `26dbb00`.

## Exact queue attribution in Jobs status

- [x] Fixed a false `queued=1` on an empty Agent branch when its sibling had a pending Input (reproduced in `job-3782-1420`). Agent List/Get now count outstanding Inputs for the exact Session and branch across recipient sites. Session-wide inspection can still make that Agent **blocked**; it does not add the sibling’s Input to its count.
- [x] Turn Get reports `waiting` for the observed next Turn only when a queue fact on that branch targets it. Pending Auto follows the observed allocator; pending Exact must match. Claimed/Accepted Auto stays on its claimed Turn. The [queue fact predicates](../../../crates/aw-store/src/actor_queue.rs) share pending-target matching with Claim. No change to acquisition, delivery, replay, grants, cursor bytes or the wire format.
- **Verified** (Rust/Cargo 1.95.0, locked/offline; `job-3782-1427`, `job-3782-1433`): 5 Store `aw_p6_9b2_queue_` tests, 4 CLI actor-owner Jobs and 6 router tests. All 13 journaled `--test jobs_list` cases passed each with default and durable-only features. The two-branch test shows sibling and later-exact Inputs do not imply a waiting Turn; matching Inputs do. List/Get left all three Inputs pending. A subsequent explicit sibling claim blocked the other Agent without changing its queue count.
- Strict Store library Clippy and scoped rustfmt/whitespace passed; CLI library Clippy and durable-only retain their existing warnings. The queue read remains owner-only and does not reserve a Turn or create a cross-owner atomic status snapshot. Local and unstaged on `26dbb00`.

## Signed Jobs status and mixed-root checkpoint

- [x] Four local signed implementation commits on `26dbb00`: `941adaf` exact branch activity and idle reconciliation; `5e955d3` branch/Turn queue attribution; `906ab3b` transactional live position seeks; `ca2ed9f` fixed-cut mixed roots through the original manager. Shared evidence is in this plan and the current handoff.
- [x] Exercised each actual implementation tree in order (Rust/Cargo 1.95.0, locked/offline, `job-3782-1447`): branch activity and journaled mixed Agent status (2); journaled queue attribution (1); Store mixed position/restore (2); journaled foreign-manager mixed roots (1). Wider feature and Clippy runs for the combined implementation are recorded above.
- Verified implementation signatures against the configured host signer. Scope: 19 Rust paths and two Markdown files; no push, release or wider qualification.

## Revision-wait capacity in jobs_get

- [x] Reproduced: with live waits on 64 distinct Agents, an immediate Get for another Agent failed with `Agent revision watcher capacity exhausted` (`job-3782-1467`). Ordinary Gets also used to leave sender entries even when no caller waited.
- [x] [Router](../../../src/agent_jobs.rs) takes an authorized snapshot first. A zero deadline or already-changed revision refreshes existing listeners without reserving a slot. A genuine wait registers on the existing per-Agent notifier, then rechecks the Store revision before sleeping. On capacity pressure only senders with no receivers are evicted; live waits are never displaced. Cancellation, timeout, owner removal and final disclosure still follow the original path.
- [x] Regression polls 64 real Get futures to suspension. A 65th waiting Agent is refused; immediate and stale-revision Gets return its actual revision. Dropping one wait admits the new waiter without retiring any Agent. The notification test now proves the request is suspended before publishing a revision change.
- **Verified** on `d8b2ab0` plus the local fix (Rust/Cargo 1.95.0, locked/offline; `job-3782-1472`, `job-3782-1479`): 7 CLI library router tests and all 13 journaled Jobs tests each default/durable-only; scoped rustfmt and whitespace; default CLI lib Clippy with `-D warnings -A clippy::large_enum_variant`. Durable-only binary retains its two known dead-code warnings. The registry is bounded per distinct Agent, not per request; idle senders can stay cached until pressure or owner removal. No new notifier, Store write, polling loop, grant or wire change. Both focused Get tests also passed immediately before signing (`job-3782-1484`). No push.
- Signed locally as `6c92c4e` on `d8b2ab0` (three owned paths; signature and parent verified).

## Settled Turn Get during an active prompt

- [x] Reproduced on `6c92c4e`: a journaled Get for completed Turn 1 in Turn 2 returned `Turn is unavailable or not yet admitted` (`job-3782-1494`). The router only searched for settled Turns in idle history.
- [x] When a different Turn is known to be running, [Get](../../../src/agent_jobs.rs) requests only the immutable outcome from [HistoryOwner](../../../crates/aw-store/src/history_owner/turn_fact.rs). The point read shares the committed-fact membership proof: original caller and destination Views, exact prompt/final node, local or inherited disclosure, rejection of shadow ordinals. It shares the timeline’s strict JSON outcome decoder, not its scan. No answer, provenance, history hydration, activation or repair. Running and queued status, unresolved active-run pointers, idle compatibility and the wire format are unchanged.
- [x] Journaled regression sees both `outcome=ok` and `outcome=fail` while the observer’s own Turn is running; an unadmitted Turn stays unavailable. Store regression permits an authorized outcome with answer/attribution fields unavailable, refuses the running Turn, preserves cancellation and performs no writes. A sealed outcome needs its destination HistoryGrant and caller origin View, not disclosure of the original actor.
- **Verified** (Rust/Cargo 1.95.0, locked/offline): 38 Store HistoryOwner tests and strict Store lib Clippy from a fresh artifact directory (`job-3782-1507`); 7 default CLI router tests, 14 journaled Jobs tests each default/durable-only, default CLI lib Clippy with the existing `large_enum_variant` allowance (`job-3782-1508`); scoped rustfmt/whitespace. The first shared-target Store build could not resolve the already-present `MixedRoot` type (`job-3782-1502`); no source workaround or shared-cache deletion. No workspace-wide or latency claim. Local, unstaged; no push.
- Revalidated December 2: focused Store outcome-only and journaled CLI active-Turn regressions passed (Rust/Cargo 1.95.0, locked/offline).

- Signed locally as `3226520b79f82f919aa291d9803c6d3c04dd3d39` on `6c92c4e` (eight owned paths; signature, tree and parent verified). No push.

## Causal cancellation and native callback expiry — 2026-12-02

- [x] Core ToolContext checks and awaits both original invocation and causal-owner cancellation. Peer observation/commit admission refuses expired callbacks, including cancellation inside the Actor gate. Native Agent turns observe the bound causal owner; each parallel callback expires on its own completion/drop, not at wave settlement.
- [x] Get/Read/List/Send/Cancel/ACK/Finish share those primitives; finite observer cancellation leaves the original producer running. Preserve pre-effect Cancelled, factual receipts, interrupted reconciliation and uncertain post-entry outcomes. No new task, token, authority, ledger, schema or dependency.
- [x] Poll pinned cancellation futures by reference. Pin the large original Turn future once at the public/controlled entry boundary to correct the debug CLI stack overflow: one allocation per Turn, static dispatch, no per-Tool/poll allocation added.
- **Verified** on local `3226520` plus this slice (Rust/Cargo 1.95.0, locked/offline, installed AW_BASH): core lib + tool_loop + parallel_read_waves, 179 passed/1 ignored; adapter no-default suite, 367 passed; default CLI jobs_list, 14 passed at the normal stack size; minimal CLI check (two existing warnings); strict core all-features and adapter no-default library Clippy; scoped rustfmt/diff check. Initial missing AW_BASH fixture failures, cancellation error flattening at ACK/Finish and debug stack overflow were corrected. Final selected gates all passed. No workspace-wide, pinned 1.98.1, cross-platform or performance benchmark claim.
- **Scope:** nine Rust paths: core src/{agent,cancellation,tool}.rs, tests/{tool_loop,parallel_read_waves}.rs; adapter src/{finite_job_get,finite_job_read,job_runtime,job_tools}.rs; this TODO and CURRENT_HANDOFF.md. Verified, unstaged; no second commit/push. Keep future implementation turns within ~30 minutes, stop at coherent checkpoints; favor simple shared primitives, meaningful regressions and targeted hot-path optimization.
- **Next:** design the smallest explicit host-authored causal proposal/intent admitted by the original TurnMachine/TurnJournal against its admitted parent. Existing ToolStarted validates a provider proposal or its approved revision; never fabricate an Assistant proposal, bypass journal admission with Tool::execute, or introduce another ledger. Reuse original dispatch, current authority and factual settlement. General ctx.tools.call, Hook/Context/other role ports, complete causal budgets, ABI3, State, retirement and full HP-1–3 remain open.

- Signed as `9052eebbf19fac9130c5cbd7301076868b5fbe1f` on `3226520` (11 owned paths; exact tree, parent and SSH signature verified). Four focused causal expiry, finite observation and CLI regressions revalidated. No push.

## Authored Tool admission foundation — 2026-12-02

- [x] Portable `AuthoredCall` / `TurnMachine::prepare_authored_tool`: one Read child of an executing singleton, exact parent identity, no recursion/wave/ID collision, existing Turn budget including reserved provider suffix. Reuse intent acknowledgement, current grant, effect and receipt transitions. Child receipt resumes parent. No extra allocation on ordinary provider path or separate sequencer; distinct Turn-wide authored trace ordinals. Reserved additive FFI codes, no V1 authored producer.
- [x] SQLite and JSONL append use core `journal::validate_tool_entry` over their original committed prefix. Exact unique Assistant proposal or approved revision, original source/effect/site, one intent/receipt; reject running records with output and non-Assistant/ambiguous proposal evidence. Original authority, source route, writer/transaction and recovery owners remain.
- [x] Borrowed `AuthoredToolIntent` checks source-bearing open same-site singleton parent, exact proposal/revision and child shape; no claim-gated route in this initial contract. Its portable proposal uses the same effect conversion. `TurnJournal::append_authored_tool_start` defaults to explicit unsupported; both real journals reject it and ordinary ToolStarted cannot encode an authored child. Preflight is not a grant, live execution proof or durable acknowledgement.
- **Verified** (Rust/Cargo 1.95.0, locked/offline, installed AW_BASH): kernel 35, core lib/journal/tool_loop/parallel_read_waves/portable_embedded_parity 197 passed/1 ignored, SQLite focused original receipt/authority suite 27, JSONL 6, embedded/FFI 10, default CLI jobs_list 14. Kernel alloc-only and minimal CLI check; strict affected-library Clippy; final focused core and both journal regressions rerun after correcting two match-style lints. No workspace-wide, pinned 1.98.1, cross-platform or benchmark claim.
- **Scope:** eight Rust files (kernel turn.rs; core agent.rs, journal.rs, tool.rs; Store journal.rs and tests/store.rs; JSONL lib.rs; embedded-ffi lib.rs) and two docs. Verified, unstaged on `9052eeb`. No persisted origin, schema change, new ledger, grant or actual ctx.tools.call effect.
- **Next:** version the explicit authored parent origin on the original durable intent/receipt and settled Turn projection. Reuse the shared validator and original journal append/transaction; retain exact causal identity through recovery/archive/replication and reject unsupported readers rather than treating a child as a provider proposal. Then wire a native singleton Read consumer with exact grants, cancellation/deadline and result budget; no fabricated Assistant, second executor or direct Tool::execute bypass. Wider roles/effects, full causal limits, ABI3 and HP-1–3 remain open.

- Signed as `468c3f0271d115106d5ab7888fa5b9ed17a199ca` on `9052eeb` (ten owned paths; signature/tree/parent verified). Focused kernel, core and both journal regressions revalidated. No push.

## Authored Tool origin in durable receipts and history — 2026-12-02

- [x] `ToolRecord::authored` carries an optional boxed same-Turn parent ID and exact child source. Legacy records retain the original serialized shape/order; authored records require `authored_call_v1` instead of the legacy `call` field, so old typed readers cannot silently discard origin. No ordinary-record origin allocation. Authored settled Turns validate parent membership, unique IDs, site and exclusion from provider tool messages.
- [x] The original SQLite and JSONL journals acknowledge `AuthoredToolIntent` with the persisted ToolRecord. Shared validation requires the original open singleton parent, exact origin/source and one matching receipt; no parent settlement or further entry while the child is open. Shared `project_run_receipts` extracts the original receipt projector into core for both recovery paths. Explicit JSONL acknowledgement retains a failed authored Turn with original factual receipts or Interrupted for missing finishes; no replay or extra ledger. Source-bound/claim-gated authored dispatch remains refused.
- [x] Conditional format gates: JSONL 3 (including append-only upgrade and fork), portable AW 3, session archive 6 and signed replica 7. Ordinary histories retain prior versions; downgraded authored exports refuse. Pi export refuses authored history instead of dropping causality. SQLite schema remains 71; old binaries can still open a database but cannot decode authored Tool records.
- **Verified** (Rust/Cargo 1.95.0, locked/offline): strict affected-library Clippy; core lib/journal/tool_loop/parallel_read_waves 195 passed/1 ignored; JSONL 7; SQLite focused settlement/recovery and original receipt/authority regressions 28; archive 1; replica 2; portable session 5. Real owner reopen, origin stripping, child-before-parent settlement, checksum/signature-correct downgrade and prior-format compatibility are covered. Scoped rustfmt/diff check passed. Initial JSONL import error corrected. Default CLI jobs_list 14 passed; minimal CLI check (two existing dead-code warnings) and default CLI/host test-target compilation passed.
- **Scope:** 25 Rust paths across core, host, Store, JSONL, session format and mechanical ToolRecord literals in CLI/tests; two docs. Verified durable checkpoint, unstaged on `468c3f0`. No new table, dependency, authority or effect executor. Ordinary record size gains one pointer; non-Tool SQLite append checks authored-origin existence in its existing transaction. No latency/zero-cost claim for that query, workspace-wide, pinned 1.98.1, cross-platform or release qualification.
- **Next:** wire a real native singleton Read consumer through the original TurnMachine/TurnJournal, exact registered current grant, callback/caller cancellation and remaining deadline/budget. Reuse the existing Tool dispatch and receipt settlement (no fabricated Assistant or direct unadmitted Tool::execute); resume parent only after acknowledged child receipt. Extend authored-origin handling for the relevant UI/wire readers before exposing that port. Source-specific physical reconciliation, wider effects/roles, general causal limits, ABI3 and HP-1–3 remain open. Stop at coherent checkpoints within ~30 minutes.

- Signed as `42cda6b90eace23f63f5fc674a9c0c3f79312774` on `468c3f0` (27 owned paths; exact tree, parent and signature verified). SQLite recovery, JSONL settlement/recovery, portable AW and signed replica focused revalidation passed. No push.

## Native singleton authored Read port — 2026-12-02

- [x] Explicit `AuthoredReadScope` selects one distinct native non-claim Read registration for the exact native parent registration. Weak owner/registration pins avoid retention cycles; selection is not a grant. Ordinary Tool methods remain available; opt-in `execute_with_read` receives a borrowed, non-clonable `NativeReadPort` only in the original singleton dispatcher. Scoped parents are excluded from parallel waves.
- [x] Original TurnMachine and TurnJournal admit and acknowledge the authored child before effect. The shared singleton context validation and exact current parent/child grants and Actor Envelope guard dispatch and publication. One child only, no recursive scoped leaf, same deadline and cancellation, original remaining call capacity including reserved provider suffix, and shared result budget. Child result remains native, not an Assistant proposal or provider Tool message.
- [x] Pending intent/receipt acknowledgement stays with the port across dropped child futures; callback authority expires before draining. Cancellation or abandonment settles an acknowledged open child before parent settlement; an already factual receipt remains intact. Journal acknowledgement faults fail closed without duplicate ambiguous appends. No second effect executor, ledger, schema or dependency.
- **Verified:** Rust/Cargo 1.95.0 locked/offline, real SQLite-backed `native_authored_read` integration passed on the final Rust tree: successful child/parent, exhausted call capacity, cancellation in effect, cancellation after durable intent before acknowledgement, and cancellation after durable receipt before acknowledgement. Strict core all-features Clippy passed on final Rust tree. Final core lib/journal/tool_loop/parallel_read_waves/portable_embedded_parity rerun: 197 passed/1 ignored. Earlier minimal CLI check passed (two existing warnings). Scoped formatting and whitespace check passed.
- **Scope:** five Rust paths (core agent.rs, agent/authored_read.rs, tool.rs, lib.rs; Store tests/store.rs), this TODO and CURRENT_HANDOFF. Unstaged on `42cda6b`; no second commit/push. Ordinary path adds a scope getter and optional batch pointer, not a new authored allocation; no measured latency claim.
- **Next:** preserve authored origin in browser and relevant wire/display readers (including generated web bundle) and qualify the opt-in host wiring before enabling any default consumer. Initial SDK port requires original journal, distinct native Read leaf, no source-bound/claim-gated route, no recursive dispatch and no active Tool-stage hook. General ctx.tools.call, Hook/Context/other role ports, complete causal resource limits, source-specific physical reconciliation, ABI3, retirement and HP-1–3 remain open. No workspace-wide, pinned 1.98.1, cross-platform or release qualification. Keep coherent ~30-minute checkpoints, simple shared primitives, focused tests and targeted hot-path optimization.

- Signed locally as `2075a072539202a043e0a3aec51b8b2a4b66b4e6` on `42cda6b` (five Rust paths and two docs). The interrupted turn recorded the native SQLite regression and strict core Clippy rerun; recovery independently verified the existing SSH signature and parent. No push.

## Authored Tool observation and display — 2026-12-03 recovery checkpoint

- [x] Recovered the interrupted twelve-file browser/headless/terminal/workspace slice on signed `2075a07`. The previous bridge job is unavailable, so results were re-executed; not inferred from its missing output. No new execution port, default consumer, capability, journal or authority.
- [x] Browser: shared `toolRecordLabel` recognizes the versioned `authored_call_v1` shape, displays child and parent in legacy browser, SolidJS, workspace logs and sidebars, rejects ambiguous/malformed origin labels; no argument/output included in label. Rebuilt committed Vite `web/dist/app.js`. Existing typed snapshot is the owner projection; no alternate DTO, transport or polling stream.
- [x] Real persistent HTTP regression opts a native parent into an exact Read leaf, waits on its entered/release barrier, observes both running and settled records through authorized `/api/session`, checks exact child origin/source and receipt against SQLite, and verifies one provider Tool result (the parent only). It does not enable a production registration.
- [x] Headless event v1 retains ordinary event shape and adds `authored_origin_v1` only to child start/finish projections; exact parent/source evidence, no arguments, existing 16 KiB UTF-8-safe result preview. It is factual observation, never a grant or a provider message.
- [x] Terminal/workspace: shared `tool_label` borrows ordinary names, formats authored labels; shared factual receipt renderer retains authored children independently of provider trace, even on recovery. Recovered full view and completed the previously missed inline live/settled view; collapsed output remains hidden. Workspace activity labels preserve parent identity. No fabricated trace.
- **Verified on L5 (Rust/Cargo 1.95.0, locked/offline; installed AW_BASH and AW_GIT):** `node --test tests/web_model.test.mjs` 40 passed; `(cd web && npm run build)` passed; actual `aw-cli --lib` persistent HTTP regression passed; `--bin aw tui::agent_chrome::tests::` 8 and `tui::inline::tests::` 18 passed; `--lib headless::tests::` 4 passed; `--lib web::tests:: -- --skip web::tests::embedded_browser_shell_is_solid_abird_and_workspace_first` 102 passed/1 ignored. Minimal CLI check passed with existing configured_agent_options/local_provider_account dead-code warnings. Default CLI lib/bin Clippy passed with `--no-deps -- -D warnings -A clippy::large_enum_variant` (known DriverCommand size exception). Scoped rustfmt/diff check passed. First HTTP binary filter ran zero tests; corrected to library. First broad web run 95 passed/8 failed/1 ignored: seven fixtures needed AW_GIT, all seven passed with installed Git; the remaining unrelated sidebar assertion expects 286px but both HEAD and current source have 292px. It stays excluded/open; no UX or CSS change. Vite retained npm store-dir/chunk-size warnings. No workspace-wide, pinned-toolchain, live external-browser automation, cross-platform, release or benchmark claim.
- **Scope:** thirteen implementation paths: src/{headless,presentation,web}.rs, src/tui/{agent_chrome,inline}.rs, src/workspace/owner.rs, tests/web_model.test.mjs, web/{app,model,workspace,workspace-sidebars}.js, web/src/main.jsx, web/dist/app.js. Four documentation paths: this TODO, CURRENT_HANDOFF and new 2026-12-03 comprehensive handoff/next-agent prompt. Verified owned slice remains unstaged; no commit/push in recovery. Preserve all other work/staging.
- [x] Redacted Jobs `tool_calls` reader and explicit opt-in native host consumer qualified in the following continuation. No default registration or broader authority.
- **Next:** review/commit the verified recovery scope only when authorized; complete the remaining authorized reader and opt-in host boundary, then grow the general scoped invocation/typed host-port contract through existing owners. Preserve exact parent/source, journal-first effects, callback expiry, deadlines/budgets and receipt-before-parent settlement. Current port remains singleton, Read-only, one selected native non-claim leaf, original journal required, no recursive scope or active Tool-stage hook. HP-1–3, complete causal budgets, wider effects/roles, typed State, independent auxiliary selection, revision coexistence/retirement, ABI 3 and all broader acceptance gates remain open. Coherent ~30-minute turns; simple Rust, maximal reuse, focused verification, targeted hot-path performance.

## Native authored receipt and redacted Jobs history — 2026-12-03 continuation

- [x] Revalidated signed HEAD/parent against configured SSH signer (temporary allowed-signers file; default file absent), all 13 Appendix D source SHA-256s and empty owned staging. Browser model 40, persistent HTTP 1, headless 4, inline terminal 18 and agent chrome 8 passed. Recovery source unchanged.
- [x] Shared redacted Jobs history projector adds only `authored_parent_call_id` on authored child rows. Original Turn/provenance and id/name/status, idle Agent view ACL, filters, cursors, byte bounds and explicit redaction remain. A name-filtered child retains the same-Turn parent ID even if the parent row is omitted; that ID is existing authorized Turn metadata, not authority. No authored source/arguments/output disclosure or new view/owner.
- [x] `NativeReadPort::call_record` returns a borrowed exact acknowledged `&ToolRecord` after existing current-authority release checks. Moves bounded output into the original record; no additional native result copy. `call` remains the owned output-only convenience through the same path. No additional effect, state, receipt owner, schema or dependency. Borrow confined to the port; receipt is evidence, not a new grant.
- [x] Real public LocalHost composition plus AW Service/Router: opt-in `history_summary` invokes the actual registered jobs_read leaf against a settled Agent, under controlled Actor Input and original SQLite journal. Counts redacted receipts; model sees only parent result. Reloaded records match exact child origin/source and parent; direct Jobs view and name-filtered view match metadata-only shape; seed path/payload excluded. Revoking jobs_read prevents a subsequent authored child in direct bound dispatch. Existing configured finite constructor requirement retained: select read/batch/jobs_read, revoke unneeded grants before Actor attachment. No fixture leaf or production registration. This is a configured root integration, not the complete external public-crates-only consumer gate.
- **Verified final source:** Rust/Cargo 1.95.0 locked/offline, installed AW_BASH/AW_GIT. All 15 jobs_list integrations; SQLite `native_authored_read` (success, capacity, effect/intent/receipt cancellation); persistent HTTP authored record regression; scoped rustfmt/diff checks. Strict all-features core library Clippy passed. Broader all-targets core Clippy blocked by two existing `cloned_ref_to_slice_refs` in unchanged journal.rs:1168/1173; leave outside this slice. Initial opt-in fixture selected jobs_read alone and hit existing constructor selection refusal; corrected without production configuration changes.
- Final CLI lib/bin/jobs_list Clippy passed (`-D warnings -A clippy::large_enum_variant`, existing exception). Minimal CLI `--no-default-features --features minimal` passed with the two pre-existing dead-code warnings. All owned shell jobs terminal and ACKed.
- **Scope (unstaged, no new commit):** three additional Rust files: crates/aw-agent-core/src/agent/authored_read.rs, src/agent_jobs.rs, tests/jobs_list.rs. Exact hashes in CURRENT_HANDOFF. Prior recovery's 13 implementation files remain byte-identical; four owned docs carry current continuation. 16 implementation + 4 documentation paths on signed `2075a07`. No push/fetch/deploy; no unrelated changes/staging inspection.
- **Next:** revalidate the exact 20-path combined scope and commit signed only on explicit authorization. Generalize the scoped Read port toward a bounded host-selected set of exact native leaf registrations and explicitly bounded sequential sibling calls. Start with original TurnMachine, AuthoredToolIntent and SQLite/JSONL one-open-intent proofs; retain single-call behavior as default, current exact grants, one in-flight child, shared remaining capacity/deadline/bytes and terminal fail-closed drain. Qualify a real composition; do not widen effects, roles, reentry, active Tool hooks, source/claim routes or default registration in that slice. Wider typed roles/State, independent auxiliary selection, complete causal limits, coexistence/retirement, ABI 3 and HP-1–3 remain open. No pinned 1.98.1, workspace-wide, cross-platform, performance or release qualification.

## Bounded native Read siblings — 2026-12-03 continuation

- [x] Revalidated prior 16 source identities, signed HEAD coordinates and empty owned index. Prior 13 display/wire files and redacted Jobs projector unchanged; continue only the authored port, original validator and affected tests.
- [x] `ToolBindingAuthority::authorize_authored_reads(parent, targets, max_calls)` captures 1–32 distinct exact native non-claim Read registrations and an explicit nonzero ceiling (at most the portable Turn maximum 128). Parent and targets use weak registration pins; invalid/self/duplicate/claim/non-Read selections refuse. No grant or runtime installation follows selection. The old singleton constructor delegates with ceiling 1. `target()` is the first selected target for compatibility; `targets()` borrows the exact ordered selection. Every call still names its actual target.
- [x] Original borrowed NativeReadPort admits sequential siblings (including repeated selected names), one open child only. Count is charged at successful portable admission, not inert rejected preflight. Reuse existing remaining Turn capacity (including reserved provider suffix), deadline, byte/argument overhead and parent result reserve, original cancellation/current parent and child grants, exact Actor Envelope and journal acknowledgement. A dropped or failed admitted child cannot resume sibling execution; an acknowledged factual ToolOutput error remains a factual receipt. Original shared AuthoredToolIntent validator also denies subsequent sibling admission after a same-parent Interrupted receipt. No extra executor, task, journal, persistent scope table, schema, dependency or ordinary-path allocation. Selection uses a small immutable slice; no per-call selection allocation. No measured throughput claim.
- [x] Real existing LocalHost/Actor/SQLite/Jobs consumer uses jobs_read then jobs_get, retains both exact child receipts/IDs and the same parent, emits parent-only provider result and redacted history, refuses an over-ceiling call and keeps first receipt when second grant revoked. Existing SQLite native fixture exercises default singleton, repeat-selected siblings, shared call/byte exhaustion and second-child effect/intent/receipt acknowledgement cancellation (11 scenarios total). Existing JSONL format-3 test settles both children or recovers an open second child, preserves first factual result and forks both identities. Existing kernel test reserves the provider suffix across sequential siblings; shared journal test denies overlap and continuation after interruption.
- **Verified (L5, Rust/Cargo 1.95.0, locked/offline, installed AW_BASH/AW_GIT):** kernel 35; core lib/tool_loop/parallel_read_waves 181 passed/1 ignored (corrected initial journal::tests:: zero-test filter); SQLite native_authored_read passed (11 scenarios); JSONL authored_origin_survives_finish_recovery_and_versioned_fork passed (normal/recovery/fork); CLI jobs_list 15 passed; scoped rustfmt/diff passed. Persistent HTTP regression passed. Strict core all-features/all-targets Clippy passed after simplifying the registration predicate and correcting the two pre-existing journal-test clone lints. Final focused journal (2), SQLite (11 scenarios), and native Jobs consumer rerun passed on corrected source. CLI lib/jobs_list Clippy passed with existing large_enum_variant exception; minimal CLI check passed with two existing dead-code warnings. All owned test jobs completed and ACKed.
- **Scope:** seven Rust paths edited this turn (core tool.rs, agent/authored_read.rs, journal.rs; kernel turn.rs test only; Store tests/store.rs; JSONL lib.rs test only; CLI tests/jobs_list.rs). Five additional owned implementation paths, two updated from prior scope. Combined 21 implementation + 4 docs = 25 owned paths, unstaged on signed 2075a07. Exact current identities in CURRENT_HANDOFF; Appendix D and prior current-state tables are historical. No new commit/push/deploy, no reserved UX access.
- **Next:** revalidate combined owned scope; commit only on explicit authorization. Continue typed native role host-port contracts using a real owner consumer and the existing typed operation/receipt values. Establish one concrete typed invocation boundary (encoded model/journal data only at its existing codec; pure native data stays typed), then exact causal admission for non-Tool roles before giving them effectful ports. Do not invent generic execution bus/manager or fake Tool parent for Hook/Context/Action. Current scoped invocation remains native trusted-host Read, singleton parent, sequential leaf children, no active Tool-stage hooks, recursive invocation, source-bound/claim-gated routes or default consumer. Wider effects, complete causal budgets/role ports, typed State, independent auxiliary selection, admitted overlap/retirement, ABI3 and HP-1–3 remain open. No pinned toolchain, cross-platform, workspace release or performance qualification.

## Typed authored Read request — 2026-12-03

- Revalidated L5/main signed `2075a07` / parent `42cda6b`: all 21 prior implementation SHA-256s and the empty 25-path owned index matched. Browser model (40), persistent HTTP, Jobs history consumer and SQLite native authored Read passed before editing. The 13-file recovery and reader/sibling work were not reapplied.
- `AuthoredReadRequest` supplies a static target name and an inert codec for the **existing** encoded Tool/journal boundary; the native type needs no serde implementation. `NativeReadPort::call_typed` captures the selected binding before encoding, then uses the same validation, admission, cancellation, effect, durable receipt and final authority check as `call_record`. Returns a borrowed acknowledged record, not a second typed receipt. The length from original envelope validation now feeds byte accounting without a second serialization there.
- `aw_tools_adapter::JobsGet` shares the existing finite request type and original Agent/Turn/finite router. `FiniteJobGet` remains a public spelling; omitted tail uses the existing host default, explicit zero requests only metadata. The opt-in consumer uses zero. No Jobs history fields/permissions changed; no extra journal, registration, dependency or format.
- Real LocalHost/Actor/SQLite Jobs consumer: typed second sibling, exact persisted arguments and causal receipt, only parent output in provider dialogue, over-limit refusal and first receipt preserved on second-grant revocation. Public Store integration: independent typed request through the same port, invalid arguments refused by the original Tool without spending a slot; success, exhaustion and cancellation before/after acknowledgements in the existing 11 scenarios.
- **Verified on L5, Rust/Cargo 1.95.0, locked/offline, installed AW_BASH/AW_GIT:** `cargo test -p aw-agent-core --lib --test tool_loop --test parallel_read_waves` (181 passed/one ignored); `-p aw-store --test store native_authored_read` (one test, 11 scenarios); `-p aw-tools-adapter --lib finite_get_` (5); `-p aw-cli --test jobs_list` (15). CLI library persistent authored HTTP (1), headless (4), binary inline (18) and agent chrome (8) passed. Scoped rustfmt/diff checks; strict Clippy core all-features/all-targets, adapter lib, CLI lib/jobs_list (existing large_enum_variant exception). Minimal CLI check passed with the two existing dead-code warnings. No whole web/workspace pass claimed.
- **Scope:** eight Rust paths touched, four newly in scope; combined 25 implementation + four docs, all unstaged. Exact identities in [CURRENT_HANDOFF](../../docs/CURRENT_HANDOFF.md). No commit authorization inferred for the expanded scope; no push, fetch or deploy.
- **Next:** qualify the exact original operation/admission for one non-Tool role. Initial ContextProgram/Prompt projection precedes journaled Turn admission; do not lend it a Tool parent's authority. Require an original causal fact and current authority, or refuse before effect. Keep one native singleton parent with bounded sequential Read leaves; no recursion, active Tool-stage hooks, source/claim routes or default consumer. HP-1–3 and integrated public embedded/attached/MCP remain open. No pinned toolchain, full workspace/release, performance or cross-platform qualification.
