# AW live programmable harness — comprehensive takeover, 10 December 2026

**Project:** p/abird/aw · **Authoring:** dotlink---l5 ONLY · **Checkout:** /home/pvl/spaces/abird/src/aw, existing main.
**Cut:** 10 December 2026, Asia/Singapore. Workspace views remains active; next offline/stale/expiry presentation, then remaining PTY/partition, then DL-200. Wider harness paused. See §10.
**Signed current implementation checkpoint:** `5627f2a9853c473ae1b2c1149b8de4f673658cc6` (or descendant). Backend `9e1c85e`, native `9f51752`, browser `56db9cf` and real consumer fixture `5627f2a` capture the previously uncommitted remote Workspace/Agent slices. This documentation closes the publication batch.
**Prior verified publication:** `abf9d718a22fec7b7cbc8429593da6c46ec64990`. New source/fixture commits are signed and verified locally; this handoff is prepared for the authorized fast-forward publication. Verify actual upstream HEAD and current checkout; do not infer push success from this pre-publication record. No further commit/push without explicit authorization.

This document is the current takeover narrative, technical context, qualification map, decisions and continuation plan. The companion [complete history, original design catalog and pending-work index](AW-HISTORY-THROUGH-2026-12-10.md) reaches the rebuilt root, all 923 first-parent commits through the signed current fixture checkpoint, the 143 retained original design records and the exact live harness checklist's remaining items plus the Workspace/DL-200 and deferred-gate reading map. Its links preserve full specifications and historical execution records without copying them into another competing specification. Read the live code and owning plan for the actual operation; dates and old checklists are historical context, not authority to undo later decisions.

## 0. Required takeover protocol

1. Read [AGENTS.md](../../AGENTS.md), then [plan conventions](../plans/README.md), then **only the selected Workspace views and DL-200 ownership rows** in the root queue (Toolset/shared-runtime rows only if reconciling their closeouts). The current owner is recorded there. Do not reconcile that shared queue independently. Never inspect, list, read, write, stage, stash, reset or commit the reserved `.agents/plans/ux/` subtree, including its staged entries. Treat other agents' work as opaque.
2. Read this handoff and [history companion](AW-HISTORY-THROUGH-2026-12-10.md), including the coverage limitations and open-work index. The latter has the complete first-parent ledger and exact reading map for original plans. Earlier handoffs are still intact. Do not treat the old December 9 starting prompt as current.
3. Read [§10 current priorities](#10-current-implementation-order--workspace-views-first), the [Workspace views TODO](../plans/workspace-views/TODO.md) and [remote-device trust contract](../plans/workspace-views/REMOTE-DEVICE-TRUST.md) first for implementation; then the [DL-200 specification](../plans/dl200-unified-jobs-agent-events-2026-11-20/SPEC.md) and owning checklist when that lane begins. For the paused harness context, read the [harness plan overview](../plans/live-programmable-harness-2026-11-28/README.md), [implementation contract](../plans/live-programmable-harness-2026-11-28/IMPLEMENTATION.md), [current Codex acceptance record](../plans/live-programmable-harness-2026-11-28/CODEX_PARITY.md) and the current relevant HP section of [TODO.md](../plans/live-programmable-harness-2026-11-28/TODO.md). Use the companion's line map to read the larger documents in bounded ranges. Follow each source anchor relevant to the work. The earlier documents remain available for exact historical designs, not mandatory reimplementation.
4. Inspect the actual checkout before mutating anything. Verify the current signed implementation groups in §8 and inspect only owned paths. The earlier dirty inventory is historical; its source and documentation are captured in this publication batch. Preserve any newer work and other agents' staging.
5. Start at §10.2, offline/stale/expiry presentation after the actual browser/native remote Agent document qualification. Earlier unanswered-required-question continuation remains paused until the higher priorities. No new branch/worktree, parallel owner or further commit/push without explicit authorization.

```sh
cd /home/pvl/spaces/abird/src/aw
rg -n '^- \[~\].*(workspace-views —|dl200-unified-jobs-agent-events-2026-11-20)' .agents/plans/TODO.md
git symbolic-ref HEAD
git rev-parse HEAD refs/remotes/origin/main
git merge-base --is-ancestor abf9d718a22fec7b7cbc8429593da6c46ec64990 HEAD
git status --short --branch -- . ':(exclude).agents/plans/ux' ':(exclude).agents/plans/ux/**'
git diff --cached --stat -- . ':(exclude).agents/plans/ux' ':(exclude).agents/plans/ux/**'
git diff --stat -- . ':(exclude).agents/plans/ux' ':(exclude).agents/plans/ux/**'
git diff --check -- . ':(exclude).agents/plans/ux' ':(exclude).agents/plans/ux/**'
```

Do not run broad status, diff or staged-tree inspection without those exclusions. Never list a containing directory recursively if that would enumerate the reserved subtree. Use the existing main checkout and normal first-party build cache. L5 is the only source authoring connector; A1 and X2 are execution/testing hosts only when explicitly needed, with source synchronized by an authorized Git bundle. No new services, public deployment, credential changes, spending, remote configuration or destructive action without separate authorization. Keep each working turn around the user's requested 30-minute maximum; stop at a coherent, verified boundary and state what is still incomplete.

**Engineering contract from the user:** clean, robust, intuitive, elegant, composable and reusable primitives. Maximize reuse across Rust libraries. Prefer typed, zero-cost or low-overhead abstractions where they make the design simpler; target hot paths without introducing a maintenance burden. Do not over-engineer tests, checks, evidence granularity or test infrastructure. Reuse real consumer fixtures and add the smallest focused regression that catches a substantive defect. Do not let a fixture limit masquerade as a rejected design. Prefer a useful implementation over broad claims or evidence dumps.

## 1. Original product direction and architectural invariants

The initial AW project was one Rust Agent and tool environment with native terminal, Git, PTY, typed tools, provider adapters and durable history. It evolved into a local-first, multi-machine/multi-user programmable harness, not a collection of disconnected agents. The user model is Domain → Workspace → Session; Agent/branch/Turn and Job references name execution facts, not a view or an authority token.

The live harness proposal was written 28 November from base `a47492f45813f1e85f85e706e7f33292f0c3e6f0`. Its original intent is preserved in [DESIGN.md](../plans/live-programmable-harness-2026-11-28/DESIGN.md). AW is the agent behavior, environment, orchestration and evaluation layer. ZeroGravity is the independent inference/model/device/kernel layer; neither depends on the other's internal scheduler or release. The user may author a harness in Rust or, after HP-6, dynamic TS/JS. SDK is primary; CLI, TUI, Web, MCP, editor and other consumers expose that same owner contract. Application-specific workflow belongs above it.

| Boundary | Binding decision |
|---|---|
| Runtime and hooks | Four primitives only: Runtime, Actor, Message, Envelope. Hook verbs Next and Defer. Harness definitions are composition, not another Runtime primitive. One original Agent, TurnMachine, ToolRegistry, ToolPolicy and TurnJournal. [Runtime](RUNTIME-FOUR-PRIMITIVES-AND-SERVICES-2026-10-11.md), [hook trust](RUNTIME-HOOKS-TRUST-AND-POLICY-2026-10-11.md), [architecture](ARCHITECTURE.md). |
| Host operations | Typed domain facets over existing owners. Authenticated CallContext, semantic operation key, expected binding/epoch/revision, bounded cancellation and explicit factual outcome. Embedded starts no listener. Attached selects an exact owner. A transport request ID is not an operation key. |
| Composition | Definition → normalized immutable revision → prepared resolved component closure → expected-binding activation. Durable metadata can be replayed; native handles cannot be reconstructed from a digest. A Turn retains its selected revision, Hook order, State, dependencies, budget and provider selection. New revisions apply only to eligible future admission. |
| Component authority | Installed definition, selected binding and granted effect are distinct. Tool/Hook/strategy/context/routing/state/event/view/evaluator/provider families share the original owners and typed ports. Named labels are not permission. Installed component IDs/versions identify implementations. Never grant absent or unselected implementations. |
| Roles | Planner, reviewer, guardian, team coordination, join/stop/review schemas and workflows are application configuration. Core contains generic Agent/Job/pipeline/tools/permissions, not hard-coded role-specific agents or prompts. User explicitly requested removal of role-specific policy. `d5430ad`, `d991fad` and `f416198` record the design, removal and policy-data transition. Historical read-only-v1/none-v1 and old role receipts remain readable, not defaults to hard-code. |
| Authority | Actor, source, site, effect, writer epoch, original Input/Turn/ancestry and current grants. Admission, actual provider dispatch/spend, tool effect, journal completion, attachment and disclosure are separate. Keep paid results and usage even if attachment or disclosure fails. Never reveal private reasoning, credentials, raw authority or another Actor's data. |
| Storage and recovery | Exclusive owner.lock; trusted local direct is a separate explicit profile. Immutable admission and effect intent before execution. Preserve writer epoch, restore/quarantine, original source custody and current access checks. Unknown is not failed, absent or zero cost. Do not replay unknown effects. No raw WAL sync, deleting owner.lock or bypassing quarantine. |
| Output | Finite Jobs use explicit raw-byte offsets, independently authorized read and per-consumer ACK. A retained page is not an ACK or proof of delivery. After dead JobManager loss, only journaled/copied bytes are guaranteed. Standing occurrences use original constructor identity and durable event checkpoints. Views do not retarget active work. |
| Portability | Preserve no_std/alloc kernel, minimal/stateless/JSONL and feature cuts; do not pull CLI/server/provider/SQLite dependencies into lightweight SDK or kernel. Rust native calls and wire adapters use the same typed contracts. Shared Process is distinct from user PTY. |

**Actual version vs inherited prose:** Cargo workspace is 0.15.0; live `crates/aw-store/src/lib.rs` has `LATEST_SCHEMA_VERSION = 77`; migration 077 added web input parts, qualified from a schema-76 text Turn. JSONL v1 and native application protocol v1, Control v2 remain applicable. AGENTS.md's schema 33 wording is inherited and stale relative to the actual signed source; do not "fix" it by migrating backward or authorize a new migration from this handoff. No new SQLite schema was added in the four latest implementation checkpoints. Numbered product phases stop at 68. HP-1–10 and DL-200 phases 0–7 are separate naming schemes. 64/65 indexing/LSP and E6 firmware remain parked. Do not invent Phase 69, claim full v1.5/agentc/security parity, or merge ZeroGravity's roadmap into AW.

## 2. Full historical context — where all earlier work lives

The [history companion](AW-HISTORY-THROUGH-2026-12-10.md) supplies all exact first-parent commit IDs in chronological order, the full retained original plan path list and the current plan's section/unchecked-item index. The earlier histories contain detailed code changes, historical comparisons, decisions, original specs and verification cut-by-cut. Use these sources instead of reviving a superseded target or re-running every historical test.

| Period | Evolution and authoritative historical detail |
|---|---|
| Phases 0–11, September | Core Agent, tools, SQLite/JSONL, provider and terminal foundations; native Ratatui/Git/PTY, paired browser, local attachment. [October comprehensive handoff](../archive/2026-q4/notes/AW-COMPREHENSIVE-HANDOFF-2026-10-19.md#3-original-foundations-through-phase-11), [original roadmap](../archive/2026-q4/docs/ROADMAP.md). |
| Phases 12–35 | Durable LLM operation/retry identity, Domain/Machine, pinned QUIC routes and Fleet/federation, semantic sync, signed Workspace handoff, writer epochs, encrypted SecretStore, OIDC/OAuth, context materialization, exclusive owner. [Database architecture](DATABASE-ARCHITECTURE.md), [credential placement](CREDENTIAL-PLACEMENT.md), [retry](LLM-RETRY-RECOVERY.md), original numbered records in companion. |
| Phases 36–50 | One CLI schema, onboarding, shared drafts, pipelines/routing affinity, isolated child Sessions/worktrees, delegation budgets/recursion, child routing and team coordination, Agent reactivation. Historical planner/reviewer/guardian paths later retired in favor of application-authored coordination. |
| Phases 51–68 and post-phase fixes | Native modes, rendering/Markdown, terminal lifecycle and scrollback, explicit resource/skill provenance, Solid web presentation, rich media, portable skills, schedules and release. 64/65 parked. [Accepted historical work](../archive/2026-q4/plans/phases-0-68-source-checkpoint-2026-10-18.md). |
| R/E and AW-P6 | Portable kernel/Agent, provider/search/MCP, extensions, compaction/retry, project-resource approvals, headless/RPC/CLI, zero-import WASM, libc-free Linux and C11 consumer. P6 covers Runtime/Actor/Message/Envelope, hooks, encrypted inputs, management/receipt/epoch/commit fences, composite backups, quarantine and nonexecuting reconciliation. [P6 master plan](../archive/2026-q4/plans/AW-P6-FOUR-PRIMITIVES-MASTER-PLAN-2026-10-11.md). |
| `47ee8a0` and October–November | User accepted this historical checkpoint (position 261) for the scope then verified, not blanket release acceptance. Original Linux PTY, native/web scoped Files/Git/Review, docking/delegated views, device selection and DL-150 convergence. [Workspace closeout](../archive/2026-q4/notes/WORKSPACE-VIEWS-UX-COMPREHENSIVE-HANDOFF-2026-11-14.md), [November synthesis](../archive/2026-q4/notes/AW-FULL-COMPREHENSIVE-HANDOFF-2026-11-15.md), [dotlink tool port](../plans/dotlink-tool-port/README.md). |
| DL-200 20–27 November | R1–R6 refined and sealed; shared Process, authority/ACL/Agent, source-first Events, immutable Git/native source capture and restore, checkpoint/Vault custody, ancestor-fenced Job traversal. [R6 spec](../plans/dl200-unified-jobs-agent-events-2026-11-20/SPEC.md), [checklist](../plans/dl200-unified-jobs-agent-events-2026-11-20/TODO.md), [27 November late handoff](../archive/2026-q4/notes/AW-DL200-PHASE3-FULL-COMPREHENSIVE-HANDOFF-2026-11-27-LATE.md). Shared runtime cutover reached dotlink; frozen physical mount/config-v13 convergence remains separately owned. |
| 28 Nov–3 Dec | Original programmable harness design, scoped native foundation, host operations, immutable candidate/pin, registry and State, ordered Hook refs, safe suffix replacement, exact revisions for original paid admission and quiescence. [29 Nov](../archive/2026-q4/notes/AW-LIVE-HARNESS-FULL-COMPREHENSIVE-HANDOFF-2026-11-29.md), [30 Nov](../archive/2026-q4/notes/AW-LIVE-HARNESS-FULL-COMPREHENSIVE-HANDOFF-2026-11-30.md), [3 Dec](../archive/2026-q4/notes/AW-LIVE-HARNESS-FULL-COMPREHENSIVE-HANDOFF-2026-12-03.md). |
| 4–6 Dec | Shared Control, finite Jobs and Events APIs, receipt lookup, source-first observation, remove unnecessary harness-specific/job subscription abstractions; constructors create watches/alarms. M1 acceptance and client expansion. [4 Dec ledger](../archive/2026-q4/notes/AW-LIVE-HARNESS-FULL-COMPREHENSIVE-HANDOFF-2026-12-04.md), [6 Dec handoff](AW-LIVE-HARNESS-FULL-COMPREHENSIVE-HANDOFF-2026-12-06.md), [6 Dec history](../archive/2026-q4/notes/AW-LIVE-HARNESS-HISTORY-THROUGH-2026-12-06.md). |
| 6–7 Dec | Finite output GET/read offsets, input/ACK/cancellation, Rust binary-copy example, durable source Events/Histate SQLite example, watches/alarms, fixed-cut Turn history, attached MCP submission Task, original Input guard for cancellation (not just allocated Turn). [7 Dec handoff](AW-LIVE-HARNESS-FULL-COMPREHENSIVE-HANDOFF-2026-12-07.md). |
| 7–8 Dec | Private child creation/initial and subsequent keyed Inputs, taskless create, revision inspection/activation between Turns, funded delegation, skill and per-child MCP selection; sibling cannot use another child's grant. Retire hard-coded roles and policies. [8 Dec handoff](AW-LIVE-HARNESS-FULL-COMPREHENSIVE-HANDOFF-2026-12-08.md), [8 Dec product baseline](AW-ROADMAP-AND-CODEX-PI-PARITY-2026-12-08.md). |
| 8–9 Dec before isolation | `1ba0464` two-child handoff, `f25c48e` resume exact pending child, `9d768eb` pinned occurrence-level Context explanation and bounded UTF-8. Ordered media, final JSON Schema, durable receipt recovery, steer, follow-up, ask_user, side question, approval, browser. `5efa054`, `efc99ce`, `313bb44` shared Linux Process/Graph sandbox. [9 Dec historical companion](../archive/2026-q4/notes/AW-HISTORY-THROUGH-2026-12-09.md). |
| 9 Dec published | CLI one-shot and private owner isolation, exact Bash approval, actual VS Code, reviewed Git derivation, native ordinary commands/Job control. See §5 and 14-commit extension in companion. |
| 10 Dec committed implementation cut | Pinned isolated repository worker, app-side reviewed draft publication, hard worker-loss plus live retained-output latency fix, explicit unstarted text recovery. See §§6.1–6.4 and 8. Five new signed commits published through `abf9d71`. |
| 10 Dec owner reprioritization | Finish Toolset, shared runtime (defer native Windows/macOS), Workspace views, then DL-200, before remaining live harness. Toolset 36/36 and shared/Linux 128/128 nondeferred qualified; seven deferred entries remain visible. See §§6.5 and 10.1. |
| 10 Dec latest unpublished Workspace cut | Actual two-AwNode read failure reproduced and fixed; bounded large-file/Review response; reusable rendezvous live-pair confirmation/rematch; typed resident denial; exact persisted grant inspection/revoke and explicit fresh grant. See §§6.6–6.8 and Workspace trust §§12–14. Shipping client, remote Agent/member views, offline/custody gates remain. |

The earlier [December 3 catalog](../archive/2026-q4/notes/AW-LIVE-HARNESS-FULL-COMPREHENSIVE-HANDOFF-2026-12-03.md#appendix-b-all-143-retained-original-plan-records) and [December 9 history](../archive/2026-q4/notes/AW-HISTORY-THROUGH-2026-12-09.md) preserve the original specification and implementation reading maps. The catalogs link 143 retained Markdown records, mostly in the [2026 Q4 archive](../archive/2026-q4/): 60 numbered records, 47 P6, 24 portable/parity/CLI, seven post-phase reviews, five other. The earliest phases 0, 1, 3–10 and 29 survive through combined accounts and source. The off-repo pre-rewrite bundle's location is unverified. We can certify the retained files and reachable rebuilt Git history, not unseen/deleted external materials or the full private conversation history. Earlier handoffs are historical snapshots with old source paths/status; use the relocated references and live signed source. Do not copy superseded evidence archives back into production.

## 3. Design specifications and dependency order

These files are the governing detailed design and implementation record. For exact line ranges and all open entries, use the companion.

| Specification | What to read |
|---|---|
| [README](../plans/live-programmable-harness-2026-11-28/README.md) | Goals, scope, initial base, document ownership and overall architecture. |
| [DESIGN](../plans/live-programmable-harness-2026-11-28/DESIGN.md) | Layer boundary, source evidence, immutable revision model, live semantics, SDK/MCP, dynamic extensions, experiments, inference and delivery. |
| [FOUNDATIONS](../plans/live-programmable-harness-2026-11-28/FOUNDATIONS.md) | HP-1–3; exact public/native contract, binding, state, hooks, installed inventory, lifetime/retirement and scoped M1 acceptance. |
| [API_AND_PROTOCOLS](../plans/live-programmable-harness-2026-11-28/API_AND_PROTOCOLS.md) | Current vs target method inventory, native context/authority, capability/version, Control v2 framing, mutation/receipt/error semantics, definition preparation, MCP profile/version negotiation, successor Process ABI 3. Do not assume proposed methods implemented. |
| [IMPLEMENTATION](../plans/live-programmable-harness-2026-11-28/IMPLEMENTATION.md) | HP-1–10, milestones M1–M4, reuse/perf constraints, cross-plan mapping and V1–V7 acceptance. |
| [AUTHORING](../plans/live-programmable-harness-2026-11-28/AUTHORING.md) | HP-4 clients/transports, HP-5 context/strategy/state, HP-6 dynamic Process runtime and TS/JS SDK. |
| [LEARNING_AND_DELIVERY](../plans/live-programmable-harness-2026-11-28/LEARNING_AND_DELIVERY.md) | HP-7 experiments, HP-8 bounded improvement, HP-9 optional inference adapters, HP-10 incremental product qualification. |
| [TURN_TIMELINE](../plans/live-programmable-harness-2026-11-28/TURN_TIMELINE.md) | Fixed-cut Turn ordering/page cursor, committed factual observation and final Store disclosure. |
| [CODEX_PARITY](../plans/live-programmable-harness-2026-11-28/CODEX_PARITY.md) | Current daily coding roadmap, decisions, actual executions, limitations and remaining acceptance. |
| [TODO](../plans/live-programmable-harness-2026-11-28/TODO.md) | Original checked commit groups and current open implementation/test gates. Do not overwrite history or mark broad acceptance from narrow passing fixtures. |

M1 HP-1/2/3 deliberately defined all known public contracts and component/lifetime ports before implementing each optional engine. One native default/custom composition, baseline embedded/attached/MCP, discovery, create/send/observe/cancel/prepare/activate; selected capabilities honestly absent. `0ea8293` qualified the scoped exit, `257647a` recorded decision. 55 bounded request/result pairs in 13 families. Seventeen tests across shared owner/control/inputs/strategy/optional components plus interrupted activation; final 881 signed source blobs compared; stateless, JSONL-minimal, host cuts, strict Clippy and external author example. R1/R2 pin: old admitted Turn completes with old behavior or retains interrupted receipt; later eligible Turn gets R2. A digest proves identity not availability. This is not arbitrary State migration or live inference/physical release acceptance. See [M1 decision](../plans/live-programmable-harness-2026-11-28/FOUNDATIONS.md#m1-decision--signed-0ea8293). The broad HP-1–3 checkbox entries remain unchecked; do not redo the qualified scoped exit or mark broader items complete by assumption.

HP-4, HP-5, HP-6, HP-7 and HP-9 may evolve independently after M1; HP-8 depends on HP-7. HP-10 qualifies product cuts as they land. Do not gate all local useful clients on optional research, remote deployment or external inference. Do not invent parallel registry, scheduler, control plane or new core engine.

## 4. Core APIs, runtime and application composition that already exist

### Identity and custody

- Canonical Domain/identity/project/Agent, Turn and finite Process/Graph/node references are typed in aw-control; do not reconstruct "latest Turn" on reconnect. An Actor Input has original request, payload fingerprint, branch head/revision, writer epoch, sender sequence and exact Turn. Scope and revalidate grants before effect/disclosure. Operation receipts and observations describe different facts.
- Original Store lives with exclusive owner; native application protocol v1, shared Control v2 and MCP adapters all route through original Agent/Queue/Job/Store. `operations.get` is only public semantic mutation-receipt lookup. It is not job output or a second receipt ledger. `jobs.get` is factual observation. Jobs constructors, not generic jobs_create, allocate original work: agents, processes/graphs, `fs.watch`, `alarm`. Avoid resurrecting jobs_subscribe, when, or parallel harness_ APIs. Exact current wire names in API_AND_PROTOCOLS and aw-control. SDK is most raw typed contract; model tool names/grants are intentionally smaller than SDK/MCP.
- Jobs history and output: `jobs.list` distinguishes finite children and Agent Turns; `jobs.get` uses conditional version/bounded wait. SDK `watch_job` composes it. Raw byte offset reads and independent per-consumer ACK, same original graph root or numbered node, input/EOF, cancellation keyed and exact. Observation doesn't wake/cancel, read doesn't ACK, accepted cancellation doesn't prove process settlement. Reconnect original keys/refs; do not reopen denied streams. `events.subscribe` and `events.read` remain the factual delivery/replay contracts in the implemented profiles; SDK iterator/watching, not a crash-advancing cursor as the authoritative Histate checkpoint. Histate consumer commits occurrence/index effects and checkpoint together, reconciles gaps by baseline scan. Keep this distinct from older wish-list naming.
- Task and child lifecycle: MCP submission Task uses original queued Input; Task ID survives reconnect. Attached Task profile served by running owner, original Actor Input guard on both submission and cancellation, not Turn number alone. Jobs/Turn receipt is original factual result. Private children use keyed creation, exact initial/follow-up Input, selected revision and app-owned budget/policy. Existing subagents library and owner logic, not special role prompts. Fresh revision activation only between eligible Turns, child MCP selections independently granted. Two-child handoff consumer persists exact target binding/rev and second key; pending Input can be explicitly resumed, not rerun paid work. Native tool/skill/MCP scopes remain distinct.
- Harness components: prepared immutable candidate with installed exact references; native snapshots and retained handles; ordered schema-2 Hook chain, host fixed prefix and managed suffix; validation of graph references and ordering; state/read/route/tool callback scopes and disclosure; activation CAS on original adopted driver. Native Context recipes/strategy and independently authored components are supported. Process ABI 2 remains executable; ABI 3 is design until qualified. Read [SDK](SDK.md) and [foundations](../plans/live-programmable-harness-2026-11-28/FOUNDATIONS.md).

### Media, browser and native coding interactions (before current cut)

- Ordered input parts, validation, bounded bytes and explicit provider capability; not PNG-only. Responses images/strict schema through actual read, Chat Completions WAV, Anthropic WebP, Gemini audio/video WebM; no silent media conversion/capability fallback. Durable private Input pins media/schema against original fingerprint; provider schema failure retains paid usage. Image-only recognition on a capable live model remains unexecuted. [test_responses_input.py](../../examples/sdk-client/test_responses_input.py), [test_web_attachments.py](../../examples/sdk-client/test_web_attachments.py), [test_web_structured.py](../../examples/sdk-client/test_web_structured.py).
- Original prompt acceptance (lost response, instance/revision guard), lookup-only PromptStatus with exact original request, separate draft, same-Turn Stop/steer, queued distinct follow-up and explicit resume, optional/required ask_user, separately metered tool-free side question (/btw), exact write approval and Git Review. Native and browser share handler and owner. Required question waits on original Turn/call while previously launched independent Process continues. Reply goes through original keyed staged Input Add/Send; changed answer conflict; skip ends dependent Turn. Browser reload while owner remains live is qualified. An unanswered required question after owner loss is **not** yet continuable (next work).
- Shell and write approval are pre-effect one-call decisions on exact original instance, Run/Turn, call digest and current permission/expiry. A consumed approval is not tool success. Stale conditional write preserves competing edit. Native and browser use shared schema, original authority and receipt. [LOCAL-PROTOCOL](LOCAL-PROTOCOL.md), [BROWSER-WORKSPACE](BROWSER-WORKSPACE.md), [TOOLS](TOOLS.md).
- Read-only search and page opening exercised through explicitly granted stdio MCP loopback service; live quality, authentication, clickable citation and selected compatibility remain separate gates. No actual upstream Codex/Pi benchmark.

## 5. Published delivery checkpoints after the previous handoff

All 14 commits following `313bb44a73cefbe9ea8ba9c8ee58ed2d7bc9b4a4` were verified signed and explicitly pushed to main in the user's previous commit/push request. That earlier cut ended at `9f37b92`, verified on GitHub and locally before the subsequent work in §6. No new push authorization survives into future turns. History companion contains full hashes.

| Commit(s) | Design and qualification |
|---|---|
| `75e8f17` | Stock foreground CLI operator-selected `--tools-bash-sandbox FILE` for persistent and memory-only Agent, pinned runtime/root and writable directories, no ambient Bash fallback. Memory-only Job runtime `bind_memory_owner` binds the original live Agent; another Agent cannot claim its namespace. UID 1000 Linux guest, two provider calls and one actual marker per profile. |
| `c75b8ce` | 9 Dec handoff, historical ledger through `313bb44`. This document supersedes its next-work instruction, not the historical record. |
| `0f7dba0` | Real isolated descendant cancellation and owner-loss using pidfd, original running Job receipt and interrupted Turn; no rerun. Finite Job read after old JobManager death unavailable, no invented success. |
| `38227a3` | Same prepared Bash profile for private Linux long-running Agent/web owner including Session replacement and selected private child. Explicit host selection; read-only root by default, separately granted writable paths. |
| `3d455d2` | Exact reviewed native Bash before launch. One allowed proposal executed; next declined; original receipts recovered. No nested Graph reviewed-shell or future input grant. Browser physical guest qualification. |
| `ca438f5`, `74981fc`, `1a72a15` | Tool-free strict selection review via original native Input and real VS Code 1.149.0. One to sixteen distinct ranges, bounded aggregate 64 KiB; exact URI/document/version/UTF-16 ranges/text digest/EOL. Structured answer explanation + ordered replacements, 128 KiB result, receipt/schema/Turn match. Review every range, all versions checked, one WorkspaceEdit, no auto-save. Any stale selection refuses all. Node and actual desktop qualification. |
| `913acb0` | Reviewed dirty source handoff: exact original base, staged and unstaged trees, only explicitly selected untracked paths, separate indexes, detached fresh child, no parent rewrite. Ignore/untracked/ITA/binary cases. Real Git fixture. |
| `d1a674f` | Bounded `WorktreeHandoffDescriptor` v1, exact normalized tree/patch digest and cold descriptor inspection. Reobserve before execution, cap aggregate review 2 MiB; refuse missing/changed/extra bytes and wrong destination. No retained full source maps in plan. |
| `662de13` | Existing Sandbox Prepared custody, driver recovery schema 5 (not SQLite schema), directory/namespace lease/fence, exact cold inspection and publication. Mismatch Unknown, no cleanup without proven custody; generic execution refuses reviewed schema. Real multi-source Git/SQLite interrupted publication, cold parent edit/replay/replace/close/reconcile; strict tests. |
| `84b2e7f` | Stock offline `sandbox-derive --review` then `--review-digest` confirmation, original request UUID and `--agent-recover`. Review has no Prepared effect. Exact Store/manager/parent/source/destination/base/patch commitment, canonical private root, owner.lock and expected-parent authority. Stale or missing digest refuses construction; original replay lookup independent of current approval. |
| `35de7ee` | Native SDK/CLI ordinary observation, shared composer and Job commands. `Client::observe_prompt` exact original input, native Follow only on matching same instance/run and saved IDs, final PromptStatus; CLI `--attach-observe` JSONL packets, detach only. `--attach-command` instance-pinned typed Command; shared ComposerCommand Steer/Followup, QuestionCommand, ApprovalCommand and pending refs. `--attach-control-command ORIGIN` thin typed Rust SDK adapter. |
| `9f37b92` | Real desktop handoff, live message streaming/read-only history, steering, follow-ups, questions, approvals, typed Turn/Process/Graph observation/control and docs/qualification. Reviewed handoff offline original key, no dirty buffer auto-save; cold recovery exact. Live partial answer before provider release and original reobserve after detach/restart. History exact Session/branch, no switch; retained ancestry not complete journal. Same-Turn steer and follow-up use original request/revision/receipt; question uses exact call; approvals require complete read-only proposal then explicit decision. Process and Graph-node input/EOF, exact 32,771-byte paginated binary read, cancel original root, five operation receipts recovered after restart with writes withdrawn. Node output authority can disappear while root remains visible; explicit root inspection, no denied-stream replay. Admitted follow-up Turn observed through settlement. |

Shared/native/IDE details and actual commands are recorded in [CODEX_PARITY](../plans/live-programmable-harness-2026-11-28/CODEX_PARITY.md#isolation-ide-and-hosted-delivery), [aw-client README](../../crates/aw-client/README.md), [VS Code README](../../examples/vscode/README.md), [LOCAL-PROTOCOL](LOCAL-PROTOCOL.md) and the specific [SDK fixtures](../../examples/sdk-client/README.md). Full local IDE initial scope is qualified, not a production editor feature-complete claim: in-memory gesture metadata, bounded UTF-8 previews, one-shot subprocess per conditional Job read, offline-only reviewed handoff, no durable IDE reload metadata or full journal browsing. Positive follow-up cold resume through CLI, not editor reload. Native/desktop Bash approvals were qualified with trusted local Bash; earlier sandboxed Bash was qualified via browser/Linux guest, not rerun in editor. No actual upstream IDE protocol compatibility claim.

Git publication details: two final logical commits (`35de7ee` shared native surfaces, `9f37b92` consumer + tests/docs) included six accumulated IDE checkpoints. Fourteen signatures verified. The original HTTPS attempt hit missing TLS default trust and an outdated Nix gh helper path. Per-invocation installed Nix CA bundle fixed remote read. Existing authenticated SSH agent + GitHub host keys obtained through verified official HTTPS completed the explicitly authorized push. Remote exact SHA independently confirmed. No persistent auth/remote/trust change. If a future push is authorized, recheck current trust/auth and remote hash; never disable verification or blindly force. Each later publication requires its own explicit authorization.

## 6. Recent implementation and scoped closeout checkpoints

The complete step-by-step descriptions and exact test scopes are also recorded in the four final subsections of [CODEX_PARITY](../plans/live-programmable-harness-2026-11-28/CODEX_PARITY.md). These were working-tree implementations after `9f37b92` at the original handoff cut and are now captured in the four verified signed commits in §8. Their executed qualifications and remaining boundaries are unchanged. Inspect the current source and preserve unrelated staging.

### 6.1 Pinned isolated repository worker (first hosted cut)

Existing `src/bash_sandbox.rs` private profile optionally takes `initial_git_base`, a full Git commit. This is operator bootstrap on a pre-provisioned canonical private standalone detached checkout; no clone/checkout/fetch/commit/grant performed by core. `aw_git::source_driver::verify_pinned_checkout` reuses source restore verification: standalone .git/common directory, pinned physical identities, exact detached base, no replacement/alternate objects, no submodule, exact index and Git-normalized materialized namespace, no hidden entries/ignored foreign bytes. `tree::verify_committed_checkout` reuses `verify_restored`. Recheck base and repository stamps; `guard_managed_checkout` and existing source verifier are the authority, not just status. Profile denies writable Git metadata or writable root, matches original Bash root. Only selected Bash profile enforces OS mounts; native non-Bash tools retain separate grants. Operator excludes external writers and shared mount/hardlink aliases. This is startup-only; not a new durable SourceBinding, deployment, scheduler or recovery ledger.

Source: [source_driver.rs](../../crates/aw-git/src/source_driver.rs), [tree.rs](../../crates/aw-git/src/source_driver/tree.rs), [bash_sandbox.rs](../../src/bash_sandbox.rs), [real repository regression](../../crates/aw-git/tests/repository.rs). `examples/sdk-client/test_hosted_task.py` creates an independent non-local Git clone; wrong base, ignored foreign file, writable Git metadata refused before any provider call. Original private SQLite owner grants Bash plus existing Job controls (jobs_ack, jobs_cancel, jobs_get, jobs_list, jobs_read, jobs_send). Read-only test script/Git, writable src/build; no external network or host sibling. Test fails; one Bash repairs exact source line; same test passes. Marker counts prove no duplicate. Application retains original Input, origin, base/root, effective tool names and profile digest in private `original.json`, not another execution receipt. Discard initial reply; observe exact original running work and completed Turn; reopen original Session with read-only grant, recover exact result and Git Review digest/lines. Dirty checkout is refused as a fresh clean worker.

**Executed:** real unprivileged UID 1000 Linux 7.3.7 KVM guest, Bubblewrap 0.12.0, no host mount or network device, loopback fixture provider. Four provider requests, three Bash calls, two checks and one repair; original repo/metadata/sibling preserved. Admission-only outer connector passed; all 35 real aw-git repository tests, strict affected Git/CLI Clippy and full/reduced builds passed. Guest packaging permission failures were fixed; do not count those failed setup attempts as containment results. The operator-provisioned worker is not a remote deployment or live model service.

### 6.2 Application-side explicit reviewed draft PR publication

Keep repository-specific publication and credential policy **outside core**. `examples/sdk-client/publish_draft.py` is an actual narrow operator adapter. It accepts independently reviewed and separately published Git head on unique same-repository `aw/<uuid>`, numeric repository ID, exact base ref/SHA, head SHA, original Turn and selected Review ID, title/body. Human reviews the full committed delta and independently signs/publishes the branch. Review ID is correlation, not proof or grant for commit content. No Git push/merge/Agent submission capability in this adapter. Operator-private state directory outside worker mounts, canonical absolute paths, private regular files and exclusive/fsynced original intent before POST; unique key/state path, no deleting or changing directory to retry. `task_witness` uses instance-pinned stock native `prompt_status` and `control_origin`, exact saved Session/branch/origin, original durable settled completed Turn, no reconciliation, original base and fingerprint; no model call. Approval digest binds plan, endpoint, exact original task witness. Confirmation repeats checks; decline records local decision only.

Fixed verified GitHub HTTPS API, explicit `AW_DRAFT_PR_TOKEN` in publisher process only, removed from owner-inspection subprocess environment; no credential discovery, redirects, automatic POST replay. Test-only fixture endpoint numeric loopback without real token. Repository ID/name, exact refs and ancestry, absence of existing PR, bounded list results. PR body includes unique original intent marker. Exact result projects repo/PR ID/number/base/head/title/body/draft. Missing, ambiguous, changed or inaccessible facts -> Unknown, not retry permission. Local decline recoverable with no token/endpoint. Recovery uses current read authority, not write authority. No new core tool or receipt ledger. Remote create has no atomic expected-SHA CAS in this adapter; operator excludes concurrent repository/ref/PR writers. Moved refs/edited draft can make exact lookup unavailable; never auto-close/rewrite/retry. Keep intent original directory.

Source [publish_draft.py](../../examples/sdk-client/publish_draft.py), [test_draft_pr.py](../../examples/sdk-client/test_draft_pr.py), fixture reuses `test_hosted_task.py`. Test makes independently committed one-file repair in disposable clone (fixture only unsigned commits), checks committed patch equals original tracked repair, prepublishes exact head to local bare Git repository, uses real loopback GitHub-shaped HTTP endpoint reading those refs. Dropped response after creating one draft; fresh publisher process recovers exact PR. Changed approval, stale ref, changed original Input and decline: zero POST. Mutated observed head: Unknown. Lost response without creation: Unknown and republish refused. Normal 201 also checked. Three POSTs across distinct authorized keys produced two fixture drafts, zero duplicates; four provider requests total. Passed twice in guest before shared reader fix and again after fix. No live GitHub credentials/API tested or actual external branch/PR created. Real live connector, external head preparation/publication, deployment still open.

### 6.3 Hard worker loss and shared Process live-output fix

`test_hosted_task.py --owner-loss` reuses original pinned checkout and actual failing check. Background repair child writes exact one source line and unique stdout/marker, blocks on FIFO and ignores HUP/TERM. Fixture waits for real live pidfd and absolute-offset stdout page, journals original running jobs_get (including log), holds next provider attempt, SIGKILLs only original owner, proves observed descendant retired. Reopen same Store/Session/Agent via **new private socket**; crashed socket pathname guard deliberately refuses existing path. No unlink/lock removal workaround. Original Input state interrupted, original failed Turn needs reconciliation, exact journaled failed test, Bash handoff and last running receipt recovered. Typed Turn status interrupted/provider_dispatch_unknown true; old finite Job unavailable/permission denied, no fabricated terminal receipt or unjournaled output. Visible repair & Git Review inspectable, not successful completed task. New prompt under fresh key fenced, actual publisher witness gate refuses. Four fixture calls, one repair marker, one failed check, no passing retest or replay. Original repo and sibling unchanged. `BrowserOwner` fixture gains optional on_start callback/socket_path; reuses existing descendant helper `test_sandbox_bash.py::live_descendant`.

Root cause found during first failed guest: `crates/aw-process/src/lib.rs::Reader::start` appended short chunks to in-memory capture but buffered retained sink until 64 KiB or EOF. Quiet long-running Jobs' small output inaccessible. Fixed shared reader: retain existing 16 KiB read/64 KiB batch/bounded 4 queue/one blocking writer, flush nonempty partial batch after first-byte 20 ms deadline (subject to scheduling/backpressure) or existing threshold. Deadline not reset for every read, no periodic timer while empty; EOF/stop flush and failure accounting unchanged. New focused duplex regression checks two short chunks before EOF, then complete accounting. No new writer or dependencies; high-volume batching preserved. Tests initially lacked AW_BASH; rerun with installed path passed all 15 aw-process library tests; 29 adapter Process tests (multi-megabyte totals, bounded sink, stop/reap/settlement), strict affected Process/CLI Clippy, full/reduced builds. Actual guest owner-loss pass after reader fix and fresh socket; settled draft regression passed afterward. This is owner process death with surviving disk/guest, not power loss of entire hosted machine or arbitrary remote worker-loss storage replication. Unjournaled/copied output isn't guaranteed. Do not claim full durable finite stream retention.

### 6.4 Explicit unstarted direct text recovery (last coding cut before pause)

**Important:** This closes only accepted, proven unstarted, original saved plain-text native Input recovery. Required-question continuation is still next. Original Store semantics retire accepted unstarted Input and mark web receipt interrupted; old immutable Actor admission cannot be revived. Recovery uses one separate fresh deterministic admission with same logical browser receipt/key, exact original fingerprint and Turn anchor. Original request text is retained by caller, not stored as a new plaintext ledger. `Command::ResumePrompt { original, expected_revision }` / `prompt-resume` capability in private Linux native owner; fresh transport instance and current idle view revision distinct from original fingerprint revision. No ordinary Prompt replay wakes interrupted work. Reuse `--attach-command`, no separate endpoint or owner. Accepted/settled repeat is receipt observation. Explicit recovery after a second interrupted admission refused.

Source details:
- `crates/aw-store/src/types.rs`: `WebInputRequest::resume_input_id`, deterministic `wi_resume_<original digest>`, old `wi_<digest>` immutable.
- `crates/aw-store/src/actor_admission.rs`: WebSubmission resume mode; `prepare_web_resume_text` routes existing `prepare_input_bound` under writer, future pause, original private-audience, branch and CAS guards. Recovery distinguishes prior Accepted retired during exclusive owner loss (WEB_OWNER_LOST_BEFORE_DISPATCH note) from Prepared-only, withdrawn/graceful or dispatching/uncertain. Original rejected fact, matching original receipt, no native Run or Turn, current process not original, exact branch/head/revision/writer epoch/next Turn/payload hash/priority, original provider identity with only grant_revision permitted to refresh. No legacy unproven, media/schema or transferred context. Existing receipt updated accepted with current Process incarnation in same transaction as new Prepared fact. Subsequent actual Runtime acceptance and dispatch use existing transition and journal. New attempt ID cannot repeat after another loss.
- `crates/aw-store/src/journal.rs`: receipt projection accepts exact original or resumed ID by actor/session/branch/run, retirement takes original request and distinguishes loss vs settlement. Store schema stays 77. `coordination.rs` extends original real Store regression, rejects wrong identity/hash, second restart and retry, preserves normal next explicit admission. No new table.
- `src/actor_owner.rs`: shared submit_web_input uses caller-selected deterministic original vs resume key; `resume_web_text` through same immediate Actor message, verified provider/Agent binding and current writer fence. Original `run_web_input` driver remains. `src/web/prompt_input.rs` selects resume only for eligible bound owner; no direct fallback. `src/web.rs` separates `submit_prompt` and internal `resume_revision`, normal fingerprint unchanged; fresh revision check, exact saved target, no context transfer, no owned_sessions_only participant profile, no schema/media/retry/unsaved. `src/web/native.rs` dispatch/capability, current transport validated, native regression. `src/web/team/multiplayer.rs` constructor initializes resume None.
- `crates/aw-client/src/protocol.rs` typed command and validation; `lib.rs` capability negotiation. After explicit resume, observe same original input with **new** current instance, keep original inner revision. Receipt keeps original run_id/revision, input_id projects fresh admission, exact final Turn linked. `Client::observe_prompt` passes actual framed Unix socket test. No automatic restart on owner open.

**Executed:** real on-disk exclusive Store reopen; initial accepted Actor Input dropped with no provider dispatch, fresh actual framed Unix SDK connection resumed original text. Changed text/stale current view refused; replay returns same receipt; original rejected and one fresh settled admission, exactly one provider request and one completed Turn; cold reopen matches final. Store test refuses changed provider/payload and second interruption replay. 56 aw-client tests + 3 doctests, 14 native web tests, 50 Actor-owner tests, two focused real Store/socket recovery regressions. Full stock CLI built; native steering, required-question answer (live owner), and queued follow-up cold-resume Python fixtures passed. Strict affected Clippy and reduced web/client checked; reduced build emits feature-cut dead-code warnings (16 lib, two bin at last invocation). No SIGKILL-before-dispatch stock executable race fixture, no browser/IDE resume action, no durable reconstruction without original retained text, media/schema and unanswered required-question continuations remain open. Do not reclassify an uncertain native Run as unstarted to meet parity.

### 6.5 Owner reprioritization and shared-plan closeout (documentation-only after publication)

After the Codex/Pi progress review, the owner explicitly changed the order:
Toolset builder → shared runtime → Workspace views → DL-200 → remaining
programmable harness. This supersedes every old daily-coding next-work note,
without discarding its design or qualified work. Original shared prerequisites
may proceed under their own owners; do not implement HP-6 twice.

The exact qualification and decision trail is in the
[Toolset TODO closeout](../plans/ai-native-toolset-builder-2026-11-15/TODO.md#scoped-implementation-closeout--2026-12-10),
[shared runtime TODO closeout](../plans/017-shared-runtime-convergence-2026-11-18/TODO.md#scoped-sharedlinux-closeout--2026-12-10)
and §10.1. The two Toolset entries were satisfied by original Job/grep,
shared manager/adapter and cross-product B6/P6 adoption, not a new tool
factory. Original delivery/ACK/lease/unknown/wait semantics stay with the
shared Job owners. AW default receipt timestamp/checkpoint is disabled.
Current dotlink opts into Process/Batch/Jobs timestamps (not Filesystem),
preserves replay time/payload and owns its capped transport instructions
(35-minute horizon, 10-minute handback, 25-minute checkpoint / 1500s cap).
Do not restore older 30-minute guidance or duplicate the timestamp sidecar.

AW `abf9d71` and dotlink `85ceccc1088e201c98c994a46a68834440eeab32`
at existing AW dependency pin `20a63a4d4547cc20b2a154787823125b82f5e385`.
Fresh AW 358 shared tools + 363 adapter + 12 MCP-protocol tests, four
exact pinned dotlink consumer tests, affected strict Clippy and minimal
shared-tool build passed. Toolset all 36 checked. Shared runtime's last
Linux-specific gate ran the stock rebuilt dotlink stdio MCP server in
Linux 7.3.7 KVM, UID/GID 1000, root-managed Bubblewrap 0.12.0 PATH
selector, no external NIC or host mounts. Actual Bash one permitted
write, read-only/denied siblings enforced, known-live parent loopback
unreachable, typed completion and timestamp metadata, normal shutdown.
Preserve `tree=unknown` (not general descendant containment proof).
14 Unix platform + 15 Process + 20 terminal tests and affected strict
Clippy passed. 128/135 checked, 128/128 within nondeferred scope. Four
native Windows/macOS rows deferred by owner, three generic mount/config-v13
rows frozen. No repin or production code change in these two closeouts.
Root queue formal closure stays coordinator-owned. Earlier broad checkboxes
are not independent implementation projects.

### 6.6 Workspace design lineage and original protected-read fix (unpublished)

**Original design:** [Workspace views README](../plans/workspace-views/README.md)
starts with one active Conversation/Agent and independent read-only
AgentViews, scoped Files/Git, immutable Review, stable view/tab identity,
one-level bounded containers and async exact-target/generation fencing.
View opening does not mint a SessionHandle, activate a branch, enter an
effect queue or grant access. Source/Store/Session/branch/PTY IDs are
authority-bound facts, never display names or pane positions. A saved
descriptor is a request for reauthorization, not a grant. Local drafts,
caret, focus, scroll/find, original Agent and PTY custody are independent
of viewed target. On loss of access, invalidate cached content and derived
selection/find state, not just the view title. Preserve the prior detailed
[November 14 historical handoff](../archive/2026-q4/notes/WORKSPACE-VIEWS-UX-COMPREHENSIVE-HANDOFF-2026-11-14.md),
[delegated browser authority](../plans/workspace-views/DELEGATED-BROWSER-AUTHORITY.md),
[native PTY custody](../plans/workspace-views/NATIVE-PTY-CUSTODY.md),
[live PTY migration](../plans/workspace-views/LIVE-PTY-MIGRATION.md)
and [adopted-child lifecycle](../plans/workspace-views/ADOPTED-CHILD-LIFECYCLE.md).
Do not follow any historical instruction to inspect the reserved UX subtree.
The companion §8 maps every Workspace specification and its sections.
Earlier signed Linux same-UID original-child adoption/migration is qualified
in its scope; remote/distinct Actor, broker death/reboot and native macOS/
Windows are separate. Read-only delegated Agent/File/Review is not remote
execution authority.

**Trust/projection progression before this turn series:** SQLite v35
`remote_view_grants` already persists exact portable user/device, Domain
policy/security, Machine, peer, Workspace, capability revisions, expiry,
permissions and status. Issue only through actual authenticated
MachineLink + portable-device proof, exact locally hosted Workspace and
explicit target-issued Files/Git grant; a pair alone confers no such right.
No imported replica Domain admin role. Legacy Machine read v1 and protected
narrow v2 are distinct from bounded v3 typed Workspace projection. Reuse
`aw-surfaces::SurfaceHost` for inventory, retained Review and root identity;
net-only does not depend on the concrete surface crate. Reauthorize at
request and before response publication. Private `--web-remote-target`
v1 config is repeatable, bounded 64 KiB, owner-private, absolute device key;
startup validates local peer/Machine/Domain/device before network and
obtains a fresh grant. Binary-private `RemoteWorkspaceTargetRegistry`
stores target admission; browser only sees opaque `rwt_...` descriptor.
Capabilities are Files/Git permission-scoped, no Git writes, terminals or
Sites. Action only typed View, exact target/source/scope; extra route fields
refused. Existing surface worker bound and browser auth checks remain.
See [trust specification §§1–11](../plans/workspace-views/REMOTE-DEVICE-TRUST.md)
for full schema/proof/operation contract, config defaults/bounds and prior
test history.

**Earlier browser design:** compact Workspace breadcrumb Local or opaque
remote ActiveTarget; descriptor discovery passive, explicit selection only.
Late async results generation-fenced. Files/Git follow selected target;
contained previews clear rather than reopen same path on another Machine.
Explicit standalone File/Review pins original target transport and source/
scope, independent of follower switches. Missing target on reconnect clears
followers and reports unavailable, no silent Local fallback. Local Agent/
composer and Review/Build PTY remain Local. Source/controller tests existed
before this series; actual fresh rendered browser acceptance remained open.
Current source `web/src/main.jsx` target request/switch, `workspace-views.js`,
`document-presentation.js`, `document-docking.js`, `terminal-layout.jsx`
and `api.js`; use actual code instead of reviving dated designs.

**Actual reproduced defect:** on signed base `abf9d71`, a fresh disposable
two-durable-AwNode stock workflow paired/trusted both peers, created Domain,
registered remote Machine, performed signed writer failover/handoff and
replica registration, explicitly accepted portable continuity, synchronized
actual device identity, authenticated with private key, and obtained
target-issued grant. Browser opaque target admission succeeded, first
capabilities read HTTP 503. Earlier November trace attributed
ClosedStream/FinishedEarly to route setup; this execution's temporary
type/stream-only diagnostics proved direct route succeeded and the failure
was writing **RemoteViewReadProof** after initial request finished its send
half. Server saw zero-byte EOF reading proof. Diagnostics removed.

**Implementation:** `src/awnet.rs::write_open_frame` reuses bounded frame
encoding without finishing; final `write_frame` calls it then finishes
and awaits existing peer acknowledgement. `src/awnet/services.rs` uses
open frame for protected request and challenge; proof/final response finish.
V3 final response uses existing 4 MiB data-frame bound over complete
serialized envelope, v1/v2 still 16 KiB; handshake/proof small bounded
frames. No schema, wire Machine-read version, signature/transcript, lease,
peer or authority changes. New optional
[stock fixture](../../examples/sdk-client/test_remote_workspace.py)
uses actual public commands/HTTP/QUIC and real Git, no fabricated authority.
Passed protected capabilities, listing/search/exact File including >16 KiB,
Git inventory/open/immutable Review after same-owner reconnect and changed
working bytes, fresh File shows changed content, forged source rejected.
Local Session/identity/Turns/busy and same-name file unchanged. Initially
continuity revoke + immediate target restart timed out; with 13s wait for
12s stale registration, target denied. That was only authority isolation,
not transport solution. 35 AwNet/4 Store tests, strict CLI Clippy and
reduced net build passed. Detailed [§12 record](../plans/workspace-views/REMOTE-DEVICE-TRUST.md#12-protected-read-framing-and-real-two-node-qualification--2026-12-10).

### 6.7 Reusable rendezvous immediate rematch and resident denial (unpublished)

**Defect:** after resident target stopped, unmatched signed UDP registration
could persist; old reusable broker consumed pair on receipt of two
registrations. Requester left rendezvous for a dead endpoint; waiting
for expiry was unacceptable. Fix only route establishment, never replay
an admitted Machine read to conceal failure.

`src/awnet/reachability.rs` adds PendingPeer/PendingRoom and exact
RecentRendezvousMatch semantics. Pending at most two current node
generations; each must echo fresh match challenge bound server-side
to exact signed registration, observed UDP address and both generations.
Replacement invalidates both confirmations; other live peer retained.
Third node cannot replace either pending identity. Expiry removes
only expired side when possible; last confirmed pair per room retained
within existing bounds for exact lost Ready recovery. Client checks
room and recipient nonce/challenge and deadline (including irrelevant
packets). Challenge is untrusted broker route liveness, **not additional
authority**. Existing signature/certificate-pinned QUIC + MachineLink +
Store grant checks still decide effects and disclosure.

**Compatibility decision:** original signed v1 Register unchanged;
optional confirmation field and new Confirm/Ready replies. Updated
client accepts legacy Peer only before confirmation. Legacy one-shot
service unchanged and tested by stock net punch. Old reusable client
cannot complete new reusable protocol; upgrade both ends, no guarantee
for old broker or mixed deployments. No Machine-read version or
durable schema change. Crash after both confirmations or arbitrary
QUIC route loss not generally recoverable; no automatic request replay.

`src/awnet/services.rs`: after protected proof, authorization Denied
(including final revalidation) becomes existing typed v3 RemoteWorkspace
error with no private authority data; client maps 403/read_denied.
Resident loop survives such denial; malformed protocol/config/transport
errors outside this scope remain fail-closed. Async exchange timeout
separate from route establishment, not a hard wall-clock bound for
synchronous Git/filesystem or whole rendezvous/cleanup lifecycle.
Legacy v1/v2 semantics unchanged.

Focused state test
`rendezvous_replaces_retired_generation_before_releasing_pair` explicitly
orders retired B, live A, replacement B; old echo cannot release pair,
both fresh confirms required, exact cached Ready. Real fixture starts
requester before replacement with short scheduling delays (0.35/0.3s),
no 13s expiry wait; same original grant, new source ID, old retained
Review rejected, explicit new-source refresh readable. Actual continuity
revoke then immediate restart returns two typed 403 denials; target stays
alive, no Local fallback. Legacy one-shot stock route also passed. Final
fixture passed twice, 35 AwNet + 4 Store tests, strict CLI Clippy and
reduced net binary check (nine feature-cut warnings). Read exact
[§13 record](../plans/workspace-views/REMOTE-DEVICE-TRUST.md#13-immediate-rematch-and-resident-denial--2026-12-10).
Immediate rematch here covers unmatched retired registration, not
arbitrary loss after release.

### 6.8 Exact persisted remote-view grant management (latest unpublished)

The previous continuity revoke was broader than a single grant. Existing
`revoke_remote_view_grant` was Store-only. New owner CLI uses original
exclusive `IdentityStoreArgs` and current Actor, no new listener:

```sh
aw identity remote-view-grants WORKSPACE_ID --state-dir "$TARGET_STATE"
aw identity remote-view-show GRANT_ID --state-dir "$TARGET_STATE"
aw identity remote-view-revoke GRANT_ID --state-dir "$TARGET_STATE"
```

`crates/aw-store/src/remote_view.rs`: `GRANT_MANAGER` common SQL predicate
for list/show/revoke, active known principal resolved by existing
`user_for_principal`. Grantee or current Domain owner/admin retain
authority. **Deliberate narrower local management extension:** the
accepted continuity source's exact local accepter (already able to
revoke that whole source) can inspect/revoke matching imported-device
grants, via exact domain/user/binding/device/public key and accepted
source, even without imported Domain membership/admin. No role
elevation, authority to issue or read, or broad replica grant. This is
a design choice made for the replica-only operator, not a new user
authorization of a general administration system. Unrelated user
or binding mismatch denied; absent and unauthorized exact IDs same
denial. List exact Workspace, max 128 recent rows, active/unexpired
first; display names not selectors. Persisted active row is **not**
current authorization. Show exact ID including expired/revoked.
`managed_grant` shared with revoke in immediate writer transaction;
status/revision/timestamps only on selected row and existing security
audit `remote_view.grant_revoked` in same transaction. Repeated revoke
conflicts; inspect original row after lost reply. No renewal or grant
replay. Sibling grant unaffected. New issuance still uses explicit
device proof and original target operator authorization.

`src/resources_cli.rs::IdentityCommand` adds RemoteViewGrants,
RemoteViewShow, RemoteViewRevoke through existing owner opening.
**Owner constraint:** target service exclusively owns Store. Separate
CLI while it runs is refused, never delete lock or open trusted direct
concurrently. Current lifecycle intentionally uses stop target,
explicit offline maintenance, restart; requester remains live. No
in-place administration of running target service, and no new browser
management route or credential exposure.

Final two-node workflow: list/show exact issued row via stock target
CLI, refuse display-name selection, assert browser descriptor does not
contain grant/device key/route/user authority; concurrent target
Store opening refuses. Stop serving target only, revoke exact row,
reobserve revision+1/state/timestamp, verify original continuity
source still active. Restart immediately, original requester and
old grant get two exact typed 403/read_denied, target remains alive.
Stop old requester; explicitly start new requester owner and real
device authentication: new distinct grant and opaque target, old
revoked row unchanged, old descriptor refused, new File read succeeds.
This is not live in-place grant management or UI custody. The prior
continuity-revoke fixture success is retained in §13; latest fixture
tests narrower direct grant revocation. Five Store remote-view tests
include nonadmin accepter, unrelated user, mismatched device binding,
sibling grant and repeat conflict. Full stock build, fixture twice
(final with fresh issuance), 35 AwNet tests, strict Store and CLI
Clippy and reduced net binary check (nine feature-cut warnings) passed.
Exact formatting/diff and Python syntax checks passed. See
[§14 executed record](../plans/workspace-views/REMOTE-DEVICE-TRUST.md#14-exact-persisted-grant-management--2026-12-10)
and [CLI contract](CLI.md#exact-persisted-remote-view-grants).
No dependencies, storage schema, new runtime, external service or
real credential/trust change. All three Workspace slices remain
unstaged with the plan refresh. Next §10.2.

## 7. Current actual phase and product parity status

The user requested Codex and Pi parity before this handoff. The owner subsequently paused that product lane; the figures below are retained readiness, not current execution priority. The December 9 comparison used the existing repo reference baselines Codex CLI 0.174.0 and Pi 1.8.0; these are historical comparison versions, not claims about current upstream releases. No live external provider, upstream binary benchmark or production deployment was performed in these checkpoints.

**Count at cut:** HP-10 has 32 checked / 39 total checklist items; Codex-specific portion is 32/35 (91.4%), excluding four broad migration/delivery entries. Previous report at `9f37b92` was 28/31 (90.3%). The four additional checked entries correspond to §6. Counts are equal-weight checklist completion, not estimated time, coverage of every upstream feature or product acceptance. The unresolved required question, live vision and external delivery entries each represent multiple concrete gates. Pi estimate remains ~56% from four scoped-complete workstreams, one partial and three pending out of eight equal-weight workstreams; not a measured effort percentage. The companion records the exact 49 open checklist entries including broad historical rows and 8 test/verification entries. Use current source/TODO if counts change.

| Phase | Scoped current result | Remaining |
|---|---|---|
| M1 HP-1/2/3 | Signed technical exit qualified for supported profiles. | Broad unreconciled historical checklist wording; external/unqualified profiles. Do not overwrite. |
| M2 HP-4 | 35/38 actual checked items; working native/embedded/attached, local MCP, browser and thin IDE; typed Jobs, children, history/Tasks. | Broader auth/transport/profile qualification, lightweight ergonomic clients. |
| M2 HP-5 | 15/18; pinned Context, native strategies, child and application-authored coordination. | Richer context recipes/strategy, State coexistence and selected deeper policy. |
| M2 HP-6 | 0/3 implementation items; ABI 2 executable, ABI 3 contract designed. | Full-duplex process host, ctx calls, atomic reload/drain/poison, TS/JS SDK and real dynamic extension. |
| M3 HP-7 | Contracts/native foundations, 0/3 broader engine items. | Actual comparison/scoring/report, isolated trial state, bounded budgets, honest incomplete usage, cancellation/recovery. |
| M3 HP-8 | 0/3; depends on HP-7. | Bounded edit space, stop/total budget, independent evaluator and evidence-bound promotion with CAS/compatible rollback. |
| M4 HP-9 | Provider baseline and optional contracts; 0/3 richer integration items. | Exact inference revision/continuation, authorized ZeroGravity live composition and factual usage/uncertainty. |
| M4 HP-10 | 32/39; local Codex feature cuts and isolated hosted fixture substantially qualified. | See explicit unchecked entries and external acceptance below. |

### Codex acceptance

- Local daily coding: original read/edit/patch/test, streaming, reconnect, same-Turn steering, queue, live optional/required questions, side conversation, pre-effect approval, strict answers, ordered media, Linux isolation, typed Job control and Git/IDE handoff qualified within recorded profiles. Browser individual feature fixtures pass; combined shipping-browser repair/steer/queue/clarify/dropped approval/recovery scenario still required. `test_web_question.py --required answer/skip` is live owner only; do not count as crash continuation.
- Hosted: operator-provisioned pinned worker, actual fail/repair/retest, original identity/artifact recovery after detach/settled restart, hard owner loss with unknown guard, fixture draft publication and lost-reply recovery complete. Real selected repository connector/credentials/head publication and actual hosted deployment **not done**, no external service or spend authorized. Cross-machine protected browsing separate two-node gate.
- Media: adapter/fixture transport and schema qualified; live vision model must extract an image-only fact, other live media/provider capabilities individually.
- Direct prompt: latest scoped native text recovery complete. Still required: unanswered required-question continuation, remaining supported direct profiles, browser/IDE gesture and retained original data across reload, stock physical before-dispatch test.
- Search/open: loopback MCP fixture passed, actual retrieval/citations/auth selection still needed. Full combined coding case (native Process, schema, clarification, queue etc.), real upstream Codex comparison same task/base/model/budget/safety constraints, measure outcome/interventions/wall time/usage, not fixture/provider synthetic comparison. Other platforms/release independent.

### Pi acceptance

Four substantially qualified native workstreams: core Agent/Sessions/context, local CLI/TUI/SDK, application-authored subagents, local MCP integration. Pi Web/remote interaction partially qualified: local browser, local MCP and tasks/receipts exist; remote authenticated transport, HTTP MCP OAuth, broader negotiated Task profiles and two-node protected workspace read remain. Exact upstream Pi Web/package/interface target needs selection before claiming wire/deployment compatibility. ABI-3, TS/JS author SDK and foreign package/compatibility acceptance remain pending. Pi is not merely renaming native interfaces; qualify a real external extension.

HP-6 sequence per [AUTHORING](../plans/live-programmable-harness-2026-11-28/AUTHORING.md#hp-6--dynamic-process-extensions-and-typescriptjavascript-sdk) and [API protocol §10](../plans/live-programmable-harness-2026-11-28/API_AND_PROTOCOLS.md#10-process-extension-successor-protocol):
1. Implement successor ABI-3 and ABI-2 compatibility adapter in **existing aw-process** owner; full duplex disjoint request IDs, one top-level callback, host-minted scoped invocation.
2. 256 KiB frames, 128 KiB manifests, max 8 cross-extension callback levels/256 nested calls per root deadline. Refuse synchronous same-process re-entry before dispatch. Typed bounded ctx.tools/state/events/settings/models/process/ui ports; no child-supplied authority, ambient host APIs or raw handles.
3. Manifest → existing typed registry staged validation/atomic publication. Exact current grant and selected implementation; dynamic subset only, privileged provider/source hooks and dynamic Compactor excluded. Cancel/poison/exit expire scope and preserve unknown effects/parked continuation; no automatic callback replay.
4. extensions.reload selects configured Extension and expected registry revision/key; no new executable/credentials/grant supplied by caller. Same-name replacement drains all affected Turn/Job/continuation custody, State compatibility, old handle not rebound. TS/JS SDK for schema/registration/framing/errors; plain JS same checks. Package installation outside AW; trusted OS-user code, not sandbox proof. Real process example tool + safe hook + read-only view + typed State, nested ctx, forbidden re-entry, timeout, suspension and reload. Select actual foreign Pi compatibility target only after core contract works. Avoid role-specific plugins in core.

### Other programs and independent gates

- DL-200 R6 sealed. Supported Phase 0B Process and original receipts, Phase 1 Agent+ACL/Input, Phase 2 source-first Events, selected Phase 3 Git/native capture/restore and checkpoint/Vault custody exist. Protected/cross-Project/domain restore, held fences, ancestor-fenced Phase 4 Jobs, remaining registry leaves Phase 5/6, dynamic Process dispatch and Phase 7 compatibility retirement remain under owning checklist. Root queue still uses early Phase 0B headline. Do not promote unrelated work. [DL-200 spec](../plans/dl200-unified-jobs-agent-events-2026-11-20/SPEC.md), [TODO](../plans/dl200-unified-jobs-agent-events-2026-11-20/TODO.md), [shared runtime](../plans/017-shared-runtime-convergence-2026-11-18/TODO.md), [frozen mount plan](../plans/017-sandbox-mount-convergence-2026-11-18/README.md).
- Histate actual production integration after index/copy examples; remote protected Workspace read/reconnect/revocation (two-node), remote/distinct Actor PTY, broker crash/reboot, native macOS/Windows custody and device reauthorization, restored-effect exact-authority/fresh owner and cross-clone coordination; [workspace views](../plans/workspace-views/TODO.md), [restored state](../plans/restored-state-authority/TODO.md).
- Native release: historical five artifacts built, Linux x86_64 probe executed. Linux ARM64, macOS ARM64 and Windows x86_64/ARM64 real release asset execution, version selection, signing/notarization, provider/billing/live security review and explicit publication remain. [BUILD-STATUS](BUILD-STATUS.md), [release](../plans/release-readiness/TODO.md), [embedded](../plans/embedded-platforms/TODO.md). Don't run deployments/paid providers from this handoff.

### Portfolio status beyond the five prioritized plans

Current checkbox counts from named owning TODOs, not effort or release percentages.
Active/icebox/closed queue reconciliation remains with the coordinator; no
new plan activation is implied. The reserved UX subtree is outside this audit.

| Plan | Checked / total | Disposition |
|---|---:|---|
| [Shared Toolset builder](../plans/ai-native-toolset-builder-2026-11-15/TODO.md) | 36/36 | Scoped complete; coordinator closeout remains |
| [Shared runtime convergence](../plans/017-shared-runtime-convergence-2026-11-18/TODO.md) | 128/135 | 128/128 nondeferred; seven deferred, not passed |
| [Workspace views](../plans/workspace-views/TODO.md) | 232/240 | Next; protected reads/rematch/exact grant lifecycle qualified; client custody, broader remote views and PTY/partition remain |
| [DL-200 R6](../plans/dl200-unified-jobs-agent-events-2026-11-20/TODO.md) | 37/43 | Following priority; Phase 3, 4, 5–6, 7 plus overlapping verification |
| [Live programmable harness](../plans/live-programmable-harness-2026-11-28/TODO.md) | 578/627 | Paused except original shared prerequisites |
| [Native tool output/grep](../plans/ai-native-tool-output-grep-2026-11-15/TODO.md) | 31/31 | All checked; formal coordinator reconciliation |
| [Dotlink tool port](../plans/dotlink-tool-port/TODO.md) | 219/269 | Shared core cutover; older media/platform/sandbox gates need reconciliation |
| [Pre-0.17 convergence](../plans/pre-017-shared-convergence-2026-11-18/TODO.md) | 39/65 | Historical checkpoint; reconcile superseded work, do not reimplement |
| [Release readiness](../plans/release-readiness/TODO.md) | 55/65 | Native platform execution, version approval, signing/notarization, live provider/billing and independent security |
| [Generic Sandbox mounts/config-v13](../plans/017-sandbox-mount-convergence-2026-11-18/TODO.md) | 0/33 | Frozen; separate explicit promotion only |
| [Embedded platforms](../plans/embedded-platforms/TODO.md) | 2/7 | Parked; portable foundation exists, hardware gates open |
| [Restored-state authority](../plans/restored-state-authority/TODO.md) | 2/13 | Parked; exact fresh cross-clone activation/reconciliation |

Historical records: accepted checkpoint `47ee8a0`, handoff process, earlier
UX convergence and 0.17 stop provenance are formally scoped closed;
the older November 10–11 AI-native Jobs/operations/runtime designs are
predecessors, not parallel live runtimes. See companion original catalog
and the earlier roadmap synthesis. Exact open rows for the four
prioritized/paused plans and the deferred runtime gates are indexed in
the companion. No 100% whole-product or upstream compatibility claim.

## 8. Exact committed work and commit grouping

The earlier published base is `abf9d718a22fec7b7cbc8429593da6c46ec64990`. The latest four signed source/fixture groups are:

| Logical unit | Signed commit |
|---|---|
| Protected read transport, rematch, exact grant lifecycle, Agent ACL reader and shared router | `9e1c85e300d5d41c2b43397c158b2c2dd570bcc0` |
| Native exact Files, Git/Review and remote Agent documents | `9f51752a055bc31f48084266bbd73117d80fa919` |
| Browser exact source/pins and Agent-only reader, embedded bundle | `56db9cfa473a8fdaa5b86fa94bb26cc20a3be901` |
| Real two-AwNode HTTP/native/browser consumer fixtures | `5627f2a9853c473ae1b2c1149b8de4f673658cc6` |

All four signatures verified against the existing signing identity. The
current documentation/plan reconciliation is the following signed commit.
No Store migration, new dependency, root queue or reserved UX change.
For authoritative current paths use the scoped Git diff from the prior
base to these commits and the final documentation commit. Earlier
unpublished inventory below is retained only as historical provenance.

### Historical early unpublished inventory (superseded)

```text
M  .agents/docs/AW-HISTORY-THROUGH-2026-12-10.md
M  .agents/docs/AW-LIVE-HARNESS-FULL-COMPREHENSIVE-HANDOFF-2026-12-10.md
M  .agents/docs/AW-LIVE-HARNESS-NEXT-AGENT-2026-12-10.md
M  .agents/docs/AWNET.md
M  .agents/docs/CLI.md
M  .agents/docs/CURRENT_HANDOFF.md
M  .agents/plans/017-shared-runtime-convergence-2026-11-18/README.md
M  .agents/plans/017-shared-runtime-convergence-2026-11-18/TODO.md
M  .agents/plans/ai-native-toolset-builder-2026-11-15/README.md
M  .agents/plans/ai-native-toolset-builder-2026-11-15/TODO.md
M  .agents/plans/dl200-unified-jobs-agent-events-2026-11-20/README.md
M  .agents/plans/dl200-unified-jobs-agent-events-2026-11-20/TODO.md
M  .agents/plans/live-programmable-harness-2026-11-28/CODEX_PARITY.md
M  .agents/plans/live-programmable-harness-2026-11-28/README.md
M  .agents/plans/live-programmable-harness-2026-11-28/TODO.md
M  .agents/plans/workspace-views/NEXT-AGENT.md
M  .agents/plans/workspace-views/README.md
M  .agents/plans/workspace-views/REMOTE-DEVICE-TRUST.md
M  .agents/plans/workspace-views/TODO.md
M  crates/aw-store/src/remote_view.rs
M  examples/sdk-client/README.md
M  src/awnet.rs
M  src/awnet/reachability.rs
M  src/awnet/services.rs
M  src/resources_cli.rs
?? examples/sdk-client/test_remote_workspace.py
```

When explicitly authorized to commit: logical documentation closeout/
priority reconciliation, shared network framing and reusable rematch/
denial, exact persisted grant management, dependent fixture and final
handoff. Group shared overlapping paths as needed; do not split by
destructively reverting the working tree. Verify expected-parent
and signatures, inspect only owned paths; queue coordinator owns
formal closeout. Earlier publication grouping below is historical.

At the original handoff cut, 23 tracked files were modified and three new examples were untracked. On 10 December the user authorized commit and push; all those implementation paths have been captured in the four signed commits below, with shared plan/example documentation and takeover records in the following documentation commit. Confirm live HEAD and remote; do not enumerate reserved staging.

| Logical unit | Paths |
|---|---|
| Pinned checkout bootstrap — `63ad532` | `crates/aw-git/src/source_driver.rs`, `crates/aw-git/src/source_driver/tree.rs`, `crates/aw-git/tests/repository.rs`, `src/bash_sandbox.rs`, `.agents/docs/CLI.md` |
| Hosted/publication and worker-loss consumer — `4fbdbe7` | `examples/sdk-client/test_hosted_task.py` (new), `examples/sdk-client/publish_draft.py` (new), `examples/sdk-client/test_draft_pr.py` (new), `examples/sdk-client/test_web_steer.py` (BrowserOwner helper) |
| Shared output flush — `c4fc33b` | `crates/aw-process/src/lib.rs` |
| Unstarted Input recovery — `d8a4cde` | `crates/aw-store/src/actor_admission.rs`, `coordination.rs`, `journal.rs`, `types.rs` (same directory), `crates/aw-client/src/lib.rs`, `protocol.rs`, `src/actor_owner.rs`, `src/web.rs`, `src/web/native.rs`, `src/web/prompt_input.rs`, `src/web/team/multiplayer.rs` |
| Shared docs and checklist | `.agents/docs/LOCAL-PROTOCOL.md` and `crates/aw-client/README.md` are in `d8a4cde`; `examples/sdk-client/README.md`, `.agents/plans/live-programmable-harness-2026-11-28/CODEX_PARITY.md`, `TODO.md` |
| Current handoff | This file, history companion, CURRENT_HANDOFF pointer, plan README current-reading pointer and copy-ready next-agent prompt. |

The source groups were committed separately in the order pinned checkout, shared Process flush, hosted/publication examples, native Input recovery. All four signatures verified; shared docs/checklists are reconciled in the following documentation commit. Do not claim current code exists on remote until after separate authorized push. Signed Git history: use configured signing key, expected-parent atomic update, exact owned pathspec and temporary index if needed; verify actual signature(s), compare remote ref and local hash, no force. The previous commit workflow used a temporary index read-tree parent + exact add -A + signed commit-tree + verify-commit with temporary allowed signers, then expected-parent update-ref preserving other staging. This is a recorded workflow, not instruction to commit now. Do not inspect or alter other agents' opaque index entries.

## 9. Validation and operational reproducibility

Use L5 connector tools, not sandbox paths guessed from remote filenames. Tool discovery is via available dotlink---l5 bash/job tools. Long builds use background:true and the returned exact job handle; poll status/tail or output; never rerun an ongoing command. This is synchronous qualification during the agent turn, not a promise to deliver later. Keep bounded output and record actual result, not every transient log. Existing docs contain exact historical commands. Latest executed targets:

```sh
export AW_BASH="$(readlink -f "$(command -v bash)")"
export AW_GIT="$(readlink -f "$(command -v git)")"
export PYTHONDONTWRITEBYTECODE=1
scripts/aw-cargo check --locked --offline -j 4 -p aw-cli --bin aw
scripts/aw-cargo test --locked --offline -j 4 -p aw-git --features source-driver --test repository
scripts/aw-cargo test --locked --offline -j 4 -p aw-process --lib
scripts/aw-cargo test --locked --offline -j 4 -p aw-tools-adapter --lib process::tests
scripts/aw-cargo test --locked --offline -j 4 -p aw-store --lib web_input_reopens_interrupted_before_dispatch_then_binds_the_exact_selected_turn
scripts/aw-cargo test --locked --offline -j 4 -p aw-cli --lib resume_original_unstarted_text_after_owner_reopen
scripts/aw-cargo test --locked --offline -j 4 -p aw-client
scripts/aw-cargo test --locked --offline -j 4 -p aw-cli --lib web::native::tests
scripts/aw-cargo test --locked --offline -j 4 -p aw-cli --lib actor_owner::tests
scripts/aw-cargo clippy --locked --offline -j 4 -p aw-store -p aw-client -p aw-cli --lib --bin aw -- -D warnings
scripts/aw-cargo clippy --locked --offline -j 4 -p aw-process --all-targets -- -D warnings
scripts/aw-cargo build --locked --offline -j 4 -p aw-cli --bin aw
scripts/aw-cargo check --locked --offline -j 4 -p aw-cli --no-default-features --features web,client --bin aw
python3 examples/sdk-client/test_web_steer.py --aw target/debug/aw --native
python3 examples/sdk-client/test_web_question.py --aw target/debug/aw --native --required answer
python3 examples/sdk-client/test_web_followup.py --aw target/debug/aw --native --restart
```

All named groups passed at their own checkpoint; not a full workspace rerun after all current edits. Latest counts: Git repository 35 (first hosted); Process 15, adapter Process 29 (worker-loss); native client 56 + 3 doc tests, native web 14, Actor-owner 50 and focused Store regression (latest resume). Full CLI build/reduced web-client check and strict affected Clippy passed; reduced feature cuts emit existing dead-code warnings. Earlier full frontend 203 and broader Rust web tests with preexisting sidebar-width excluded, not rerun now. Use rustfmt edition 2021 with skip_children=true on specific changed Rust files, Python AST syntax and node --check where relevant, git diff --check exact owned paths. Do not label a static check a runtime pass.

Optional physical Linux guest:
- Read [TOOLS.md local shell containment](TOOLS.md#local-shell-containment) and [CLI.md](CLI.md#run-bash-in-a-linux-sandbox) for supported profile. Outer connector may not grant namespaces/mounts; do not weaken policy. Earlier temporary guest runner was removed, not a retained source file. Use installed Linux 7.3.7 kernel, QEMU KVM, Bubblewrap 0.12.0; check availability rather than assuming Nix hash. Disposable initramfs containing only fixture source copies, stock stripped test executable, installed Python/Git/Bash/Bubblewrap and loader/library closure from nix-store -qR; no real state/secrets or host mount. KVM -cpu host, 2 vCPU/3072 MiB, -nic none, -nodefaults, serial stdio/no-reboot. Init mounts guest proc/sys/devtmpfs, sets loopback UP only, creates private unprivileged worker UID/GID 1000, /tmp mode1777; run fixture as worker, then power down. Guest paths must be searchable by worker; connector Bash overlay had owner-only mode and required guest-only copy chmod 0555, never change host permissions. Verify exit marker and no leftover process; remove only self-created temporary runner/archive. Earlier runs passed this setup. No public network, daemon, deploy or external spend.
- Set AW_TEST_BWRAP to native launcher, AW_TEST_BASH to exact in-guest Bash, AW_TEST_RUNTIME_DIRS to colon-separated Bash runtime closure directories (read-only). Explicit AW_GIT and AW_BASH for fixture. For pinned worker `python3 examples/sdk-client/test_hosted_task.py --aw /fixture/aw`, `--admission-only` (outer host allowed), `--owner-loss`, `test_draft_pr.py --aw /fixture/aw`. Existing `test_sandbox_bash.py` for memory-only, web owner, descendant cancel/owner-loss and approvals; read its flags. Fixture provider loopback; no real token.
- Actual desktop tests used VS Code 1.149.0 executable (then installed at `/nix/store/1fadismpy7pb2bl9ijis3hiqbchycka0-vscode-1.149.0/lib/vscode/code`). Verify installed path; existing `vscode_host.py` uses private Xvfb/profile, temporary fontconfig and loopback debugging. Test-only `--vscode-arg=--no-sandbox --vscode-arg=--disable-dev-shm-usage`, not a production setting. `test_editor_selection.py`, `test_web_steer.py`, `test_web_followup.py`, `test_web_question.py --required answer|skip`, `test_web_approval.py`, `test_owner_copy.py` accept optional `--vscode PATH`; maintenance fixture uses AW_TEST_VSCODE for actual reviewed handoff. See [SDK examples](../../examples/sdk-client/README.md) and [IDE README](../../examples/vscode/README.md). These are optional integration tests, not routine expensive gates. Reuse fixture rather than another infrastructure stack.
- For Nix follow AGENTS.md: never builtins.getFlake path:/abs etc copying huge dirty tree; use git+file:// or flake self; use plain Cargo with checkout-private build state; no target symlink to store. No host upgrades/auth or destructive cleanup as an implicit build fix.

### Latest Workspace and shared closeout reproduction

These are previously executed commands, not a fresh code-test run during
the documentation refresh. The final fixture requires installed stock
full CLI, local private temporary roots, Git and loopback QUIC; no provider.
Use the shared cargo cache and exact running job handle, not repeated builds.
```sh
export AW_BASH="$(readlink -f "$(command -v bash)")"
export AW_GIT="$(readlink -f "$(command -v git)")"
export PYTHONDONTWRITEBYTECODE=1
scripts/aw-cargo test --locked --offline -j 4 -p aw-store --lib remote_view::tests
scripts/aw-cargo test --locked --offline -j 4 -p aw-cli --bin aw awnet::
scripts/aw-cargo build --locked --offline -j 4 -p aw-cli --bin aw
python3 examples/sdk-client/test_remote_workspace.py --aw target/debug/aw
scripts/aw-cargo clippy --locked --offline -j 4 -p aw-store --lib -- -D warnings
scripts/aw-cargo clippy --locked --offline -j 4 -p aw-cli --bin aw -- -D warnings
scripts/aw-cargo check --locked --offline -j 4 -p aw-cli --no-default-features --features net --bin aw
```
For shared closeout commands/results, read §10.1 and its linked exact
Toolset/runtime TODO records, not earlier version pin assumptions. Real
browser testing should reuse existing shipping frontend build and native
terminal fixtures after reading live instructions, with isolated profile/
temporary state, no public deployment. Do not assert a browser acceptance
from the HTTP-only fixture. Avoid adding routine broad suites just to
raise percentages. Current latest source tests passed five Store, 35
AwNet, full build, two stock fixture runs, strict Store/CLI Clippy,
reduced net binary (nine feature-cut warnings). Relevant groups only,
not whole workspace or all-platform validation.

## 10. Current implementation order — workspace views first

Owner decision, 10 December 2026: finish the shared Toolset builder, then the
shared runtime convergence (defer native Windows/macOS), then Workspace views
and DL-200 as the higher-priority foundation work. Resume the remaining live
programmable harness after those. This supersedes the old daily-coding priority;
it does not remove any implementation, acceptance gate or prior decision.

| Order | Plan | Current progress | Disposition |
|---|---|---:|---|
| 1 | [Shared Toolset builder](../plans/ai-native-toolset-builder-2026-11-15/TODO.md) | 36/36 | Scoped complete; formal queue closeout pending coordinator |
| 2 | [Shared runtime convergence](../plans/017-shared-runtime-convergence-2026-11-18/TODO.md) | 128/128 nondeferred; 128/135 total | Scoped Linux/shared complete; seven deferred, not passed |
| 3 | [Workspace views](../plans/workspace-views/TODO.md) | 232/240 | **Next** |
| 4 | [DL-200](../plans/dl200-unified-jobs-agent-events-2026-11-20/TODO.md) | 37/43 | Next after Workspace views |
| 5 | [Live programmable harness](../plans/live-programmable-harness-2026-11-28/TODO.md) | 578/627 | Paused except shared prerequisites in original owners |

Ratios count recorded entries, not effort or whole-product acceptance. Codex
remains 32/35 scoped implementation items (91.4%); Pi is the prior approximate
56% workstream readiness estimate. These are not new comparative benchmarks.
The root plan queue retains historical statuses until coordinator reconciliation.
Do not invent a second planning authority or touch the reserved UX subtree.

### 10.1 Completed Toolset and shared-runtime closeouts

Read the [Toolset closeout](../plans/ai-native-toolset-builder-2026-11-15/TODO.md#scoped-implementation-closeout--2026-12-10)
and [shared/Linux closeout](../plans/017-shared-runtime-convergence-2026-11-18/TODO.md#scoped-sharedlinux-closeout--2026-12-10)
for the executed commands and exact scope. Both are documentation-only
reconciliations of later implemented and freshly qualified behavior, not new
production changes. AW source `abf9d71`; dotlink `85ceccc1088e201c98c994a46a68834440eeab32`
consumes existing AW pin `20a63a4d4547cc20b2a154787823125b82f5e385`.
No repin, source/config/trust changes, deployment or push in this round.

- Toolset's two historical open entries: shared delivery proof/leases, unknown
  Graph semantics, event-driven waits and typed receipt/MCP metadata already
  exist in original Job/grep and shared-runtime owners. AW keeps the default
  timestamp/checkpoint disabled. Dotlink selects Process/Batch/Jobs timestamps,
  excludes Filesystem, preserves exact payload/replay metadata and supplies its
  own capped transport guidance: 35-minute horizon, 10-minute reserve,
  checkpoint at 25 minutes / 1500-second command cap. The old 30-minute or
  disabled dotlink decision is historical; do not reinstate it.
  AW shared/adapter/protocol tests 358/363/12, four pinned dotlink consumer
  tests, strict affected Clippy and minimal shared build passed. 36/36 checked.
- Shared runtime P1–P9 already qualified in recorded scopes. Remaining
  Linux trusted-selector smoke executed using actual stock dotlink stdio
  in a disposable Linux 7.3.7 KVM guest, UID/GID 1000, Bubblewrap 0.12.0,
  root-managed final PATH selector and no host mounts/network device.
  Actual Bash produced one authorized write and completion marker, denied
  read/write cases were enforced, live parent loopback was inaccessible
  inside sandbox, typed receipt metadata exact; normal server/guest exit.
  Preserve factual `tree=unknown`; no arbitrary descendant membership
  certification. Unix/Process/terminal tests 14/15/20 passed with affected
  strict Clippy. 128/135 total; all nondeferred entries checked.
- Seven remaining shared-runtime rows are four overlapping native Windows/
  macOS qualification entries and three generic Sandbox/config-v13 scope
  entries. Native platform qualification is deferred by explicit owner
  decision; release gates remain pending, not passed. Generic mounts remain
  frozen until separate promotion. No schema/config migration authorized.

### 10.2 Next implementation — Workspace views

**Current checkpoint:** protected reads, immediate serving-owner rematch,
bounded resident denial and exact persisted grant lifecycle all qualified
within the stock two-AwNode fixture. Read §§6.6–6.8 and
[Workspace trust §§12–14](../plans/workspace-views/REMOTE-DEVICE-TRUST.md#12-protected-read-framing-and-real-two-node-qualification--2026-12-10)
and the [live TODO](../plans/workspace-views/TODO.md). 232/240 remains the
honest original broad checklist, not missing eight independent pieces
of code. Do not repeat the already fixed framing, registration expiry
workaround or exact CLI grant lifecycle. Grant revoke is against live
requester with target maintenance/restart, not uninterrupted target
administration. New reusable confirmation protocol needs updated peers.
Full product/client and PTY custody remain.

**Later same-day checkpoint:** [Workspace trust §15](../plans/workspace-views/REMOTE-DEVICE-TRUST.md#15-shipping-renderer-target-selection--2026-12-10)
supersedes the browser portion of the next slice below. Actual shipping
Chrome target selection, independently pinned File/Review, stale reply,
source replacement, exact grant revocation and local Session/draft/
selection/live PTY custody passed using the real two-AwNode fixture.
Preserve committed Solid batching, rebuilt app.js, same-room route
guard and optional renderer fixture. [Workspace trust §16](../plans/workspace-views/REMOTE-DEVICE-TRUST.md#16-native-remote-files-selection--2026-12-10)
qualifies the shared owner-admitted native Files reader, actual native
palette selection, independent Local File, original Session/draft/caret/
live shell and exact grant revocation. Preserve its committed CLI,
shared router contract, native Files adapter and optional native fixture.
[Workspace trust §17](../plans/workspace-views/REMOTE-DEVICE-TRUST.md#17-native-remote-git-and-immutable-review--2026-12-10)
qualifies native Git Changes/Worktrees/Branches, pinned immutable
Review, exact read-only refusal and scoped revocation while the same
Local Agent/PTY stays live. Preserve the shared native reader/catalog
and distinct Local repository versus remote display-only Review binding.
[§18 protected Agent/member reader](../plans/workspace-views/REMOTE-DEVICE-TRUST.md#18-protected-remote-agentmember-reader--2026-12-10)
qualifies distinct Agents permission, exact current branch ACL and
member withdrawal, and actual two-node HTTP committed history after
writer handoff and scoped revocation. [§19 native/browser Agent documents](../plans/workspace-views/REMOTE-DEVICE-TRUST.md#19-nativebrowser-pinned-remote-agent-documents--2026-12-10)
qualifies actual native/browser pinned Agent history, source replacement,
scoped denial and Local composer/caret/PTy custody. Next offline/stale/expiry,
post-ACK partition and remaining PTY gates. See §15 for
the intermittent parallel AwNet test failure and successful serial rerun.

**Original read order for the active work:** Workspace README and TODO;
REMOTE-DEVICE-TRUST all sections; BROWSER-WORKSPACE; delegated browser
authority, live/native/adopted PTY custody specs; relevant current source
and existing fixture. The companion §8 contains exact section ranges.
Historical Nov14/15 handoffs describe initial designs, not current source
or permission to inspect the reserved UX subtree. Keep existing
frontend product authority and visuals with their owner. Reuse exact
current behavior; no new design-system work here.

#### 10.2.1 Historical shipping client custody qualification (executed; see §§15–19)

1. Revalidate source and current UI entrypoint. Read
   `web/src/main.jsx` actual target selection and opaque action adapter,
   `workspace-views.js`, `document-presentation.js`,
   `document-docking.js`, `terminal-layout.jsx`, `api.js`;
   `src/web/workspace.rs`, `src/awnet/remote_workspace_registry.rs`,
   `remote_workspace_target.rs`, `remote_workspace_surface.rs` and
   existing SurfaceHost/Store readers. Inspect current native TUI and
   terminal source only within owned scope. `tests/web_workspace.test.mjs`,
   `tests/web_secondary_browser.test.mjs` and existing docking/PTY
   acceptance fixtures are prior useful sources. The actual current
   shipping path is Solid; don't assume old standalone JS or old
   snapshots are the only live client. Use the existing frontend Vite
   and private browser fixture tooling; read `web/package.json` and
   current test entrypoints. Avoid reserved UX plan or visual redesign.
2. Extend/reuse `examples/sdk-client/test_remote_workspace.py` so the
   already qualified two-AwNode authority setup can drive an actual
   rendered browser, not only an HTTP adapter. Prefer minimal optional
   real browser mode to a second full harness. Start original local
   Agent/Session, local draft with observable selection/caret, and a
   local Review/Build PTY with known live Job/PID/terminal ID using
   existing authorized controls and disposable state. Capture exact
   identity and state, not merely labels or screenshot appearance.
   Where a native client exists for selected scope, exercise its real
   contract separately; do not claim native parity from browser tests.
3. Explicitly select opaque remote descriptor; confirm capability/read
   requests occur only after selection. Local Agent/Session/branch,
   draft text/caret/selection, focus and PTY ID/PID/custody/transcript
   remain unchanged (view selection does not activate or send Input).
   Follow Files/Git loads exact remote root; containing previews don't
   auto-reopen cross-source paths. Break out a File/Review, pin original
   transport/source/scope, then switch Local/remote; old pin stays bound
   to original reader. Test delayed old response against new
   target-generation fence, only actual current permitted state applied.
   Local PTY input/resize/stop remains Local. Never give remote capability
   for terminals/Git writes/Sites or disclose authority/config/key.
4. Same-live-owner reconnect and read preserved pin, then target restart:
   old retained source is stale and must not silently rebind, explicit
   new capabilities/source required. Revoke exact grant during existing
   exclusive target maintenance; original live requester must display
   bounded loss/denial and clear forbidden content/selection/cache as
   required by existing contract; no Local fallback, no local execution
   retarget. Fresh explicit authorization creates a new target, not
   revived old ID. Verify exact local draft/caret and PTY continuity
   throughout. This is a proposed focused acceptance workflow, not
   existing rendered evidence. Do not confuse recent ACK/heartbeat
   with perpetual custody or authorize new remote PTY as part of read-only
   qualification.
5. Run only useful focused frontend/owner tests, actual browser/native
   fixture where available, full affected build/strict Clippy and
   relevant feature cuts. Record real results and limitations in
   Workspace TODO. If shipping UI fix requires another owner's work,
   hand back exact behavior/paths and continue independent local
   contract; do not mutate reserved UX. No fake view or screenshot
   substitute for actual state. If no native environment, leave that
   gate open. No public service, model spend or host trust changes.

#### 10.2.2 Remaining Workspace scope after shipping custody

- Remote Agent/member read-only views: protected backend and actual committed-history documents qualified in §§18–19; retain the following original constraints. Use original exact Store/Session/
  branch identity, peer + device/grant + current membership, separate
  permission family if deliberately selected, and bounded history
  disclosure. Existing Files/Git grant is not a blanket Agent read or
  execution capability. Review the original design and authorization
  constraints before selecting an API or capability. No new storage
  migration authorized. Prefer current immutable reader/owner and
  delegated view mechanisms. No retargeted current Agent/PTY or
  metadata leakage.
- Offline/stale presentation: distinguish transport unavailable, revoked
  or missing authority, and changed source. Preserve independently
  authorized Local and pinned views; don't display revoked content from
  cached snapshots or silently switch to Local. Fresh read must prove
  exact original authority; no automatic effect replay.
- Post-ACK browser crash/network partition: reconcile the original
  bounded custody transaction, exact adopted child/broker identity,
  authority expiry/fencing and honest unknown outcomes. Recent
  ACK/heartbeat is liveness evidence only. Do not use timeout to
  manufacture ownership or duplicate a live PTY. Read all three PTY
  specifications and delegated authority before mutation. Same-UID
  Linux migration already qualified; remote/distinct-Actor and broker
  death/reboot remain actual engineering gates.
- Two actual Windows filesystem/DirectoryIdentity/reparse-point gates
  and remote/native cross-platform PTY remain tracked. The owner
  deferred native Windows/macOS shared-runtime certification, not
  permission to mark these passed. Respect platform availability,
  no host upgrades without authorization. Browser visual/docking gate
  overlaps separate ownership; record separately.
- Optional uninterrupted target grant administration: no requirement
  to introduce another listener merely to close a checklist. If the
  product needs it, use explicit currently authorized operation of
  the exclusive original target owner. Never bypass owner.lock.
- After qualifying selected Workspace scope and recording blocked/
  external gates, continue DL-200 §10.3. Do not leap back to Codex
  question recovery or duplicate shared registry work. Keep remaining
  checklist rows open until exact broader acceptance.

#### 10.2.3 Historical reproduction/acceptance baseline (superseded next instructions)

For full historical provenance, the previous investigation steps are
retained below. Steps 1–3 now have executed read/route/grant evidence
in §§6.6–6.8. They are not current instructions to reimplement.
Step 4's remaining acceptance is expanded above.

Read the [Workspace views design](../plans/workspace-views/README.md),
[owning TODO](../plans/workspace-views/TODO.md),
[remote-device trust contract](../plans/workspace-views/REMOTE-DEVICE-TRUST.md),
[BROWSER-WORKSPACE](BROWSER-WORKSPACE.md) and actual source. Earlier dated
descriptions may mention uncommitted or older source; verify current checkout.
Prior progress 232/240; eight remaining entries, not eight independent projects.

1. Reproduce the production two-durable-AwNode gate with fresh disposable
   state and ordinary public AW commands. Historical run passed pair/trust,
   signed writer handoff, exact replica registration/continuity, device proof,
   v35 grant and opaque `rwt_...` target admission. First
   `/api/workspace/target/capabilities` was HTTP 503. Direct QUIC opened a
   stream, client ClosedStream and server FinishedEarly(0) before RouteHello.
   This is a recorded failure, not a fresh reproduction or established cause.
2. Trace actual original owners: `src/awnet/remote_workspace_registry.rs`,
   `remote_workspace_target.rs`, `services.rs`, `reachability.rs`,
   `src/resources_cli.rs`, `src/main_full.rs` and the relevant web/SurfaceHost
   adapters. Compare previously successful ordinary Machine reads, sequential
   services, grant-then-stop/restart and same-room rendezvous against the
   failing resident web-owner protected route. Fix lifecycle/stream custody at
   its shared boundary; do not replace the transport or weaken authorization.
3. Qualify the full two-node read path: exact target capability discovery,
   Files/search/file, Git inventory/open/retained Review, reconnect/re-read,
   revoke and refused stale/changed identity. Use the shipping client where
   authorized; preserve independent local drafts, Agent/PTY identity and pinned
   standalone source views. Opaque target IDs must not disclose device key,
   grant, peer, route or private source authority. No silent Local fallback,
   auto-retargeting, raw database edits or fabricated identity continuity.
4. Reconcile remaining workspace work: remote Agent/member views, offline/
   stale presentation, post-ACK crash/network-partition semantics, remote and
   distinct-Actor PTY custody, broker death/reboot restoration, native Windows
   directory identity/reparse points and visual browser/docking qualification.
   Same-UID Linux PTY migration is already qualified within its scope. Keep
   native platform/other-owner visual gates distinct; do not mark them passed
   or expand the reserved UX ownership. If a required environment is absent,
   record the blocked gate and continue independent authorized scope.
5. Record the executed result in the owning Workspace TODO. Use small real
   fixtures and affected strict tests; no expensive routine test infrastructure
   or generic new engine. Then proceed to DL-200 within the owner's order.
   Use private disposable/loopback services for qualification only, no public
   deployment, host-policy change, external spend or real credential changes.

### 10.3 Following priority — DL-200 R6

After Workspace views, read the sealed [R6 spec](../plans/dl200-unified-jobs-agent-events-2026-11-20/SPEC.md),
[owning TODO](../plans/dl200-unified-jobs-agent-events-2026-11-20/TODO.md),
[FOUNDATIONS](../plans/live-programmable-harness-2026-11-28/FOUNDATIONS.md)
and actual source. The older root queue Phase-0 headline is historical.
37/43 entries checked. Phase 0/0B, scoped Phase 1 and Phase 2 published.
Reconcile the six remaining rows: four implementation groups and two
overlapping verification gates. Do not redo landed narrow scopes.

- Phase 3: complete selected production source-root admission, multi-source
  Job/Process/Graph/extension dispatch and containment; remaining structural
  binding/baseline mutation, retention and exact recovery/candidate cleanup;
  protected/cross-Project/Domain restore, authority fences and preflight;
  remaining Vault projections/dispatch/broker and host RPCs. Reuse Git
  derivation, reviewed handoff, source-aware owner and local signing custody.
  Unknown effects remain fenced; no arbitrary raw credential exposure.
- Phase 4: broader ancestor-fenced Job traversal, exact membership and current
  disclosure, indexed Agent ownership, scalable DisclosureManifest, Store-local
  high-water cursor/catch-up; reconcile later typed Jobs and fixed-cut
  Turn-timeline work before adding missing coverage. Legacy/imported facts
  cannot be reconstructed by enumerating guessed Turn numbers.
- Phases 5–6: final typed registry leaves and dynamic Process dispatch. Use
  HP-6's ABI-3/scoped ctx and existing Process/registry contracts once, not a
  second runtime for Pi. The user paused the product-facing harness lane, not
  original shared prerequisites needed to finish DL-200.
- Phase 7: remove proven superseded Event/Session/Job compatibility paths only
  after qualification; preserve historical provenance and lightweight feature
  cuts. Group final cross-product checks. Record exact qualified scopes and
  leave external/deferred acceptance open.

Do not treat these remaining rows as permission for unapproved schema
migrations, generic mount promotion, production deployment or release.

### 10.4 Paused coding checkpoint — durable unanswered required question

The following original continuation design remains the next independent
coding milestone **when the live programmable harness resumes**, after
Workspace views and DL-200. Preserve it; do not start it now.

**Goal:** preserve a still-unanswered required `ask_user` continuation across exclusive owner loss, revalidate original authority, and continue the original work only when its continuation is proven safe. Do not count normal tab reload or an interrupted-turn new prompt as same-Turn recovery. Current implementation parks an original foreground tool via process-local `QuestionResponder`/oneshot; owner loss normally finalizes a failed/interrupted Turn and inspection hazard. The direct-text recovery added above explicitly cannot resume that. Need investigate durable TurnMachine/Tool/Hook/provider continuation and existing journal semantics first. No new SQLite schema without authorization. Do not widen generic replay, convert unknown into success, or revive immutable retired facts. This is a design/implementation task, not an already chosen new API or storage contract.

Read, in order for this task:
- [Codex current plan](../plans/live-programmable-harness-2026-11-28/CODEX_PARITY.md#explicit-recovery-of-an-unstarted-direct-text-input), [live protocol](LOCAL-PROTOCOL.md), [retry recovery](LLM-RETRY-RECOVERY.md), [owner](LOCAL-OWNER.md), [foundation lifetime/continuation](../plans/live-programmable-harness-2026-11-28/FOUNDATIONS.md), [API contracts](../plans/live-programmable-harness-2026-11-28/API_AND_PROTOCOLS.md).
- `src/web/composer_input/question.rs` (Responder::new/wait, Waiting, Decision, exact native/browser question inspect/send/skip; question::drive; state projection); `crates/aw-tools-adapter/src/question.rs` (UserQuestion, ask_user); `src/web/composer_input.rs`, `src/web/foreground.rs`, `src/actor_owner.rs::run_web_input`, `src/web.rs::admit_prompt` / existing journal driver. Current question call is bound to original receipt/turn and live ToolBindingAuthority. `web_host_tool_progress` reads original tool record under private scope. `Decision::Waiting` uses oneshot, tracks exact submitted answer digest/revision and resolves on accepted/applied keyed steer. Skip/Stop/expiry terminalize existing wait; don't bypass.
- `crates/aw-store/src/journal.rs` recovery/Turn start/final result and actor_admission.rs, existing durable input/authority/retry/harness binding/continuation operations; `crates/aw-agent-core/src` TurnMachine, provider selection, native tools, effect status and durable journal callbacks. Identify actual recoverable continuation boundary and scope; a provider-private opaque continuation may be gone, never reconstruct private reasoning or silently reroute. Reuse original provider metadata/harness pins and current revalidation. Existing queued follow-up recovery is a distinct pristine pending Input, not an in-flight question. Current historical evidence may support only inspection. Read source rather than assume a generic durable resume exists.
- Existing [required question fixture](../../examples/sdk-client/test_web_question.py), [native/IDE question consumer](../../examples/vscode/composer.cjs), [hosted owner loss fixture](../../examples/sdk-client/test_hosted_task.py), [Store coordination tests](../../crates/aw-store/src/coordination.rs), [native direct recovery test](../../src/web/native.rs).

Proposed next cut / acceptance (verify against live source, not approved new schema):
1. Identify the precise safe pause point after the question proposal and all preceding journal facts. Preserve original Input/Turn/call, required wording/options/dependent step, original authorized provider and harness/tool revision, exact continuation/context, completed independent work and any unresolved effect. Determine whether existing journal/parked owner primitives can hold the needed state. Avoid introducing a second question/continuation runtime or record that can be mistaken for execution authority. A process-local oneshot is not durable proof. Do not assume arbitrary provider continuation survives.
2. Establish explicit fresh-authority answer/skip or continuation operation only for provably recoverable unanswered work. Authorize same Actor, Session/branch/Turn/call, expected anchor/owner and payload/revision; no change of provider, source, account/payer/credential custody or unreviewed tool policy. Rebind only fresh permissions to exact scope. Preserve already-paid attempt and tool receipts. Independent running Processes after owner death may be unknown; block if their state cannot support safe continuation. Unknown/missing effect stays inspection-required.
3. Qualify one deterministic real fixture: question plus independent Process, wait while independent work finishes (or separate unresolved case), hard-kill original private owner before answer, reopen same Store with new private socket, inspect original question and exact receipts, confirm allowed answer once under fresh authority. No duplicate completed tools or previous provider request, no unintended additional Turn/answer application. Explicit skip/decline, revoked grant, stale/different call or branch, uncertain active effect and lost answer response must refuse or recover exact original decision as appropriate. Count factual provider requests and marker writes; avoid bloated test matrix. If same-Turn continuation cannot safely be reconstructed in current contracts, record that boundary and implement the smallest necessary reusable continuation primitive before claiming it. Keep original failed/interrupted Turn immutable when that is the only fact. Do not silently reinterpret old history.
4. Then wire consumer recovery for retained exact text via existing native command (browser/IDE only after authorized equivalent) and required-question operation; preserve independent draft, instance/current revision, explicit consent and lookup after lost reply. For unstarted plain text, consider actual SIGKILL-before-dispatch stock CLI qualification using existing fixture control rather than fragile timing or production-only fault flags. Media/schema and other profiles separately revalidate exact retained bytes/options; no automatic wake.
5. Update owning CODEX_PARITY and TODO only with completed actual scope and exact limits. Run focused real Store/Actor/native/browser fixtures, affected strict Clippy and feature cuts. Stop coherent checkpoint and report limitations. Do not commit/push unless user explicitly requests now.

After this: close live vision/combined coding/local acceptance and real comparison when selected live provider authorized, preserve outstanding external repository/head/deployment gates until user supplies a selected service and authority. Then HP-6 dynamic Process runtime and TS/JS author SDK for Pi; proceed with remaining selected clients, compatibility, HP-7/8/9 per plan. Do not wait on external permission to advance independent local work. Do not mark release or general upstream parity on a fixture.

## 11. Copy-ready starting prompt

Use the [standalone starting prompt](AW-LIVE-HARNESS-NEXT-AGENT-2026-12-10.md), reproduced here for convenience:

```text
Take over p/abird/aw at /home/pvl/spaces/abird/src/aw. Use dotlink---l5 as the ONLY source-authoring connector. Existing main only; A1/X2 execution/testing only when authorized. Preserve all current dirty/untracked work and other agents' staging. No branches/worktrees, reset/clean/stash, commit, push, host/network/credential changes, deployment or spending without separate explicit authorization. Never list/read/write/stage or inspect the reserved .agents/plans/ux/ subtree, including staged entries. Use explicit exclusions in status/diff; root queue belongs to coordinator.

Read in order: AGENTS.md; .agents/plans/README.md; only active Workspace views and DL-200 ownership rows in .agents/plans/TODO.md; .agents/docs/CURRENT_HANDOFF.md; .agents/docs/AW-LIVE-HARNESS-FULL-COMPREHENSIVE-HANDOFF-2026-12-10.md; .agents/docs/AW-HISTORY-THROUGH-2026-12-10.md. Read the current handoff completely, follow the historical catalog and relevant live source/specification ranges. Older handoffs are historical; ignore stale next instructions and any old instruction to inspect reserved UX. The companion has all 923 first-parent commits, all 143 retained original plan records, exact open-work index and Workspace reading map.

Current signed implementation/fixture checkpoint 5627f2a9853c473ae1b2c1149b8de4f673658cc6 or descendant; earlier verified published base abf9d718a22fec7b7cbc8429593da6c46ec64990. The four source/fixture groups in §8 and the following documentation commit capture the previously dirty Workspace and closeout work. Revalidate HEAD, upstream, owned diff and tests; preserve newer work. Actual SQLite schema 77; inherited schema-33 prose stale, no migration authorized.

Owner order: Toolset builder scoped complete 36/36; shared runtime Linux/shared scoped complete 128/128 nondeferred (128/135 overall), native Windows/macOS deferred, generic Sandbox/config-v13 frozen; Workspace views next 232/240; DL-200 follows 37/43; remaining live programmable harness paused 578/627 (Codex 32/35, Pi ~56% workstream estimate). Do not prematurely mark broad or external gates complete or duplicate HP-6/DL-200 registry.

Continue main §10.2 and Workspace REMOTE-DEVICE-TRUST §§12–19. Protected two-node reads/large File/Git/retained Review, exact-source refusal, immediate rematch after unmatched retired registration, bounded resident denial, direct persisted grant list/show/revoke and fresh explicit issuance are qualified. Target maintenance requires exclusive stop/restart; original requester stays live, continuity unchanged, old grant/target never revived. Old reusable clients/brokers are not qualified for new Confirm/Ready; legacy one-shot passed. Actual shipping Chrome selection/pins/stale replies/revocation and original local Agent/draft/selection/live PTY passed in §15; preserve Solid batching, bundle, shared route guard and browser fixture. Actual native independent remote Files scope with original Local File/Session/draft/caret/live PTY and revocation passed in §16; preserve shared aw-surfaces router, native CLI, Files adapter and native fixture. Actual native remote Git Changes/Worktrees/Branches, exact pinned Review and scoped revocation passed in §17; preserve the shared native Reader/Catalog, separate Local repository vs remote Review display ownership, and real native fixture. Protected remote Agent/member reader passed real HTTP after writer handoff in §18; separate Agents permission and current branch ACL, bounded display-only history, exact source/store/session/branch and revocation. Member ACL withdrawal passed at Store boundary. Actual native and browser remote Agent documents passed in §19, including exact pin, source replacement, grant denial, original Local draft/caret and same live PTY. Preserve these clients and fixture. Do not reimplement these cuts or bypass owner.lock. Next offline/stale/expiry, then post-ACK partition and remaining PTY custody; keep platform/other-owner gates explicit. No visual redesign or reserved UX access. Then finish DL-200 §10.3 through original shared source/Sandbox/Vault, traversal/disclosure, registry/dynamic Process and compatibility owners. Wider harness resumes later; required-question continuation preserved §10.4.

Maintain established engineering contract: clean, simple, robust, intuitive, scalable, elegant, composable reusable primitives; maximize shared Rust library reuse and zero-cost abstractions where clean, targeted hot-path performance without maintenance burden. Avoid over-engineered tests/checks/evidence. Application roles and policies outside core. Reuse existing typed owner/SDK/MCP and real fixtures. Use plain Cargo locked/offline with configured AW_BASH/AW_GIT, execute actual focused tests and strict affected checks. Private disposable loopback fixtures only for authorized qualification, no public deployment or host policy changes. Record real results/limits in owning plan and checkpoint at coherent boundary within ~30 minutes. No commit or push without a new explicit user request.
```
