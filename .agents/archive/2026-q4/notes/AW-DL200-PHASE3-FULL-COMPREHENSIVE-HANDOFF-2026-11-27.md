# AW + dotlink / DL-200 R6 — comprehensive Phase-3 continuation handoff (November 27)

**2026-11-27 · L5 · verified implementation tip `3c67319c473ae394ceb3bbbb73b7a649b568e3bd` · Store v60 · Git recovery v4**

Read §§1–7 for current truth and §8 for all 16 subsequent signed
implementation checkpoints since the reconciled November 26 documentation
checkpoint. Every entry preserves its actual parent, tree, changed paths and
original incremental implementation, decision, limitation and validation
record. Appendix A reproduces the entire previous comprehensive handoff
verbatim, including its nested historical appendices, initial architecture
and beginning-to-current design lineage. Appendix B preserves the exact
active TODO at the implementation tip. The original normative plans remain
in their original locations.

This is not a reseal, alternative architecture, Phase-3 completion claim or
proof of unexecuted tests. The sealed SPEC, live source and executed results
govern. Historical "Next", ownership, publication and status prose is
retained for provenance but superseded by the newest signed facts.
Do not repeat completed work or resurrect rejected designs.

## 1. Verified baseline, publication and ownership

| Ref / role | Verified or observed value |
|---|---|
| Latest verified signed AW implementation | `3c67319c473ae394ceb3bbbb73b7a649b568e3bd` — Guard quiescent source and Vault registry maintenance with original custody |
| Implementation parent | `05e552380b56d457fbb2860e28769ad7f29064b4` — physical retention reconciliation RPC |
| Previous comprehensive documentation checkpoint | `7ea0980b07fc9e14556d284435fd7dbf5bb96140` |
| Previous comprehensive verified implementation | `a747e7813b624786fca4ebd4f100cefc73290328` |
| Last independently verified AW published main / observed origin/main | `0f9807f41456f9a29817de4a18fbf304da6417a5` |
| AW local main at implementation snapshot | `3c67319c473ae394ceb3bbbb73b7a649b568e3bd`, 7 commits ahead of origin/main before this documentation cut |
| dotlink main and observed tracking ref | `85ceccc1088e201c98c994a46a68834440eeab32` |
| dotlink AW pin (all six AW Git dependencies in actual Cargo.toml) | `20a63a4d4547cc20b2a154787823125b82f5e385` |
| Frozen release/0.17 checkout | `576d0a1a3fe0a5522a02d51f1d0598c3ddc160c2` — v0.17.9 |

All 16 first-parent implementation signatures and parent links verified
on L5 since the previous signed documentation checkpoint. The last authorized
push published through `0f9807f4`; subsequent work and this document remain
local. No fresh network verification, push, tag, deploy, release or repin.
Tracking refs are observations, not fresh remote proof.

### Reconciled interrupted registry work

On entry, AW HEAD was `05e55238`; exactly eight non-reserved unstaged
files belonged to the interrupted registry slice:
`crates/aw-agent-core/src/{registry,source_driver,vault_provider}.rs`,
`crates/aw-store/src/{checkpoint_owner,construction_receipt,lib,source_compatibility}.rs`
and `crates/aw-store/src/sandbox_owner/source_bindings.rs`.
No scoped staged changes or other owned dirty paths. Preserved the interrupted
staged registry and dependency-report logic; refined reader weak ownership
without extending publisher lifetime, validated current persistent Store
process/maintenance within the SQL fence, added redacted Vault projection
dependency reporting and grouped tests. Actual removal/replacement,
retained/Unknown custody and encrypted-key/grant preservation now qualified.
No unrelated diff or staging absorbed. See exact latest delta in §8.

Product 0.15.0; live Store schema v60; Git binding 1, anchor 2, capture
recovery 2, restore recovery 3, derive recovery 4, with previous compatible
descriptors. No new schema in these 16 cuts. AGENTS.md's v33 wording and
the top-level queue line's old Phase-0 wording are historical. Do not edit
the coordinator-owned global queue except through its owner. Original AW
phases 0–68 are distinct from DL-200 phases 0–7.

| DL-200 phase | Current qualification |
|---|---|
| 0 / 0B | Complete and previously published; shared Process/Occupancy, release correction, replay/disclosure convergence. Actual Bubblewrap worker-retirement and Windows runtime gates remain deferred. |
| 1 | Complete/published through `7f4724f`: Agent identity, ACL, immutable history/disclosure, logical Sandbox and input/queue state; later correction `1215c2e`. |
| 2 | Complete/published through `e0c6bb3` (v54); generic Events/Handlers, same-store delivery, source-first authority and causal EventInput forwarding `fdcdb54`. Legacy participant dispatch and external audience authority still require qualification. |
| 3 | **Underway, substantially implemented; not complete.** Exact original direct native/Process and marked serial Graph custody/recovery; configured native CLI and approved linked native artifact recovery; fixed registered Process/Graph embedding routes, derived Env/File/Socket/Broker, actor-private disclosure; construction/retention RPC ports; quiescent registry maintenance. See §5. |
| 4 | Pending: final store-local Jobs high-water/cursor/projection, ancestor-fenced tree/control/wait/revision and staged input/control gates. Reuse existing Jobs runtime. |
| 5 | Pending: final atomic native ExtensionRegistry composition of original typed leaves, scoped views/context/state/hooks. |
| 6 | Pending: dynamic Process Extensions and TS/JS SDK on original Process owner. |
| 7 | Pending: compatibility contraction only after proof, drain/restart, final Rust/Nix/native/cross-repo qualification and separately authorized publication/repin. |

No fabricated completion percentage, Phase 69 or general shell/physical
mount/participant acceptance.

## 2. Mandatory read order and original design lineage

All paths relative to AW. Read only relevant non-reserved owners. Use
dotlink---l5 exclusively for source authoring.

1. `AGENTS.md`, `.agents/plans/README.md`, only the active DL-200
   ownership line in `.agents/plans/TODO.md`.
2. This document §§1–7, then §8 (complete newest signed ledger).
   Appendix A contains the full historical chain and original architecture;
   Appendix B is the signed implementation-tip TODO snapshot.
3. Active `.agents/plans/dl200-unified-jobs-agent-events-2026-11-20/`:
   [README](../../../plans/dl200-unified-jobs-agent-events-2026-11-20/README.md),
   [SPEC](../../../plans/dl200-unified-jobs-agent-events-2026-11-20/SPEC.md)
   (sealed R6 plus shared Process amendment),
   [IMPLEMENTATION](../../../plans/dl200-unified-jobs-agent-events-2026-11-20/IMPLEMENTATION.md)
   (normative phase gates),
   [TODO](../../../plans/dl200-unified-jobs-agent-events-2026-11-20/TODO.md)
   (live queue).
4. [CURRENT_HANDOFF](../../../docs/CURRENT_HANDOFF.md), latest actual signed delta.
   Revalidate actual Git HEAD/parent and ownership. If current handoff or
   TODO is occupied, read signed versions, not another owner's dirty diff.
   E.g. `git show 3c67319c473ae394ceb3bbbb73b7a649b568e3bd:.agents/docs/CURRENT_HANDOFF.md`.
5. Relevant original owning source and tests. Read dotlink AGENTS.md,
   CURRENT_HANDOFF and pin only for cross-repo work. Frozen physical
   implementation stays read-only.

The following original historical index is retained from the preceding
snapshot. Its linked documents/directories and original core architecture
documents were checked to exist on L5. Older off-repo archive evidence
mentioned by AGENTS.md is not silently reconstructed or newly certified.
The entire previous handoff is reproduced in Appendix A.

### Beginning-to-current provenance

The detailed beginning-to-current provenance index is preserved in Appendix
A §2 (with the original links). The original design work and historical
records are not replaced by this summary. Read the following as applicable:

| Era | Original design and implementation references |
|---|---|
| Original AW phases 0–68, Four Primitives, Hooks/Trust, Agent/Turn runtime | [October 19 comprehensive handoff](AW-COMPREHENSIVE-HANDOFF-2026-10-19.md), [runtime primitives](../../../docs/RUNTIME-FOUR-PRIMITIVES-AND-SERVICES-2026-10-11.md), [hooks/trust](../../../docs/RUNTIME-HOOKS-TRUST-AND-POLICY-2026-10-11.md), ARCHITECTURE.md, SDK.md, STATE.md, DOMAIN-MODEL, DATABASE-ARCHITECTURE, LOCAL-OWNER, LOCAL-PROTOCOL, TOOLS, CONTEXT-FLOW, CREDENTIAL-PLACEMENT and indexed product plans. |
| DL-150 sealed filesystem, Graph, replay, Process, tool authority | [dotlink tool port](../../../plans/dotlink-tool-port/), [live DL-150 reference](../../../plans/dotlink-tool-port/reference/DL150-LIVE-CA89F959-README.md), retained DL150-SEALED snapshots. |
| Nov 9–14 unified Jobs/Agent, transcript, controls and wake | [Unified runtime plan](../../../plans/ai-native-unified-jobs-agent-runtime-2026-11-11/), [Nov 14 handoff](UNIFIED-JOBS-AGENT-FINAL-HANDOFF-2026-11-14.md), [operations/transcript](../../../plans/ai-native-operations-agents-jobs-transcript-2026-11-10/), [control/wake](../../../plans/ai-native-job-control-wake-2026-11-10/). |
| Nov 15–17 Toolset and job output, paging, ACK/EOF, stop | [Nov 15](AW-FULL-COMPREHENSIVE-HANDOFF-2026-11-15.md), [Nov 17](../../../docs/AW-DOTLINK-TOOLS-FULL-COMPREHENSIVE-HANDOFF-2026-11-17.md), [Job output](../../../plans/ai-native-tool-output-grep-2026-11-15/), [Toolset](../../../plans/ai-native-toolset-builder-2026-11-15/). |
| Nov 18–20 release/0.17 convergence and shared Process | [Nov 18](AW-DOTLINK-017-FULL-COMPREHENSIVE-HANDOFF-2026-11-18.md), [Nov 19](AW-DOTLINK-017-FULL-COMPREHENSIVE-HANDOFF-2026-11-19.md), [Nov 20 cross-repo](../../../docs/AW-DOTLINK-FULL-COMPREHENSIVE-HANDOFF-2026-11-20.md), [017 shared convergence](../../../plans/017-shared-runtime-convergence-2026-11-18/), [stop provenance](../plans/017-stop-provenance-2026-11-18/), [pre-017 convergence](../../../plans/pre-017-shared-convergence-2026-11-18/). |
| DL-200 R1–R5 decisions/reviews | [Nov 20 full handoff](AW-DL200-FULL-COMPREHENSIVE-HANDOFF-2026-11-20.md), [resolved R1–R5 checklist](DL200-R1-R5-RESOLVED-DESIGN-CHECKLIST-2026-11-21.md). |
| R6 seal and shared Process amendments / Phase 0B | [Nov 21 R6](../../../docs/AW-DL200-R6-FULL-COMPREHENSIVE-HANDOFF-2026-11-21.md), [Nov 22 R6](AW-DL200-R6-FULL-COMPREHENSIVE-HANDOFF-2026-11-22.md), [active plan](../../../plans/dl200-unified-jobs-agent-events-2026-11-20/). |
| Phase 1 | [Nov 23 Phase 1](AW-DL200-PHASE1-FULL-COMPREHENSIVE-HANDOFF-2026-11-23.md). |
| Phase 2 and first Phase 3 | [Nov 24 early](AW-DL200-PHASE3-FULL-COMPREHENSIVE-HANDOFF-2026-11-24.md), [Nov 24 late](AW-DL200-PHASE3-FULL-COMPREHENSIVE-HANDOFF-2026-11-24-LATE.md). |
| Phase 3 through empty-baseline checkpoint restore | [Nov 25 early](AW-DL200-PHASE3-FULL-COMPREHENSIVE-HANDOFF-2026-11-25.md), [Nov 25 late](AW-DL200-PHASE3-FULL-COMPREHENSIVE-HANDOFF-2026-11-25-LATE.md), reproduced in Appendix A. |
| Phase 3 production host surfaces and native execution/recovery through Nov 26 | This document §§3–8, original signed incremental records, live source and active plan. |

AGENTS.md records the older accepted product baseline
`47ee8a03abecbb3aee84a49c0a590096d76ed1a7` and the preserved off-repo
pre-rewrite bundle for deleted large historical evidence trees. Do not
recreate them in Git, read reserved UX plans, or treat this effort as a
claim to complete all unrelated AW work.

## 3. Initial design, invariants and actual current owner map

DL-200 extends DL-150. R6 sealed November 21 plus shared Process amendment
is normative; Appendix A §3 and nested historical sections preserve all
earlier decisions and rejected alternatives.

- One semantic truth has one mutable authority boundary: Owner, Fact,
  Operation, Projection, Cursor and Scope are roles, not extra services.
  One aw, original Agent/TurnMachine/ToolRegistry/ToolPolicy, immutable
  TurnJournal; Runtime, Actor, Message, Envelope; Next/Defer hooks.
  Domain → Workspace → Session and canonical public Agent envelope;
  unified Jobs exposure does not turn Agents into finite Jobs.
- StoreScope = original StoreId + restore generation. Canonical ref
  identity is not global consistency. Keep writer epoch, Agent/Job rev,
  inputs_rev, access_generation, event_rev, publication and cursors
  separate. Preserve actor/account/payer/custody/inference/site authority.
- Exact replay/fingerprint first, disclosure-safe; pure plan → Prepared
  before possible effect → actual independent fence or immutable proof
  held through original Owner commit → factual Applied/Rejected/Unknown.
  No blind retry, duplicate ledger, invented terminal or fabricated usage.
  One effect's settlement does not clear the whole Run.
- Stable DriverKey and adjacent binding/anchor/recovery schemas are
  distinct from typed live registration and independent physical
  authority. Missing/incompatible driver is recovery-required, never
  substitution. Complete named-set source barrier through effect,
  recovery and commit; default source cap 128, hard 1024. Logical Sandbox
  and immutable Agent binding separate from frozen mount/config-v13.
- Original ToolStarted → actual claim → exact positive quiescence or
  claim-gated no-start → release. Direct and marked Graph nodes retain
  original Run/Turn/Task/Job/coordinate/sequence, combined constructor
  and peer grant through actual launch, original JobManager terminal
  callback. No fake peer ToolFinished. Whole-Run reconciliation requires
  complete original positive facts; atomic original Input/queue
  disposition preserves immutable Turn and later pending Inputs.
- Original Process owns spawn, leader status, streams, stop/reap, drain,
  occupancy and optional request socket. No alternative scheduler,
  detached broker, ambient shell fallback or inferred ClosedDescendants.
  Cancellation is intent, not physical stop proof.
- Vault provider owns credential material. Exact selected projection
  committed before launch. Concrete independently authorized reviewed
  consumer; derived proof only. Env/file/one-shot socket/live finite
  Broker distinct domains and integration contracts. Existing immutable
  disclosure DAG propagates conservative actor-private source ceiling
  through original history/Events; no implicit wider share or raw-secret
  taint guarantee. Unrepresentable legacy transfer fails closed.
- Typed leaf registries use one original staged immutable CAS publisher.
  Quiescent retirement excludes Store/registry clones, readers and live
  Arc/Weak users. SourceDriver replacement with retained dependency
  stays held until actual semantic compatibility validation; not a
  declared schema-range shortcut. Vault withdrawal preserves keys/grants;
  actual current authority required on reinstall. No shadow registry.

| Owner paths | Current responsibility |
|---|---|
| `crates/aw-agent-core/src/{agent,journal,control,tool,source_driver,sandbox_driver,vault_provider,registry,publication}.rs` | Original Agent/TurnJournal, combined peer grants, Actor control, typed leaves and staged publication/maintenance. |
| `crates/aw-store/src/{agent_owner,agent_host,actor_admission,actor_queue,agent_input_plan,journal,history_owner}.rs`, `history_owner/source.rs`, `context/mod.rs`, `event_*.rs` | Exact Agent CAS/ACL, original Run/Turn/Input/queue, immutable disclosure and source ceiling, Event publication/causal delivery. |
| `crates/aw-store/src/sandbox_owner.rs`, `sandbox_owner/{execution,grants,effects,source_bindings}.rs`, `sandbox_owner/effects/journal.rs` and `journal/{node,run_recovery}.rs` | Logical Sandbox, actual source grant/fence, original direct/Graph per-node claims, positive no-start and whole-Run reconciliation. |
| `crates/aw-store/src/{construction_receipt,source_barrier,coordination,source_compatibility}.rs`, `checkpoint_owner.rs`, `checkpoint_owner/{capture,restore,retirement}.rs`, `sandbox_owner/source_bindings/{attachment,release}.rs` | Original Prepared/Unknown/Applied receipt, mutation barrier, durable schema inventory, actual capture/restore/retention and release. |
| `crates/aw-store/src/{vault_grants,vault_signing}.rs`, actual SecretStore/provider | Exact projection commitment, live grant/use/metadata and definition dependency reporting, never implicit credential purge. |
| `crates/aw-git/src/source_driver.rs` and Git restore/replacement/tree modules | Exact clean/dirty capture, private retention, marked isolated restore/derive/replace and recovery/release. |
| `crates/aw-host/src/{source_git,source_approval,source_filesystem,source_checkpoint,source_process,source_authority,checkpoint_baseline}.rs`, `source_process/job.rs` | Independent live physical and provider authority, registered fixed native/Process composition, original Git materialization/artifact proof. |
| `crates/aw-tools/src/filesystem/{job,job_manager,runner}.rs`, `crates/aw-tools-adapter/src/{job_host,job_runtime,job_tools,native_filesystem,private_artifacts,process}.rs` | Original Graph/RunningNode/Task/Job identity, result retention, terminal callback, compact 8 KiB status, actual native/Process adapter. |
| `crates/aw-process/src/{lib,linux_spawn,request_socket}.rs`, `crates/aw-platform-unix/src/process_projection.rs` | Original Process/occupancy, anonymous descriptor and bounded live Broker lifetime. |
| `src/{native_source_root,native_source_recovery,agent_lifecycle,actor_owner,headless,main_full}.rs`, `src/{source_construction_rpc,source_retention_rpc,sandbox_source_rpc,git_maintenance,private_approval}.rs`, original offline constructors | Actual owner-bound CLI/stdio, private approvals, exact construction/retention/recovery namespace. |
| `tests/native_source_rpc.rs`, `src/agent_lifecycle.rs`, `src/checkpoint_retention.rs`, `crates/aw-host/src/{source_checkpoint,source_process}.rs` tests | Existing grouped real executable/Actor/Git/Process qualification. Extend original owner, no parallel fixture system. |

Schema lineage: v38 Agent/ACL, v39 principals/groups, v40 history/disclosure,
v41 Sandbox, v42–43 input/replay, v44–54 Events/Handlers/cutover, v55
bindings, v56 Checkpoint/SourceSet, v57 construction custody, v58
SandboxGrant, v59 VaultGrant, v60 Project construction origin. Existing
compatibility removed only after actual Phase-7 proof.

## 4. New delivery summary — do not repeat completed work

Each detailed signed record appears verbatim in §8; earlier steps through
`a747e78` remain in Appendix A and its nested appendices.

| Cut | Landed boundary |
|---|---|
| `15f4f16` | Original claim-gated native no-start proof. |
| `a101dc5` | Independently approved linked Git native artifact recovery. |
| `a58e39e` | Actual Process receipts and independent held quiescence/recovery. |
| `8bcdb13` | Registered foreground source Process via original Job runtime. |
| `3eb2da2` | Exact foreground Process Run/Input/queue reconciliation. |
| `b41d150` | Fixed direct native+Process composition in one Agent. |
| `d10ab7b` | Marked foreground native Graph, exact per-node source custody. |
| `148b127` | Independent native Graph physical recovery; corrected compact 8 KiB Job status. |
| `0f9807f` | Registered mixed native/Process foreground Graph and per-node recovery. |
| `34ebeb2` | Concrete provider-selected derived signing Env proof in direct/Graph Process. |
| `7be6b9e` | Sealed anonymous file and one-shot socket proof capabilities. |
| `5941d9f` | Original source/Vault disclosure DAG and actor-private inherited ceiling. |
| `92aefcb` | Live provider-owned finite fixed-challenge Broker, per-response grant and Process lifetime. |
| `435bd7d` | Explicit retained-baseline/parent Sandbox and captured checkpoint constructor RPC; original offline recovery namespace. |
| `05e5523` | Explicit retention reconciliation RPC, writer/managed-alias/controller-layout fences. |
| `3c67319c` | Quiescent SourceDriver removal/dependency-free replacement, Vault withdrawal and retained/live dependency checks. |

### Current production surfaces and limits

Use actual `aw <command> --help` and isolated fixture state before testing.

- Configured native Git CLI/stdio and native_source_withdraw; actual
  direct native artifact recovery ordinary/approved linked checkout.
  `native-source-recover` private approval v3 selects exact native Graph
  coordinate, v1/v2 direct. Narrow native-turn-reconcile stays direct;
  broader exact source-Run reconciliation exists in original Store/host
  APIs. Do not conflate embedding APIs with default CLI dispatch.
- Fixed registered foreground Process/native Graph embedding host:
  same exact independent Git approval and original Agent/Job, explicit
  batch, serial nodes, one registered shell route. Fixed reviewed
  builtin-only Process fixtures, not general shell, closed-descendant
  isolation or public Graph CLI. Strict unsupported containment denies.
  Positive independent physical proof required, absent proof holds.
- Concrete local signing provider derived Env/File/Socket/Broker:
  actual reviewed consumer, Linux anonymous descriptors and finite live
  Broker; no raw key, arbitrary message, general listener, interactive
  broker or retroactive proof erasure. Existing configured signing Vault
  list/set/broker and separately approved metadata remain narrow.
- Constructor flags `--agent-sandbox-create-approval`,
  `--agent-sandbox-derive-approval`, `--agent-checkpoint-capture-root`,
  `--agent-checkpoint-restore-approval`; private host path selection,
  exact same-Project source set, private taskless restore. Existing
  original offline commands use `--agent-rpc-request` only with
  recover/abandon. Source-set mutation retains original
  `--agent-rpc-invocation` flag. History-only/empty paths separate.
- Separate `checkpoint_retention_reconcile(id)` and
  `sandbox_retention_reconcile(ref, rev)`, explicit
  `--agent-checkpoint-retention-approval` and
  `--agent-sandbox-retention-approval`. Actual retired/closed resource,
  ordinary Git original retained anchors/managed worktrees, current
  writer and Project, independent private approval, controller-layout
  exclusion. No automatic GC or cleanup on logical retirement.
  Actual ports and protocol tested, full constructor/maintenance
  subprocess qualification remains pending.
- Registry maintenance trusted local library/Store owner, not remote
  registry mutation. Dependency-bearing SourceDriver replacement and
  dynamic reload held. Vault withdrawal never purges grants/keys or
  forcibly drops live capabilities. See §8 for exact APIs and proofs.

## 5. Next work and formal acceptance

Priority: actual reviewed production physical Process containment and
source-aware dispatch through original owners; not another simulated
proof/registry wrapper. If occupied, choose one substantial independent
bound-Agent structural mutation or remaining actual host gate. Revalidate
signed HEAD and owner availability first.

| Boundary | Remaining closure |
|---|---|
| Production Process containment/dispatch | Actual reviewed production Process driver and independent permanent descendant/worker quiescence; real source-aware registered Process/Graph/Vault dispatch beyond fixed embedding fixture, appropriate explicit CLI selection. Preserve fail-closed unsupported containment and frozen dotlink physical implementation. No arbitrary shell/ambient fallback. Nonstandard/overlapping linked layouts, Windows runtime and actual Bubblewrap worker-retirement remain unqualified. |
| Broader original recovery | Direct native/Process/mixed foreground Graph exact custody and whole-Run/Input/queue are landed. Unmarked legacy, arbitrary Process trees, OS death inside arbitrary effects, shared/participant and extension intents still require original positive proof. No inferred no-start. |
| Structural and host boundaries | Bound-Agent quiescent structural source mutation, partial/scratch/ephemeral layouts, changed-binding/non-exact cleanup, broader capture/restore, task-bearing/cross-Project restore, real independent production retention/admin authority and actual constructor/maintenance subprocess tests. Exact unused-Sandbox setter and narrow constructor/maintenance ports are landed. |
| Vault and protected Views | Raw credential only with real concrete provider/consumer and independent disclosure/containment contract. Broader protected metadata and interactive/arbitrary-message broker not inherited. Independently fenced wider sharing and complete manifest-preserving export/context/replica transfer; old unmarked provenance not fabricated. |
| Registry closure | Quiescent first cut landed. Dependency-bearing replacement only with actual explicit schema AND semantic recovery validation in same atomic generation. Provider-specific migration and dynamic live reload remain separate; final multi-leaf composition Phase 5. No shadow registry. |
| Agent access/scope | Legacy participant Agent ACL/access_generation dispatch and shared/forked/participant source execution remain separate. No inherited credentials or automatic activation. |
| Formal Phase-3 exit | Execute actual sealed IMPLEMENTATION gates: exact Git clean/dirty/gitlinks/retention, complete-set bounds, cross-Project/sharing, staged leaves, original capture/restore/constructor, held-through-commit evidence, authority race/restart and missing-driver degradation, postcommit visibility, no credential/lease inheritance. Do not mark complete while remaining boundaries open. |
| Phases 4–7 | Original Jobs high-water/cursor/ancestor/control/input, atomic typed ExtensionRegistry with scoped views/context/state/hooks, dynamic Process Extensions/TS/JS SDK, compatibility contraction after proof/drain/restart, final Rust/Nix/native/cross-repo gates and separately authorized publication/repin. |

Prefer substantial original-owner progress rather than fixture proliferation,
new architecture or tiny evidence-only commits.

## 6. Validation truth and limitations

Validation: L5 locked/offline core library 102 passed / 1 existing
ignored; Store exclusive maintenance 1/1, checkpoint owner 4/4,
Vault signing 2/2 (final rerun 1.17s); Host actual Git lifecycle 1/1
(160.78s) and source Process 2/2 (6.48s); Actor lifecycle 3/3
(57.36s); actual native executable 1/1 (35.74s). 116 distinct tests
passed, no outstanding failing selected test. Strict all-feature/
all-target core/Store/Host/CLI Clippy (after boolean test assertion
cleanup), all-feature build and durable/minimal all-target checks
(existing feature-specific warnings), scoped fmt/diff passed.
The earlier test-only compile issue and lint were corrected and
relevant tests rerun. Prior five historical Store failures, full
workspace, pinned Nix and other platforms not rerun.

Previous exact executed results are archived in §8 and Appendix A, not
re-executed by this documentation task. Last broad Store at `5941d9f9`:
272/277; the five historical failures reproduced with the same errors:

- agent_host::tests::host_agent_state_shell_creates_reads_edits_and_fences_future_admission — legacy Job Event subscription closed after cutover.
- principal_groups::tests::v38_to_v39_backfills_domain_user_principals_without_changing_handles — downgrade foreign key constraint.
- remote_start::tests::v35_open_migrates_legacy_remote_start_and_agent_exposure_indexes — preexisting agent_state_current.
- remote_view::tests::remote_view_grant_is_reconnectable_only_for_exact_read_identity — obsolete schema 35 vs 60 expectation.
- remote_view::tests::remote_view_v34_to_v35_migration_preserves_store_identity — preexisting policy_admission_current.

No full-suite-green claim; do not weaken unrelated assertions.
The compact-status failure (8458 vs 8192) in `d10ab7b` was corrected in
`148b127` without increasing the bound or dropping evidence; stronger
worst-case assertion passed. Other corrected fixture/ownership/Clap
issues remain in exact original deltas. Pinned Nix, native platform and
cross-repo full qualification not implied by selected L5 runs.

## 7. Working constraints and safe checkpoint procedure

- **L5 only** for source authoring (dotlink---l5). AW:
  `/home/pvl/spaces/abird/src/aw`; dotlink:
  `/home/pvl/spaces/abird/src/dotlink`; frozen read-only:
  `/home/pvl/spaces/abird/src/dotlink-017-mounts`.
  No A1, other source-authoring connector, new worktree, or reserved
  `.agents/plans/ux/**` inspection/edit/staging. Do not touch another
  agent's work or staging. Respect AGENTS.md and coordinator plan ownership.
- Each implementation turn approximately 30 minutes, stop at next coherent
  tested checkpoint. Elegant, simple, clear, intuitive, composable Rust
  library. Favor static/zero-cost abstractions where useful, straightforward
  performance improvements, targeted optimization of real hot paths, not
  convoluted maintenance. Preserve reusable primitives for future models/
  hosts; no architecture churn, no unnecessary tests/evidence granularity.
- Use actual L5 environment and original real fixture paths, e.g.
  `export AW_GIT="$(command -v git)" AW_BASH="$(command -v bash)"`.
  Locked/offline cargo; relevant owner test groups, strict affected
  all-feature/all-target Clippy, durable/minimal checks, scoped fmt/diff,
  actual production integration where needed; no blanket test claims.
  No real user grants, source changes, provider calls, runtime database or
  credentials in fixtures/docs. Full/minimal/stateless and no_std/alloc
  dependency boundaries maintained.
- Discover exact `mcp__dotlink___l5__` tools if needed. Long shell command
  background:true with bounded timeout and original job ID. Poll job_get,
  inspect job_output as needed, ack only own completed jobs; don't rerun
  a durable job because its initial response ended, cancel/ack another
  agent's job, or promise background work. If interrupted revalidate
  actual HEAD/owned paths and original durable job before continuation.
- Recheck expected HEAD/main and scoped ownership before edit and commit.
  Keep concurrent paths opaque. Update CURRENT_HANDOFF and active plan TODO
  in agreement with their owner, actual tests/results and remaining work.
  Exact path-scoped diff/stat, private index/tree verification, signed
  expected-parent commit only own changes; no destructive reset/stash or
  history rewrite. Verify parent/tree/signature and scoped clean state.
  Do not write a commit merely to include its own hash. If another owner is
  preparing an expected-parent checkpoint, coordinate before advancing HEAD.
- Signing verification: existing configured public user.signingkey and
  temporary allowed-signers file for the expected signer (see Appendix A
  §7); compare expected ED25519 identity; never disable signing or include
  secrets. No push, publish, tag, deploy or repin without separate explicit
  authorization. Frozen release remains read-only.

## 8. Complete subsequent signed implementation ledger

All 16 first-parent implementation commits after the reconciled November
26 documentation checkpoint through 3c67319c. Each original newest
CURRENT_HANDOFF delta is copied verbatim from its actual signed commit.
Paths/tree/parent come from Git; historical status/next-actions may be
superseded by §§1–6. Earlier exact records are in Appendix A.

### 15f4f167 — Prove native no-start from original claim-gated routes

- Commit: 15f4f1678be1ba1b51edb79f12bc0e965e908215
- Parent: 7ea0980b07fc9e14556d284435fd7dbf5bb96140
- Tree: eb0833c4c99fd1f938ab5d97fe4b86147347460a
- Paths in signed cut (18):
  - .agents/docs/CURRENT_HANDOFF.md
  - .agents/plans/dl200-unified-jobs-agent-events-2026-11-20/TODO.md
  - crates/aw-agent-core/src/journal.rs
  - crates/aw-agent-core/src/tool.rs
  - crates/aw-agent-core/tests/journal.rs
  - crates/aw-host/src/source_filesystem.rs
  - crates/aw-host/src/source_git.rs
  - crates/aw-store-jsonl/src/lib.rs
  - crates/aw-store/src/cold_quarantine_review.rs
  - crates/aw-store/src/journal.rs
  - crates/aw-store/src/sandbox_owner/effects/journal.rs
  - crates/aw-store/src/sandbox_owner/effects/journal/run_recovery.rs
  - crates/aw-store/src/sandbox_owner/execution.rs
  - crates/aw-store/tests/store.rs
  - crates/aw-tools-adapter/src/lib.rs
  - crates/aw-tools-adapter/src/operation_router.rs
  - src/agent_lifecycle.rs
  - tests/native_source_rpc.rs

**Original signed implementation record (verbatim; historical):**

## Latest local implementation delta — 2026-11-26: original claim-gated native no-start recovery

Parent `7ea0980b07fc9e14556d284435fd7dbf5bb96140` (reconciled handoff;
previous implementation `a747e78`). Published AW main remains `7b92686`.
L5, clean at entry; Store v60, Git recovery v4, product 0.15.0 unchanged.

- Positive original dispatch evidence, not an absent-claim heuristic:
  `ToolClaimRoute::NativeSourceV1` is the versioned trusted-host executor
  contract captured with the exact registered native Read/Write binding.
  Only the fixed, non-replaceable original native route advertises it;
  mutable router slots and ambient fallback never do. Native-only
  registration binds the actual SourceFilesystemRoute directly through
  the original adapter, with no second Tool/Process owner. Registry
  revalidation includes the contract. The real source executor still
  commits its existing complete-set barrier and original source-effect
  claim before native worker execution.
- The source-aware SQLite journal stamps the optional claim-route fact
  into the immutable original ToolStarted source evidence in its original
  admission transaction, using the live exact source execution binding.
  Both SQLite and JSONL reject caller-supplied claim-route evidence.
  Ordinary and legacy evidence deserializes with no marker; existing
  claimed effects still use original source identity/release, and marked
  effect admission checks the route against the live binding. This is
  additive journal evidence, not a grant, an extra durable receipt, or
  a new database schema. Old strict readers are not promised downgrade
  compatibility with newly marked journal records.
- Reuse the bounded original native-intent scan in exclusive owner
  startup and terminal whole-Run reconciliation. An unclaimed original
  direct native Read/Write is provably no-start only with its recorded
  fixed route, no claim, no quiescence/release fact, no contradictory
  original source-mutation lease and no successful terminal receipt.
  Existing exact Run/Actor/Input/Store scope, original writer epoch,
  current bound Git layout, hazard identity and terminal attachment gates
  still apply. Unmarked, revised, unsupported, foreign or contradictory
  intents remain held. Startup can attach the exact interrupted original
  Run; it does not admit another Input. Terminal reconciliation requires
  an exact ToolFinished or original interrupted Turn and every claimed
  intent's positive original release. Interrupted read-only no-start
  needs no write hazard, while interrupted write retains its original
  possible_effect/hazard until whole-Run reconciliation.
- `native-turn-reconcile` now reports `unclaimed_no_start` independently
  from `source_effects` (actual released claims). Original Input/queue
  disposition, idempotent payload retirement and exact hazard clearance
  remain in the same owner transaction. No manufactured physical release,
  automatic replay, provider/Turn rewrite, Sandbox revision, or new
  approval/grant. The per-effect physical recovery consumer cannot take
  custody of a never-claimed intent. Subsequent pending work still
  requires fresh approved live execution.
- Extend the real Git/Store/Actor lifecycle fixture: lose the Actor task
  at its actual ToolStarted observer, after durable intent acknowledgement
  but before native worker execution, for read and write separately.
  Drop/reopen the exclusive Store, require original Interrupted Turn,
  preserve immutable provider/Turn and pending Input, reject per-effect
  recovery, settle original Input/queue as Inspected, clear only original
  write hazard, replay without change, leave Sandbox/index/files unchanged,
  then fresh grant executes only the later pending Input. No synthetic
  journal rows or production fault hooks. This exercises exact task loss
  and Store restart, not OS kill inside native filesystem mutation or at
  this new pre-claim boundary. Retain the prior real process-kill executable
  regression for already-claimed native effects. Existing router and
  journal groups test fixed routing after slot clear and rejection of
  forged trusted-host route proof.

Validation (L5 Rust 1.95.0, locked/offline, final source): Agent lifecycle
3/3 (11.44s), actual native_source_rpc 1/1 (18.44s), Host native/Process
2/2, core journal 14/14, router 3/3, JSONL provenance 1/1 and SQLite
provenance 1/1. Strict all-feature/all-target Clippy across core, adapter,
Host, Store, JSONL and CLI passed. Durable-only and minimal all-target
checks passed with feature-specific dead-code warnings. Actual CLI
version/help, scoped rustfmt and diff checks passed. The initial CLI
binary filter selected zero tests; the corrected library run above is
actual Actor lifecycle evidence. Full workspace suite, pinned Nix and
other native-platform qualification were not repeated.

Next: exact linked Git checkout artifact/identity proof, independent
Process quiescence and containment/recovery. Legacy unmarked native
intents and unsupported Process/Graph/Job/participant routes remain held;
no generic no-start promotion or phase promotion. Frozen dotlink unchanged.


### a101dc57 — Recover original native artifacts in approved linked Git worktrees

- Commit: a101dc572aff6c36cbc9cc97ebed0be456109524
- Parent: 15f4f1678be1ba1b51edb79f12bc0e965e908215
- Tree: 9a283dc37352dacdc0124fb142339b9ca0662ecb
- Paths in signed cut (6):
  - .agents/docs/CURRENT_HANDOFF.md
  - .agents/plans/dl200-unified-jobs-agent-events-2026-11-20/TODO.md
  - crates/aw-host/src/source_git.rs
  - src/git_maintenance.rs
  - src/native_source_recovery.rs
  - tests/native_source_rpc.rs

**Original signed implementation record (verbatim; historical):**

## Latest local implementation delta — 2026-11-26: exact linked Git native artifact recovery

Parent `15f4f1678be1ba1b51edb79f12bc0e965e908215` (original claim-gated
native no-start recovery). Published AW main remains `7b92686`. L5, clean
at entry; Store v60, Git recovery v4 and product 0.15.0 unchanged.

- Extend the existing offline `native-source-recover` consumer only.
  Private approval v1 remains the ordinary-checkout path unchanged.
  V2 requires at least one repository with an explicit `linked` object:
  `{git_directory,git_identity,common_directory,common_identity,objects_identity}`
  alongside the existing exact `location`, `binding_rev`, `access`,
  original Store/Agent/Sandbox/Turn/call/base/artifact-root identities.
  Each identity is a volume/object pair. Ordinary siblings may omit
  `linked`; v1 cannot implicitly admit a linked checkout. No database
  schema, new effect owner, grant, or frozen Sandbox change.
- First linked cut deliberately supports the standard canonical absolute
  `.git` worktree pointer, per-worktree admin as direct child of
  `<common>/worktrees`, `commondir` equal to `../../..`, and exact reciprocal
  absolute `gitdir` backlink. The common directory is `.git` beneath a
  separately approved private ordinary backing checkout disjoint from
  the complete native execution base, Store and artifact state. Require
  canonical directory paths, pinned checkout/common/admin/object IDs,
  nonaliasing observations and single-link bounded regular mapping
  files. Compare mapping bytes without following a different pointer.
  Reject nested common-directory indirection. Relative/nonstandard
  mappings, bare or overlapping backing layouts, aliases and unproven
  external/mount writers are not promoted. Operator independently
  guarantees permanent original worker quiescence and exclusive
  protection of all selected checkout/backing/artifact users through
  recovery; observations and advisory lock are not OS containment.
- Acquire the approved physical fence only after the original Store
  recovery owner authorizes the complete original effect selection.
  The actual Git SourceDriver independently verifies the durable
  materialization/source stamp (root, per-worktree admin, common and
  objects); new observed IDs cannot authorize a substituted backing.
  Reopen only the existing source-owned artifact namespace at the
  independently approved original state directory. Retain the host
  approval lease and layout pins, and the driver's verified Repository
  pins with the existing native capability through original settlement.
  Same protected Git exclusions and exact registered artifact cleanup,
  no ambient discovery/adoption, worktree removal, retention changes,
  tool repetition or broader Run/hazard acknowledgement. Immutable
  released replay needs no old checkout, backing or physical proof.
- Extend the existing real executable native-source RPC fixture to run
  its original complete lifecycle for ordinary and actual linked
  checkouts (private test fixture worktree, not a source-authoring
  worktree). The actual process is killed after native write while
  awaiting provider; original private Stage fault fixture remains.
  Refuse v1-only linked approval, incorrect admin/common/object IDs,
  each changed marker and a physically replaced object directory with
  identical object contents and its correctly refreshed observed ID;
  actual driver rejects the changed original identity. No artifact
  cleanup or Sandbox revision on refusal; original barrier remains.
  Correct v2 cleans only the registered artifact, preserves unowned
  file, both Git indexes, HEAD/tracked content and all mapping files.
  Terminal replay with both original checkout and backing absent;
  original whole-Run reconciliation and next pending Input only.

Validation (L5 Rust 1.95.0, locked/offline, final source): actual
native_source_rpc 1/1 (34.19s, both physical layouts), Host native/Process
2/2 (6.20s). Strict all-feature/all-target Host/CLI Clippy, durable-only
and minimal all-target checks (feature-specific dead-code warnings),
actual executable version/help and scoped fmt/diff passed. Full workspace,
pinned Nix and other native-platform qualification not repeated.

Next: independently evidenced Process quiescence/containment/recovery
and actual source-aware Process/Job/Graph/extension dispatch through
original runtime owners. Broader linked/backing layouts and legacy
unmarked no-start remain held; no general physical containment claim.
Phase 3 remains underway. Frozen dotlink unchanged.


### a58e39e1 — Bind source Process custody to actual receipts and held recovery proof

- Commit: a58e39e1ede99a5ec0119380daa6d8dd57565c9e
- Parent: a101dc572aff6c36cbc9cc97ebed0be456109524
- Tree: 08979ba65c38978d3ab2dc102bcbf66b5a2e0e11
- Paths in signed cut (8):
  - .agents/docs/CURRENT_HANDOFF.md
  - .agents/plans/dl200-unified-jobs-agent-events-2026-11-20/TODO.md
  - crates/aw-host/src/source_authority.rs
  - crates/aw-host/src/source_git.rs
  - crates/aw-host/src/source_process.rs
  - crates/aw-store/src/sandbox_owner/effects/journal.rs
  - crates/aw-tools-adapter/src/process.rs
  - tests/native_source_rpc.rs

**Original signed implementation record (verbatim; historical):**

## Latest local implementation delta — 2026-11-26: exact Process receipt custody and independent recovery fence

Parent `a101dc572aff6c36cbc9cc97ebed0be456109524` (linked Git native
artifact recovery). Published AW main remains `7b92686`. L5, clean at
entry; Store v60, Git recovery v4 and product 0.15.0 unchanged.

- Close a live source-Process custody gap: `SourceProcessLease` now
  retains the actual original launch result (definite no-spawn/unknown)
  or the original PipeProcess receipt binding. Settlement consumes this
  lease after original journal recording; it cannot take a caller-supplied
  failure or another Process's terminal. The original adapter projects
  one opaque in-memory binding into its actual wait/terminate/interactive
  receipts, allocated only on opt-in; ordinary Process execution keeps
  no binding allocation. This is not another durable execution identity,
  semantic terminal/stop/occupancy fact, or Process lifetime owner.
  Foreign receipt/failure-kind refusal retains Unknown source custody.
- Independent driver quiescence callbacks return their held proof guard
  (generic RAII, no mandatory allocation). Retain it through the actual
  original source release or deferred positive quiescence transaction;
  then drop it. Finite, interactive and Vault-backed paths reuse one
  settlement helper. Known exit and non-Unknown stop evidence remain a
  necessary live-path check, never sufficient descendant/source proof.
  Proof refusal/panic leaves Unknown; the original physical Process
  result and output are not overwritten by source proof failure.
- `recover_source_process` is the trusted host consumer of the original
  `sandbox_recover_tool_source_effect_exact` owner, selecting exact
  canonical Agent/Turn/call/Sandbox, registered original logical DriverKey,
  local execution site, trusted host source and Process effect. The Store's
  exact recovery selector now checks allowed effect/source/site before
  recorded-proof or terminal replay, not just driver and Sandbox. Native
  Git recovery uses the same selector for Read/Write, with its existing
  physical proof unchanged; share original journal target coordinates.
  The registered implementation is acquired only when independent proof
  is needed, with the physical guard retained through settlement. Recorded
  proof/released replay uses the original immutable facts before requiring
  a driver lookup or inspection. Independent recovery may prove permanent
  quiescence without reconstructing a lost Process exit; never infer
  NotStarted from quiescence or replay the tool. No history, provider,
  broader Run hazard, admission or grant changes. No new schema/ledger.
- Extend the existing grouped Host source-Process test: actual missing
  executable settles only the captured no-spawn outcome; actual different
  successful Process receipt is rejected even after ToolFinished, leaving
  its original barrier and Sandbox revision unchanged. Registered recovery
  requires independent proof; missing registered implementation refuses
  without inspection; proof refusal on weak direct Unix terminal preserves
  custody; exact original fixed shell builtin terminal and independent
  host fence permit physical release. Held guard checks the actual original
  release/quiescence commit before Drop, including lost finite Vault
  awaiter. Exact wrong effect kind refuses even terminal replay; existing
  interrupted Turn and degraded-reopen replay preserve history/hazard.

Validation (L5 Rust 1.95.0, locked/offline, final source): Host
native/Process 2/2 (6.46s), adapter Process 29/29 (1.31s), shared
aw-process 8/8 (0.35s), actual native_source_rpc 1/1 (34.62s, ordinary
and linked layouts). Strict affected all-feature/all-target Clippy
(adapter, Host, Store, CLI), durable/minimal all-target checks (existing
feature-specific dead-code warnings), actual CLI version/help and scoped
fmt/diff passed. Full workspace, pinned Nix, native Windows and other
cross-platform qualification not repeated.

Scope: the trusted fixed-command fixture proves its own child quiescence
only, not arbitrary shell containment. No new strong Linux backend, no
Windows-native qualification, no physical proof manufactured from group
absence, cancellation or missing PID. General source-aware Process driver,
actual production dispatch and independently verified closed containment
remain held. The frozen PID namespace/Bubblewrap path is unchanged.

Next: compose an actual reviewed source-aware Process driver and production
dispatch through original Process/Job/Graph owners with independent physical
authority and minimum containment, failing closed where unavailable; then
exact broader Run/Input/queue reconciliation. Phase 3 remains underway.


### 8bcdb13b — Connect registered source Process drivers to the original foreground Job runtime

- Commit: 8bcdb13b294b669b8a47e7c4f27c0e2758f3b5e6
- Parent: a58e39e1ede99a5ec0119380daa6d8dd57565c9e
- Tree: 321a14c6e5df6f4de5bcaf8501fc3d613d8b8bf0
- Paths in signed cut (13):
  - .agents/docs/CURRENT_HANDOFF.md
  - .agents/plans/dl200-unified-jobs-agent-events-2026-11-20/TODO.md
  - crates/aw-agent-core/src/tool.rs
  - crates/aw-host/src/source_process.rs
  - crates/aw-host/src/source_process/job.rs
  - crates/aw-store/src/sandbox_owner/execution.rs
  - crates/aw-tools-adapter/src/job_host.rs
  - crates/aw-tools-adapter/src/job_runtime.rs
  - crates/aw-tools-adapter/src/job_tools.rs
  - crates/aw-tools-adapter/src/lib.rs
  - crates/aw-tools-adapter/src/process.rs
  - crates/aw-tools-adapter/src/shell.rs
  - src/agent_lifecycle.rs

**Original signed implementation record (verbatim; historical):**

## Latest local implementation delta — 2026-11-26: source-aware foreground Process Job dispatch

Parent `a58e39e1ede99a5ec0119380daa6d8dd57565c9e` (exact Process
receipt custody and independent recovery fence). Published AW main remains
`7b92686`. L5; clean at entry, Store v60, Git recovery v4 and product
0.15.0 unchanged.

- Connect the registered physical source driver to the original Process
  Job path, not a parallel direct-shell owner. `SourceProcessHost` builds
  the actual Agent, independent `SandboxExecution` and one existing
  `JobRuntime`. A typed `SourceProcessDriver` prepares inert launch pins
  for the exact effective source set and returns its independent physical
  witness; the witness and original driver remain held through positive
  quiescence and its Store commit. An ambient command rooted at a Sandbox
  is not a valid general containment driver. Grant publication and Agent
  opening remain separate explicit operations.
- `ProcessSourceV1` identifies the fixed direct host Process constructor.
  `SandboxExecution` admits only that exact single source Process route,
  with existing Agent/source/ToolBinding authority checks. The original
  ToolStarted intent, source claim, final fenced spawn and ToolResult
  settlement hook are retained. Complete approved source set required;
  caller write hints do not narrow custody. No fallback to ambient shell
  and no native filesystem capability opened by this Job runtime.
- The existing JobHost seals and claims its single node, attaches its own
  retained stream writers and dispatches the fixed registered executor.
  Source execution reuses the original fenced Process launch and finite
  worker; the actual Process terminal remains distinct from source proof.
  Failed/unknown source proof yields unresolved Job status, not a fabricated
  terminal or positive release. Original journal and source settlement
  owner remain authoritative. The existing JobShell handles result
  projection; the shell registry and JobShell use weak backreferences to
  avoid source-route/registry and runtime/ToolBinding ownership cycles.
- Narrow foreground-only surface: exact selected shell operation, local
  original Agent call, no dynamic router, ambient executable, stdin,
  background, wake, interactive or parallel/Graph construction. Ordinary
  shell/Graph paths retain their existing local bindings. No new schema,
  ledger, owner, kernel backend or model-facing CLI route.
- Extend the existing actual Actor lifecycle fixture with a registered
  reviewed fixed-builtin child through `SourceProcessHost`. Strict closed
  descendant requirement on direct Unix refuses before spawn, preserves
  Sandbox revision and records original no-spawn. Independently approved
  fixed-command success retains both Job streams, writes only its exact
  approved fixture source, preserves Git index, releases custody and
  advances Sandbox rev once. Original release replay requires no new
  inspection; Job runtime can drop and Store reopen; the pending native
  Input remains untouched until its actual later dispatch. No blanket
  Run/hazard acknowledgement or new Process no-start recovery.

Validation (locked/offline L5 final source): Actor lifecycle 3/3 (11.82s),
full adapter library 259/259 (1.38s), shared Process 8/8 (0.35s).
Host native/Process 2/2 (6.29s), actual native_source_rpc 1/1 (34.26s,
ordinary and linked layouts). Strict all-feature/all-target affected
Clippy, durable/minimal all-target checks (existing feature-specific
dead-code warnings), actual CLI version/help and scoped fmt/diff passed.
Full workspace and other native-platform qualification not repeated.

Scope: actual reusable embedding-host composition, qualified with a
reviewed fixed-command fixture and real Store/Actor/Job/Process. No
arbitrary shell containment implementation, no general Linux/Windows
closed-backend qualification, no CLI exposure or production mount-plan
promotion. The frozen 017 PID-namespace/Bubblewrap implementation is
unchanged. Physical driver proof is a trusted contract, not inferred
from process-group absence or a successful exit. Remaining general
source-aware Process, multi-node/interactive/background Job/Graph and
extension dispatch, independent physical containment drivers, and
original Process Run/no-start/queue recovery remain open.

Next: extend exact original Run/Input/queue reconciliation to supported
source Process facts, with the original route/no-start and independent
quiescence evidence (never infer from missing claims), then broader
reviewed driver and Job/Graph/extension qualification. Phase 3 remains
underway.


### 3eb2da22 — Reconcile original foreground source Process Runs from exact custody evidence

- Commit: 3eb2da2280dd1f2860e1303d64297e0710d7e93f
- Parent: 8bcdb13b294b669b8a47e7c4f27c0e2758f3b5e6
- Tree: 5021b46772c2bd94ac569dfd1766d07184a31256
- Paths in signed cut (8):
  - .agents/docs/CURRENT_HANDOFF.md
  - .agents/plans/dl200-unified-jobs-agent-events-2026-11-20/TODO.md
  - crates/aw-store/src/lib.rs
  - crates/aw-store/src/sandbox_owner.rs
  - crates/aw-store/src/sandbox_owner/effects.rs
  - crates/aw-store/src/sandbox_owner/effects/journal.rs
  - crates/aw-store/src/sandbox_owner/effects/journal/run_recovery.rs
  - src/agent_lifecycle.rs

**Original signed implementation record (verbatim; historical):**

## Latest local implementation delta — 2026-11-26: original Process Run/Input/queue reconciliation

Parent `8bcdb13b294b669b8a47e7c4f27c0e2758f3b5e6` (source-aware foreground
Process Job dispatch). Published AW main remains `7b92686`. L5, clean at
entry; Store v60, Git recovery v4 and product 0.15.0 unchanged.

- Generalize the existing bounded original Run intent scan and logical
  reconciliation transaction, not a second Process recovery owner.
  `SessionStore::reconcile_source_turn` returns `SourceTurnReconciliation`
  with the same fields as the original native result (compatibility alias
  `NativeTurnReconciliation`). The existing native-only API/CLI keeps its
  narrow original route and Git-layout restrictions. The source entry
  admits only the exact original local trusted-host native set or one
  fixed foreground Process constructor (`ProcessSourceV1`, exact bash/
  pwsh/powershell operation); no mixed route/shell name, revised intent,
  unmarked Process, generic Job/Graph or extension promotion. Process
  layouts must be nonempty; claimed effects retain the complete original
  versioned binding digest, Sandbox and DriverKey checks. No current
  physical driver lookup or grant required for this logical disposition.
- Exclusive Store restart without a claim uses the same intent scan.
  Positive original `ProcessSourceV1` gate proves that the OS launch
  cannot precede the original claim transaction. Missing claim alone
  proves nothing: reject contradictory source lease, quiescence/release
  or successful original ToolFinished. This is no-start of the source
  effect, not a claim that no transient Job metadata ever existed.
  Preserve native legacy *claimed* release compatibility; legacy
  unmarked no-start and unmarked Process remain held.
- Claimed effects require each existing exact positive release, including
  claimed no-spawn. A quiescence fact is not a substitute for release:
  consume it through `recover_source_process`/original source-effect
  settlement before whole-Run reconciliation; no synthesis or new
  physical proof. All Process intents count toward original possible
  effect/hazard, even read-only source grants. Recheck previous stopped/
  fenced exclusive owner, Store scope, direct original owner Input and
  authority segment, current Agent/Project writer and immutable layout,
  exact terminal attached Run. Retire only that Run's hazard, Input and
  accepted queue fact in one transaction, then original encrypted
  payload. Preserve original Turn, paid/provider receipts and uncertainty,
  Sandbox revision, other hazards and pending Inputs. Idempotent replay.
- Extend actual Actor lifecycle fixture, real fixed-command source driver
  and original Job runtime (no fake journal events). Lose Actor at actual
  ToolStarted ACK before claim and at actual ToolFinished ACK after the
  Process completed/reaped and its independent quiescence was committed,
  before the release hook. Reopen exclusive Store, unclaimed case without
  source-driver registry. Native-only reconciliation refuses both; physical
  recovery refuses unclaimed; claimed whole-Run recovery refuses until
  exact Process release consumes prior quiescence, with no new physical
  driver lookup. Then exact logical reconciliation, immutable failed
  Run/Interrupted or Succeeded original tool record, Inspected Input and
  queue, exact replay, unchanged Git index and later pending Input.
  Previous actual strict-containment no-spawn/success fixture remains.
  Fixture fixes only: choose normal priorities consistent with existing
  four-urgent fairness cap and explicitly release the temporary Git
  resolver before reopening its Store. No queue/owner-lock changes.

Validation (L5, locked/offline final source): Actor lifecycle 3/3
(15.62s, four deliberate caught Actor losses).
Host native/Process 2/2 (7.45s), native executable 1/1 (34.78s, both
Git layouts), Store Sandbox owner 4/4 (2.70s). Initial integration
filter matched zero tests; corrected to the actual Store library owner
suite. Strict all-feature/all-target affected Clippy, durable/minimal
all-target checks (existing feature-specific dead-code warnings), actual
CLI version/help and scoped fmt/diff passed. Full workspace, pinned Nix
and other native platforms not repeated.

Scope: exact direct embedding-host source Process route only. Original
proof is trusted, not inferred from direct Unix group absence or missing
PID. Actual OS loss inside arbitrary Process effects, unqualified driver
containment, general Job/Graph/extension dispatch, participant/shared/
forked admission and broader Run hazards remain held. Git-backed fixture
qualified on L5; other physical layouts/platforms not independently
qualified. No new CLI command or frozen 017 promotion.

Next: broaden reviewed source-aware Process/Job/Graph and extension
dispatch only with the actual independent containment/authority contracts;
then remaining Vault projection and host RPC/retention gates. Phase 3
remains underway.


### b41d1507 — Compose fixed native and foreground Process source routes in one Agent

- Commit: b41d1507cdc8147254bf723936c1d8708f5d9ee5
- Parent: 3eb2da2280dd1f2860e1303d64297e0710d7e93f
- Tree: c8c02623c11f4ce9bae5563cccb2359e8f3097db
- Paths in signed cut (8):
  - .agents/docs/CURRENT_HANDOFF.md
  - .agents/plans/dl200-unified-jobs-agent-events-2026-11-20/TODO.md
  - crates/aw-host/src/source_git.rs
  - crates/aw-host/src/source_process/job.rs
  - crates/aw-store/src/sandbox_owner/effects/journal/run_recovery.rs
  - crates/aw-store/src/sandbox_owner/execution.rs
  - crates/aw-tools-adapter/src/lib.rs
  - src/agent_lifecycle.rs

**Original signed implementation record (verbatim; historical):**

## Latest local implementation delta — 2026-11-26: mixed direct native/Process source execution

Parent `3eb2da2280dd1f2860e1303d64297e0710d7e93f`, independently verified
published AW main. Dotlink main `85ceccc1` was also confirmed published;
tracking refs synchronized and both complete worktrees clean at entry.
L5 only. Store v60, Git recovery v4 and product 0.15.0 unchanged.

- Remove the artificial native-only versus Process-only split for the
  qualified direct source route. The adapter's original fixed native and
  foreground Process registration paths share one
  `configure_fixed_sources` helper. `configure_source_tools` explicitly
  selects both, with exact marked native routes and at most one fixed
  foreground Process constructor in the same original Agent registry.
  No ambient filesystem root, executable fallback, dynamic router,
  background/interactive/wake/Graph or control grant. The ordinary local
  tool configuration remains independent. Mixed source tools use a serial
  tool-policy ceiling (including reads) and the same root-free one-node Job
  runtime. The original complete source barrier, claim-before-effect gate
  and Process launch fence remain authoritative.
- `GitNativeSourceHost::build_execution_with_process` composes the
  original native route and registered typed Process driver from the
  same SandboxDriver registry and independent Git approval. The base
  identity and all approved Git materializations are verified in the
  shared live execution fence, reusing the native-only fence. Both
  routes use the original Agent binding, ToolBindingAuthority, post-
  ToolFinished settlement hooks, complete source authority and original
  claim/release owner. No extra source grant, registry or runtime.
  The Process driver still owns its actual containment and independent
  quiescence proof; shared Git identity approval is not OS isolation.
- `SandboxExecution` permits mixed direct selection only with exact
  `NativeSourceV1` and `ProcessSourceV1` trusted-local bindings and at
  most one shell operation. Native-only historical binding compatibility
  retained. Extend the existing bounded intent scan and original
  `reconcile_source_turn` transaction to both marked routes in one Run.
  Require original positive releases or exact unclaimed no-start per
  effect, complete original versioned source digest for claims, exact
  original native driver and Git layout when native intents participate.
  Reject mixed unmarked native intents, changed shell name, revised
  intent, generic Graph/Job and legacy Process. The native-only API/CLI
  still refuses Process Runs. No new schema, effect owner or recovery
  identity.
- Extend the existing real Actor/Store/Job lifecycle fixture with one
  mixed Run: native read, actual reviewed fixed Process, then lose the
  Actor at the original write ToolStarted ACK before claim. Verify both
  completed receipts and source releases, actual Process stdout/file,
  original Git index, absent final write, runtime retirement, exact
  restart without a source driver registry, released per-effect replay
  without inspection, 2 source releases + 1 unclaimed no-start, atomic
  hazard/Input/queue disposition and immutable original Turn. Later
  pending Input untouched until its normal dispatch. Mixed selection
  without live grant, with batch, or with another shell refused.
  Previous native/Process-only interruption and executable fixtures kept.

Validation (L5, locked/offline, final source): Actor lifecycle 3/3
(16.45s, five deliberate caught Actor losses), adapter library 259/259
(1.41s).
Host native/Process 2/2 (6.73s), Store Sandbox owner 4/4 (2.28s),
native executable 1/1 (34.45s, ordinary and linked layouts). Strict
affected all-feature/all-target Clippy, durable/minimal all-target
checks (existing feature-specific dead-code warnings), actual CLI
version/help and scoped fmt/diff passed. Full workspace, pinned Nix
and other native platforms not repeated.

Scope: qualified direct Git-backed native + one foreground Process
embedding-host composition. The test driver is a reviewed fixed-command
fixture; not arbitrary shell containment. General multi-node Graph,
background/interactive and extension execution need their own exact
original node/effect custody and independent physical authority.
No arbitrary shell CLI, strong Unix backend, shared/forked/participant
scope or frozen 017 promotion. No implicit driver replacement or schema
migration.

Next: extend the original Job/Graph and extension dispatch using exact
node-level source custody, rather than aliasing an outer ToolStarted
claim across multiple node effects; qualify the actual containment
driver and then remaining Vault projection/host RPC/retention gates.
Phase 3 remains underway.


### d10ab7b5 — Bind foreground native Graph nodes to exact source custody

- Commit: d10ab7b5033f25524aca30961ca464c3f5f3d16d
- Parent: b41d1507cdc8147254bf723936c1d8708f5d9ee5
- Tree: 9674a4e129dbe4d74e84dffa19e1a1576a2b11c1
- Paths in signed cut (21):
  - .agents/docs/CURRENT_HANDOFF.md
  - .agents/plans/dl200-unified-jobs-agent-events-2026-11-20/TODO.md
  - crates/aw-agent-core/src/control.rs
  - crates/aw-agent-core/src/tool.rs
  - crates/aw-host/src/source_authority.rs
  - crates/aw-host/src/source_filesystem.rs
  - crates/aw-host/src/source_git.rs
  - crates/aw-store/Cargo.toml
  - crates/aw-store/src/sandbox_owner/effects.rs
  - crates/aw-store/src/sandbox_owner/effects/journal.rs
  - crates/aw-store/src/sandbox_owner/effects/journal/node.rs
  - crates/aw-store/src/sandbox_owner/effects/journal/run_recovery.rs
  - crates/aw-store/src/sandbox_owner/execution.rs
  - crates/aw-tools-adapter/src/job_host.rs
  - crates/aw-tools-adapter/src/job_runtime.rs
  - crates/aw-tools-adapter/src/job_tools.rs
  - crates/aw-tools-adapter/src/lib.rs
  - crates/aw-tools-adapter/src/native_filesystem.rs
  - crates/aw-tools/src/filesystem/job.rs
  - crates/aw-tools/src/filesystem/job_manager.rs
  - src/agent_lifecycle.rs

**Original signed implementation record (verbatim; historical):**

## Latest local implementation delta — 2026-11-26: exact foreground native Graph node source custody

Parent `b41d1507cdc8147254bf723936c1d8708f5d9ee5` (mixed direct native/Process
composition); published AW main `3eb2da2280dd1f2860e1303d64297e0710d7e93f`,
dotlink main `85ceccc1088e201c98c994a46a68834440eeab32`. L5 only; Store v60,
Git recovery v4 and product 0.15.0 unchanged.

- The original JobManager mints an exact immutable `RunningNode` from its
  sealed task, node plan and actual Running transition. `NodeExecutionBinding`
  records the original Job ID, run/graph/plan identity, coordinate and
  Running sequence; no new Job owner or scheduling ledger. Reuse the original
  task-run hash in recovery. Original native results, result retention and
  the JobManager terminal commit callback remain authoritative.
- `NativeGraphSourceV1` identifies the exact fixed local `batch` constructor.
  `configure_source_graph` and `GitNativeSourceHost::build_execution_with_graph`
  select explicit graph-eligible native peers and the same source route,
  complete Git approval and Agent registry; the root-free runtime has no
  ambient filesystem fallback. One foreground Graph, serial node ceiling,
  no Process, Remove, nested, background, interactive, wake or dynamic route.
  Both original constructor and peer binding/Actor grants are checked together
  under the existing publication and Actor locks at source admission; custom
  gates without combined authority support fail closed. Ordinary local Batch
  and existing fixed direct routes retain their own behavior.
- Extend original source-effect custody (not a new journal/table): an outer
  `ToolStarted` at sequence S owns the constructor, and each actual node at N
  uses `source-tool:S:N` with exact immutable node identity. Validate the
  original Graph/task, actual plan, peer binding, constructor and original
  writer/sandbox/driver; all sibling claims must belong to one Job. The full
  approved named source set is required, read-only for reads. The original
  native worker records positive physical quiescence and retains the source
  barrier. The JobManager's actual terminal persist callback consumes that
  proof with the exact node transition, advances the Sandbox revision when
  appropriate and releases the barrier in one Store transaction before the
  local terminal projection. Unknown or rejected settlement never promotes
  a successful effect or permits replay. Direct source-effect encoding and
  settlement remain backward compatible.
- Startup and `reconcile_source_turn` use the original bounded Run intent
  scan and atomic hazard/Input/queue disposition. Count each original
  Graph node separately, with positive releases or claim-gated no-start;
  skipped/unclaimed coordinates must have no contradictory custody. Reject
  unmarked/legacy or Process-containing Graphs, changed plans/Job identities,
  and incomplete/foreign evidence. The native-only API remains narrow.
  `sandbox_recover_recorded_graph_node` consumes only exact previously
  recorded quiescence after original outer logical closure (or replays an
  already released node); does not invent a missing node terminal or inspect
  physical artifacts. A claimed node lacking positive proof stays held.
- Real Actor/Store/Job regression adds three cuts to the previous grouped
  fixture: loss after outer intent before any node claim (four no-start);
  loss after actual read/write/read and conditional skip (three releases,
  one no-start); and refusal of the actual second node settlement callback
  after physical write/quiescence (foreign coordinate rejected, original
  proof retained, whole-Run recovery refuses until node proof is consumed).
  Reopen the Store, verify physical files and unchanged Git index, immutable
  original Turn, exact release/recovery replay, one writable revision advance,
  retire only original Input/queue, leave later pending Input for its actual
  dispatch. No synthesized execution facts. Earlier native/Process/mixed cuts
  remain in the same regression.

Validation (L5, locked/offline, final source): Actor lifecycle 3/3
(21.99s; eight deliberate caught Actor losses across the grouped fixture),
adapter library 259/259 (1.38s), binding authority 6/6, Host native/Process
2/2 (6.18s), standalone Store Sandbox owner 4/4 (2.11s), native executable
1/1 (35.37s, ordinary and linked layouts). Strict affected all-feature/all-target
Clippy passed after simplifying the binding comparison. Standalone Store
initially lacked the new shared Graph types; explicitly enable only the
required `aw-tools` batch/durable features. Standalone Store and CLI
durable/minimal all-target checks passed (existing profile-specific dead-code
warnings), actual CLI version/help and scoped fmt/diff passed.

One broader JobManager qualification failure: `aw-tools` filesystem::job
88 passed, 1 failed; `worst_case_compact_job_status_fits_control_plane_bound`
renders 8,458 bytes for 64 Process nodes against the existing 8,192-byte
control-plane bound. Neither its fixture nor rendering/runtime-admission
path changed in this slice; the parent was not separately executed. Keep
the assertion and existing limit intact; correct the projection/budget
contract before broader Job qualification. Total distinct test cases in
these runs: 363 passed, one failed. Full workspace, pinned Nix, and other
platforms not repeated.

Scope: qualified fixed foreground native Graph embedding-host route, with
serial nodes and exact recorded-proof recovery only. No independent physical
artifact recovery for a Graph node without positive quiescence yet; no
Process-containing Graph, arbitrary shell containment, background/interactive
or extension promotion. Faulted actual callback and Actor-task losses, not
OS process death inside arbitrary filesystem effects. No schema migration,
new public CLI Graph route or frozen 017 changes.

Next: resolve the compact Job status size-bound failure without dropping
required evidence or silently widening existing control budgets. Then
driver-specific independent physical recovery for the original Graph
node using the existing native artifact owners (without inventing a node
terminal), then Process nodes under the reviewed containment and combined
source/constructor/peer authority contracts; later Vault and remaining host
RPC/retention gates. Phase 3 remains underway.


### 148b127c — Recover exact native Graph artifacts and bound compact Job status

- Commit: 148b127c1d18ac73805415d316c81882192b6c5d
- Parent: d10ab7b5033f25524aca30961ca464c3f5f3d16d
- Tree: 0ac04f660b627ac008fa8865f9662b6777143ee7
- Paths in signed cut (14):
  - .agents/docs/CURRENT_HANDOFF.md
  - .agents/plans/dl200-unified-jobs-agent-events-2026-11-20/TODO.md
  - crates/aw-host/src/source_git.rs
  - crates/aw-store/src/lib.rs
  - crates/aw-store/src/sandbox_owner.rs
  - crates/aw-store/src/sandbox_owner/effects.rs
  - crates/aw-store/src/sandbox_owner/effects/journal.rs
  - crates/aw-store/src/sandbox_owner/effects/journal/node.rs
  - crates/aw-tools/src/filesystem/job_manager.rs
  - crates/aw-tools/src/filesystem/runner.rs
  - src/agent_lifecycle.rs
  - src/main_full.rs
  - src/native_source_recovery.rs
  - tests/native_source_rpc.rs

**Original signed implementation record (verbatim; historical):**

## Latest local implementation delta — 2026-11-26: exact native Graph physical recovery and compact Job status

Parent `d10ab7b5033f25524aca30961ca464c3f5f3d16d`. Published AW main
`3eb2da22`; dotlink main `85ceccc1`; frozen release `576d0a1a`.
L5 only; clean at entry. Store v60 and product 0.15.0 unchanged.

- Fix the prior 64-node compact Job status overflow without widening
  the 8 KiB control/result minimum. The shared Process status detail
  reports affected streams as `truncated=stdout|stderr|stdout,stderr`
  and `incomplete=stdout|stderr|stdout,stderr` (omitted when neither).
  Retain original exit/signal, semantic stop and Graph status. The full
  typed terminal and direct ShellNode result retain the exact prior
  counts and boolean fields. Format into one String. Strengthen the
  original assertion with distinct maximum-length signed signals,
  longest semantic stop reason and both stream flags; verify every
  coordinate and its evidence still fit. Shared Job 89/89, runner 4/4
  passed, resolving the previous one failure.
- One original recovery transaction handles direct tool effects and
  exact native Graph coordinates. Existing recorded-only Graph recovery
  delegates to the same owner without an inspector. New
  `sandbox_recover_graph_node_exact` checks original immutable Graph,
  task/Job binding and sealed node/coordinate, driver, actor/site,
  requested effect and exact bound Sandbox before replay/inspection.
  `SandboxToolRecovery` carries the actual original outer records and
  optional `SandboxGraphNodeRecovery` (binding, native tool, arguments);
  no fabricated peer ToolRecord, new node transition or history. Fresh
  proof may settle a claimed node, not assert no-start. Existing release
  or positive proof replays without a physical inspector. Absent proof
  remains held unless the independently authorized inspector succeeds.
- Reclaim the existing whole original named-source barrier before
  inspection. Final release rechecks the original claim and closed
  outer logical boundary, complete original binding digest and current
  Sandbox; record positive quiescence with the actual recovery actor
  and original node release, advance writable revision, retire the
  exact barrier in one transaction. Failure/Unknown holds custody.
  Reuse the existing native worker's proof/commit and Job callback's
  release helper. Private recovery settlement alone can close a node
  with missing callback; the public live lease still refuses positive
  Graph settlement outside the original node callback. No change to
  direct release encodings, schema, Run
  owner or broader hazard/queue disposition.
- `GitNativeSourceResolver::recover_configured_graph_node` uses the same
  actual native/Git driver, independently approved checkout/backing
  pins and original artifact namespace as direct recovery. Keep proof
  guard and verified materializations through the original release.
  Existing `native-source-recover` accepts explicit private approval
  v3 with 1-based `node` coordinate (ordinary or linked); v1/v2 direct
  approvals remain exact, no node selector. No general Graph activation
  or native-turn-reconcile scope expansion.
- Existing grouped real Actor regression adds a fourth Graph cut. A
  deliberately unresolved Stage reservation in the real private
  artifact registry prevents positive quiescence on the actual node
  write. Lose Actor after the original interrupted outer receipt,
  reopen Store, keep later Input pending. Reject recorded-only
  recovery, wrong effect on released sibling, fresh false no-start,
  and wrong physical checkout identity; preserve artifact, revision
  and Run hazard on refusal. Real configured Git inspector cleans
  only registered Stage, leaves unowned lookalike, actual write and
  Git index intact, commits one positive source revision/release.
  Exact replay does not inspect; whole-Run reconciliation preserves
  original immutable Turn, releases original hazard/Input/queue only.
  Original native/Process/mixed/Graph proof-only cuts retained.

Validation (L5 locked/offline): shared Job 89/89 and runner 4/4;
Actor lifecycle 3/3 (24.65s final, nine deliberate caught Actor losses).
Adapter 259/259 (1.38s), Host native/Process 2/2 (6.19s final).
Standalone Store Sandbox owner 4/4 (2.05s final), actual native
executable 1/1 (35.42s final, ordinary and linked layouts, v3 selector
refuses direct tool). Strict affected all-feature/all-target Clippy,
durable/minimal all-target checks (existing feature-specific warnings),
actual CLI version/help and scoped fmt/diff passed. 362 distinct
selected tests passed. Full workspace/pinned Nix/other platforms
not repeated.

Scope: fixed serial foreground native Graph; physical inspection
requires original independent private layout/artifact authority and
permanent worker quiescence. Fixture fault at Stage boundary + Actor
loss, not actual OS crash inside arbitrary native mutation. Positive
Graph physical recovery qualified in the embedding host; CLI v3
selector is separately checked against direct recovery. Other physical
layouts/platforms, Process Graphs, arbitrary shell containment,
background/interactive and extensions remain unqualified.
No push, pin change or frozen 017 modification.

Next: qualify Process nodes in the original foreground Graph under
combined constructor/peer authority and the existing actual receipt/
independent quiescence proof. Keep per-node claims, exact recovery
selection and original Job transitions; no ambient shell fallback.
Then remaining Vault projection, production containment/host RPC
and retention gates. Phase 3 remains underway.


### 0f9807f4 — Bind registered foreground Process Graph nodes to original source custody

- Commit: 0f9807f41456f9a29817de4a18fbf304da6417a5
- Parent: 148b127c1d18ac73805415d316c81882192b6c5d
- Tree: 17753c8660ed8228a26c96a8f279bfce786753d7
- Paths in signed cut (18):
  - .agents/docs/CURRENT_HANDOFF.md
  - .agents/plans/dl200-unified-jobs-agent-events-2026-11-20/TODO.md
  - crates/aw-agent-core/src/tool.rs
  - crates/aw-host/src/source_authority.rs
  - crates/aw-host/src/source_git.rs
  - crates/aw-host/src/source_process.rs
  - crates/aw-host/src/source_process/job.rs
  - crates/aw-store/src/sandbox_owner/effects.rs
  - crates/aw-store/src/sandbox_owner/effects/journal.rs
  - crates/aw-store/src/sandbox_owner/effects/journal/node.rs
  - crates/aw-store/src/sandbox_owner/effects/journal/run_recovery.rs
  - crates/aw-store/src/sandbox_owner/execution.rs
  - crates/aw-tools-adapter/src/job_host.rs
  - crates/aw-tools-adapter/src/job_tools.rs
  - crates/aw-tools-adapter/src/lib.rs
  - crates/aw-tools-adapter/src/native_filesystem.rs
  - crates/aw-tools-adapter/src/process.rs
  - src/agent_lifecycle.rs

**Original signed implementation record (verbatim; historical):**

## Latest local implementation delta — 2026-11-26: registered foreground Process Graph nodes

Parent `148b127c1d18ac73805415d316c81882192b6c5d`; last verified
published AW main `3eb2da22`, dotlink main `85ceccc1`, frozen release
`576d0a1a`. L5 only, scoped clean at entry. Store v60, product 0.15.0
and Git recovery v4 unchanged.

- Add exact `ProcessGraphSourceV1` trusted-host constructor route,
  distinct from original native-only `NativeGraphSourceV1` so saved
  native-only intents can never be reinterpreted as Process. Shared
  marker/peer predicates enforce exact native or Process binding.
  `GitNativeSourceHost::build_execution_with_process_graph` requires
  explicit batch selection, at least one eligible native peer and one
  registered foreground shell constructor. Reuse the same independent
  Git approval, typed driver, original Agent registry, source fence
  and root-free JobRuntime. The source Graph executor extends the
  original native operation route: one actual route object, not two
  unrelated executors. No ambient shell/filesystem fallback, nested,
  background, interactive, wake, dynamic router or additional controls.
  Native-only Graph and direct native+Process builders stay narrow.
- The existing JobHost seals constructor+peer authority in each Graph
  plan, keeps direct Process task authority distinct in the same
  runtime, and supplies the original RunningNode, exact constructor
  and peer snapshots to the registered source Process executor.
  `SourceProcessGraphNode` is a borrowed observation of the original
  owner. Original streams, deadline, PipeProcess spawn/reap/terminal
  facts and JobManager result retention stay authoritative. Source
  worker defers positive physical proof against its actual original
  node or direct intent. The original ShellNode terminal persist
  callback consumes that exact proof/release before local terminal
  projection; missing proof yields Unknown, not success. Keep full
  receipt metadata and existing ordinary local behavior.
- Use the existing atomic combined ToolBinding/Actor Envelope fence
  for both claim and the final one-shot physical launch. Source Process
  also watches the constructor grant as well as peer withdrawal.
  Store checks the immutable constructor, actual sealed Graph/task/
  coordinate/plan, exact source/driver, complete named binding set and
  original writer. Reuse the exact admitted intent at final spawn
  (not a second claim); native driver cannot own Process node and vice
  versa. All Process nodes of one Graph use the same original shell
  route and DriverKey. No schema/ledger addition. Keep serial Graph
  width and direct source tool ceiling.
- Generalize original Graph recovery view's tool to shared NodeTool
  (native or Process), still actual outer ToolRecords; never synthesize
  peer receipts. Original bounded Run scan accepts direct Process and
  marked mixed Graph in the same Run only with one shell operation;
  native-only marker rejects Process. Claim-gated no-start and exact
  per-node release remain required. `recover_source_process_graph_node`
  takes `SourceGraphNodeRecoveryTarget` (constructor+coordinate) and
  exact original driver/Sandbox/Process selector; existing recorded
  proof/release replays before registry lookup. Fresh inspection needs
  actual registered typed driver with matching operation and
  independent permanently quiescent scope; proof guard held through
  existing atomic source release, no new node terminal/history.
  Native physical inspector cannot consume a Process node. Whole
  Run hazard/Input/queue reconciliation remains separate.
- Extend real grouped Actor lifecycle fixture with three mixed Graph
  cuts: actual direct Bash then native read, real registered Process,
  native read and conditional skip in same original Turn (two
  writable revision advances, exact two stream counts and retained
  exit); strict closed-descendant refusal before spawn with exact
  claimed no-start; actual reaped reviewed builtin-only Process
  whose independent driver proof is deliberately withheld, restart
  and typed independent recovery with original checkout pins.
  Wrong native sibling/absent registry refused, positive release
  replay requires no implementation. Whole Run held until missing
  proof consumed, then only original Input/queue retired, unchanged
  immutable Turn/Git index, later pending Input dispatched once.
  Prior direct/native Graph/artifact fault cuts remain. First fixture
  attempt used native Workspace mode, correctly denied shell; select
  explicit Trusted fixture mode, no production permission change.

Validation (L5, locked/offline final source): Actor lifecycle 3/3
(33.52s; twelve deliberate caught Actor losses in the grouped fixture),
adapter library 259/259 (1.39s), binding authority 6/6, Host native/
Process 2/2 (6.29s), standalone Store Sandbox owner 4/4 (2.17s),
shared Job 89/89, Process projection 4/4, native executable 1/1
(34.47s, ordinary and linked layouts). Strict affected all-feature/
all-target Clippy, durable/minimal checks (existing profile-specific
dead-code warnings), actual version/help and scoped fmt/diff passed.
368 distinct selected tests passed. Full workspace, pinned Nix and
other native platforms not repeated.

Scope: fixed serial foreground Graph on qualified Git embedding-host
route. Actual reviewed builtin-only fixture proves receipt/custody
composition, not arbitrary shell or kernel descendant containment.
Strict Unix containment still refuses before spawn. The withheld-proof
test retains actual observed reap in fixture memory, independent
approval and fixed no-descendant semantics; not an arbitrary OS-crash
proof. Combined authority revalidation and watch implemented; no
separate arbitrary live-revocation/escape qualification. No public
Graph activation CLI, dynamic extension, shared/forked/participant
scope, pin change or frozen release modification.

Next: provider-specific Vault projection through these original
source-aware Process/Graph owners (actual independently held file/
env/socket capability and protected disclosure), general reviewed
physical containment and extension dispatch, then remaining
production Sandbox/Vault host RPC and retention gates. Phase 3
remains underway.


### 34ebeb28 — Project provider-selected signing proofs through original Process Graph runtime

- Commit: 34ebeb284e7587fd3f190e80b9d388504e135ea7
- Parent: 0f9807f41456f9a29817de4a18fbf304da6417a5
- Tree: 31b0324377279d05c4e4adb3a61a4977ffeb5794
- Paths in signed cut (9):
  - .agents/docs/CURRENT_HANDOFF.md
  - .agents/plans/dl200-unified-jobs-agent-events-2026-11-20/TODO.md
  - crates/aw-host/src/source_git.rs
  - crates/aw-host/src/source_process.rs
  - crates/aw-host/src/source_process/job.rs
  - crates/aw-store/src/sandbox_owner/effects.rs
  - crates/aw-store/src/vault_grants.rs
  - crates/aw-store/src/vault_signing.rs
  - src/agent_lifecycle.rs

**Original signed implementation record (verbatim; historical):**

## Latest local implementation delta — 2026-11-26: provider-selected signing proof in original Process/Graph runtime

Parent `0f9807f41456f9a29817de4a18fbf304da6417a5`, independently
verified published AW main at preceding push. Dotlink main `85ceccc1`, frozen
release `576d0a1a`; all clean at the preceding push. L5 only.
Store v60, product 0.15.0 and Git recovery v4 unchanged.

- Connect the existing concrete local SigningVaultProvider (dedicated
  encrypted LocalSecretStore) derived Env proof to the registered
  foreground Process driver/Job owner. New explicit host-only
  `SigningProcessProjection::new` selects a typed live provider handle
  and fixed named entry/scope/grant revision/challenge; validate bounds
  and exact registry/Env kind. Selection does not confer authority.
  `SourceProcessHost::with_signing_projection` and
  `GitNativeSourceHost::build_execution_with_signing_process`
  (`SigningSourceProcess` typed driver + projection) compose the
  existing root-free original Agent and source-aware runtime. Batch
  must be explicitly selected for Graph nodes; the same fixed route
  also handles direct Process calls. Ordinary routes retain behavior.
- Require driver opt-in via `prepare_with_signing_proof` (default
  refusal). The registered driver must enforce its independent
  physical policy and reviewed proof-consumer/result-disclosure
  contract. Driver preparation receives only host-selected metadata/
  challenge, never a derived proof or key. The selected provider
  identity/revision/entry/scope/challenge/grant participate in the
  existing in-memory sealed runtime binding, not a new receipt or
  persisted secret. No model-provided entry/target/key/credential
  selection, no raw secret export, no ordinary fallback on denial.
- Reuse the original `signing_projection`, `run_fenced_source_process`,
  actual one-shot SpawnOnce, original Process receipt, Job streams,
  source lease and direct/Graph terminal callback. The concrete
  provider guard and existing current Sandbox/Actor/ToolBinding/
  Store writer/complete source claim + VaultGrant gate remain held
  across derived HMAC and synchronous OS spawn. Only the provider
  reserved AW_VAULT_SIGNING_PROOF value is inserted; collision or
  stale/missing provider decision refuses before spawn. The Store
  Vault projection seam now also requires actual Process peer
  authority (not native or host-origin arbitrary effect). Selection
  validation uses the existing exact opaque Vault identity rules.
  No change to the existing effect-bound HMAC encoding, key custody,
  source effect identity, recovery facts or durable schema.
- Real Actor/Store/Job grouped regression adds three signed-projection
  cuts: provider rotation after route installation/activation with
  stale original grant, prepared reserved environment collision,
  then valid proof-bearing direct Process and mixed native/Process
  Graph in the same original Turn. The reviewed fixed Bash builtins
  require a 64-character lowercase hex proof and emit/write only
  approved nonsecret outputs. Each case uses actual separate
  encrypted provider custody and explicit Agent attach. Wrong
  provider registry refused. Denied projections never start and
  have exact claimed no-start releases without writable revision
  advance. Valid direct+Graph writes advance revision twice; actual
  output metadata, original history, Git index, source/queue recovery
  and later pending Input preserved. Original native, Process and
  Graph physical recovery cases retained. Existing lower finite/
  interactive signing tests remain unchanged. No new grant migration.

Validation (L5, locked/offline final source): Actor lifecycle 3/3
(40.88s; fifteen deliberate caught Actor losses in grouped fixture),
Host source Process 2/2 (6.26s), standalone Vault signing 2/2 (1.24s),
Sandbox owner 4/4 (2.15s), adapter library 259/259 (1.38s), native
executable 1/1 (34.02s, ordinary and linked layouts). Strict affected
all-feature/all-target Clippy, durable/minimal checks (existing profile
dead-code warnings), actual version/help and scoped fmt/diff passed.
271 distinct selected tests passed. Full workspace, pinned Nix and
other native platforms not repeated.

Scope: real local provider-specific derived Env proof on explicitly
reviewed registered Process and serial foreground Graph embedding
host. No arbitrary shell authorization, byte-level taint, raw secret
file/env or socket capability, provider-wide mount, generic credential
export or public default Graph activation. The proof is materialized
in the reviewed child environment; no retroactive erasure/instant
revocation or relying-service freshness claim. Fixed fixture asserts
safe proof consumption, not arbitrary output declassification.
Underlying general Unix descendant containment remains fail-closed.
No publication, pin change or frozen release mutation.

Next: qualify actual file/socket capability projection using a concrete
provider and protected reserved integration point, with exact lifetime/
retirement under the existing Process owner (no caller-supplied path,
raw secret without disclosure ceiling, independent second lifecycle,
or new mount convergence shortcut). Complete protected disclosure and
provider-specific production dispatch, then remaining physical
containment/extension, host RPC and retention gates. Phase 3 underway.


### 7be6b9ef — Project anonymous Vault file and socket proof capabilities through original Process owner

- Commit: 7be6b9ef59d3fe07f9c6b6f427570699ae57610f
- Parent: 34ebeb284e7587fd3f190e80b9d388504e135ea7
- Tree: b5d8346ce48b3e477c9d23707b28226384a3e600
- Paths in signed cut (11):
  - .agents/docs/CURRENT_HANDOFF.md
  - .agents/plans/dl200-unified-jobs-agent-events-2026-11-20/TODO.md
  - crates/aw-host/src/source_process.rs
  - crates/aw-host/src/source_process/job.rs
  - crates/aw-platform-unix/src/lib.rs
  - crates/aw-platform-unix/src/process_projection.rs
  - crates/aw-process/src/lib.rs
  - crates/aw-store/src/lib.rs
  - crates/aw-store/src/sandbox_owner/effects.rs
  - crates/aw-store/src/vault_signing.rs
  - src/agent_lifecycle.rs

**Original signed implementation record (verbatim; historical):**

## Latest local implementation delta — 2026-11-27: anonymous Vault file/socket proof capabilities

Parent `34ebeb284e7587fd3f190e80b9d388504e135ea7`; published AW main
`0f9807f4` at preceding push, dotlink main `85ceccc1`, frozen
`576d0a1a`. L5 only, scoped clean at entry. Store v60, product 0.15.0,
Git recovery v4 and frozen release unchanged.

- Linux platform primitive `install_child_read_capability` owns an
  anonymous kernel read capability in the original one-shot Command.
  File uses non-executable sealed memfd (write/grow/shrink/seal seals,
  MFD_NOEXEC_SEAL; unsupported kernel fails closed), rewound to start,
  exposed through the child's /proc/self/fd/N. Socket uses connected
  UnixStream pair, bounded nonblocking producer, read-only consumer,
  queued payload then EOF; no listener or surviving producer. Neither
  creates a named file, socket path, helper Process or second lifetime.
  Kernel-allocated nonstdio descriptor remains close-on-exec in parent;
  owned pre_exec callback clears CLOEXEC only in the exact child.
  Command drop retires parent descriptor on success, refusal, error or
  cancellation. Child ownership remains with actual Process/descendants;
  trusted driver must exclude unauthorized readers/handoffs and prove
  permanent quiescence. No general OS containment promotion.
- Shared Process SpawnOnce adds reserved file/socket insertion and
  reusable environment collision precheck. Original final cancellation/
  deadline/spawn/attachment gate remains sole launcher. Linux only;
  other targets refuse, never fall back to temp paths or ambient env.
  No ordinary path overhead or new dependency. Existing Process
  capture, stop/reap, receipt, Job output and source custody unchanged.
- Existing SigningVaultProvider explicitly advertises File and Socket
  on Linux, alongside existing Broker and Env. Derived proof transport
  selected by `SigningProcessProjection::for_projection`; legacy
  `new` remains Env, old proof encoding unchanged. New kinds have
  separately domain-separated HMAC and sealed runtime identity. Exact
  provider entry, grant revision and actual selected kind rechecked
  inside original Sandbox/Actor/Tool/Store/provider final launch fence.
  No raw key material. Reviewed driver opt-in
  `prepare_with_signing_capability` defaults to original Env behavior,
  refuses File/Socket unless explicitly implemented. The fixed provider
  names are AW_VAULT_SIGNING_PROOF (hex), AW_VAULT_SIGNING_PROOF_FILE
  (child-local sealed file path), AW_VAULT_SIGNING_PROOF_SOCKET_FD
  (connected one-shot input descriptor). File/socket carry 64 hex
  bytes plus newline. All three reserved names checked for collision,
  including non-selected kinds, before materializing the capability.
  Existing direct finite/interactive Env API remains compatible.
- Actual original Process runtime test consumes each anonymous
  capability; verifies parent CLOEXEC and exact parent object retired,
  sealed file read and write/execute refusal, socket payload then EOF;
  late cancellation or unused launch token after materialization
  must retire the original parent object without spawning. Real
  grouped Actor fixture adds four Linux cases: file requested with
  Socket grant refuses; valid direct and Graph sealed-file consumers;
  Socket with reserved Env collision refuses; valid direct and
  Graph connected-socket consumers. Fixed reviewed Bash commands
  emit only approved nonsecret constants, no raw proof/key output
  or persisted named projection. Exact claimed no-start and writable
  revision counts, whole Run recovery, unchanged original history,
  source index and later queued Input. Earlier Env, native and Process
  cases retained.

Validation (L5 locked/offline): real Actor lifecycle 3/3 (52.80s;
nineteen deliberate caught Actor losses), shared Process 9/9, Unix
platform 14/14, Host source Process 2/2 (6.26s), standalone Vault
signing 2/2, Sandbox owner 4/4 (2.07s), adapter library 259/259
(1.38s), native executable 1/1 (34.29s, ordinary and linked layouts).
Initial standalone Vault run found an obsolete universal Socket
unsupported assertion; now verifies Linux-only File/Socket advertisement,
while the actual cross-kind grant refusal is independently tested by
the Actor fixture. No runtime relaxation. Strict affected all-feature/
all-target Clippy, durable/minimal checks (existing profile dead-code
warnings), version and scoped fmt/diff passed. 294 distinct selected
tests passed. Full workspace, pinned Nix and other platforms not rerun.

Scope: qualified concrete derived signing proof, Linux anonymous
file and one-shot connected socket, fixed reviewed direct/foreground
Graph consumers. Socket is a bounded one-shot delivery capability,
not an interactive signing broker/service or arbitrary socket path.
File requires kernel non-executable sealing and visible trusted procfs.
Parent fd closure is factual, not proof of erasure from a child or
arbitrary descendant; independent physical containment and quiescence
still required. No raw secret projection, generic disclosure laundering,
mount convergence, general arbitrary shell or cross-platform support.
Provider rotation governs future materialization, not already-delivered
proof bytes. No retroactive revoke claim.

Next: protected raw Vault/Source disclosure propagation through original
Job/Tool/Run owner and authorized Views; then provider-specific live
broker/socket revocation and production containment/dispatch as required.
Remaining host RPC, extension and retention gates remain. Phase 3 underway.


### 5941d9f9 — Bind protected source and Vault disclosure to original effect custody

- Commit: 5941d9f9cdc5dc9ad7fff51ab7d88d3212cd4d9a
- Parent: 7be6b9ef59d3fe07f9c6b6f427570699ae57610f
- Tree: c9c04c20dde764023f7ac1bea795e92a1d76d38b
- Paths in signed cut (20):
  - .agents/docs/CURRENT_HANDOFF.md
  - .agents/plans/dl200-unified-jobs-agent-events-2026-11-20/TODO.md
  - crates/aw-host/src/source_process.rs
  - crates/aw-host/src/source_process/job.rs
  - crates/aw-store/src/agent_owner.rs
  - crates/aw-store/src/archive.rs
  - crates/aw-store/src/context/mod.rs
  - crates/aw-store/src/history_owner.rs
  - crates/aw-store/src/history_owner/source.rs
  - crates/aw-store/src/lib.rs
  - crates/aw-store/src/multiplayer.rs
  - crates/aw-store/src/sandbox_owner.rs
  - crates/aw-store/src/sandbox_owner/effects.rs
  - crates/aw-store/src/sandbox_owner/effects/journal.rs
  - crates/aw-store/src/sandbox_owner/execution.rs
  - crates/aw-store/src/session_participation.rs
  - crates/aw-store/src/vault_grants.rs
  - crates/aw-store/src/vault_signing.rs
  - crates/aw-store/src/workspace_replica.rs
  - src/agent_lifecycle.rs

**Original signed implementation record (verbatim; historical):**

## Latest local implementation delta — 2026-11-27: protected source/Vault disclosure custody and inherited history

Parent `7be6b9ef59d3fe07f9c6b6f427570699ae57610f`; published AW main
`0f9807f4` at preceding push, dotlink main `85ceccc1`, frozen
`576d0a1a`. L5 only; scoped clean at entry. Store v60, product 0.15.0,
Git recovery v4 and frozen release unchanged.

- `history_owner/source.rs` uses the existing immutable content-addressed
  disclosure DAG and `source_actor_v1` authority root, keyed by the
  original Session with one stable-user maximum audience. No independent
  source/provider share policy has been qualified, so the ceiling is
  deliberately whole-Session and actor-private. Require the sole active
  stable user across the legacy Session audience, Agent branches/ACLs
  and shared draft readers before source-aware activation and again in
  the actual source custody claim transaction. Agent Share, Project
  rights or an earlier history grant cannot widen this ceiling.
- Original direct/Graph claims retain the exact original effect/run
  provenance, complete source binding commitment and immutable manifest
  in the same transaction as the original lease/claim. Separate source
  and optional Vault fact edges share the common authorization root.
  Claims describe potential exposure, including unresolved and factual
  no-start cases, not evidence of success. Existing claims without the
  new fields remain decodable; no retroactive provenance is fabricated.
  History seal and Event publication collect exact claim manifests along
  original Run ancestry, including the active prompt. History forks and
  accepted EventInput dependencies carry the existing DAG references;
  multi-root walks deduplicate shared nodes within existing bounds.
- Existing Session, Agent, participant and draft authorization owners
  enforce the ceiling, including before the earlier-audience replay
  shortcut and at ACL mutation. Whole recipient Session/Agent audience
  is checked for Event delivery. Tree/branch views read authorization
  and content under a common SQLite snapshot. Legacy context-artifact
  transfers, JSONL archive and Workspace replica export cannot yet
  preserve this manifest: protected data refuses those paths rather
  than silently declassifying. Same-user exact history fork remains
  available. No parallel ACL service or schema migration.
- `VaultProcessProjectionClaim` commits to the exact nonsecret provider
  entry, name, scope, grant revision and projection kind before Process
  admission. No challenge, proof, key bytes or descriptor paths enter
  that commitment. Fenced launch must consume that same selection and
  revalidate the existing live provider/grant; an ordinary launch or a
  different otherwise-authorized selection refuses. The registered
  signing Job route and existing finite/interactive signing APIs seal
  the claim. Unfenced admission cannot consume it. Actual Process
  owner, proof transports, terminal/release/reconciliation contracts
  and physical quiescence requirements remain unchanged.
- Actual Actor fixture refuses pre-existing extra Session viewer at
  source activation, permits original private source execution after
  viewer retirement, denies late regrant/export, and retains the exact
  original Turn and protected ceiling in a same-user history fork with
  no source layout. History-manifest owner fixture checks prior history
  grant refusal, unchanged revision, Event reader allow/deny and refusal
  of a recipient with an extra legacy viewer. Host Process fixture
  checks different valid Vault selection and ordinary-launch downgrade
  both factual no-start, then verifies original successful claim contains
  one source fact, one Vault fact and one common authority root. Prior
  native/Process/Graph/Vault recovery and original queued Input cases
  remain exercised.

Validation: L5 locked/offline history owner 5/5 (2.03s), Actor lifecycle
3/3 (53.04s), Host source Process 2/2 (6.27s), native executable
1/1 (35.24s); strict Store/Host/CLI all-feature/all-target Clippy
with -D warnings, durable/minimal all-target checks, scoped rustfmt
and diff check passed. Existing profile-specific dead-code warnings
remain. Full Store all-feature library 272/277 (322.60s), including
the five focused history tests; exactly the five earlier recorded
legacy failures reproduced:

- agent_host::tests::host_agent_state_shell_creates_reads_edits_and_fences_future_admission:
  closed legacy Job Event subscription after DL-200 cutover.
- principal_groups::tests::v38_to_v39_backfills_domain_user_principals_without_changing_handles:
  foreign key constraint during legacy downgrade.
- remote_start::tests::v35_open_migrates_legacy_remote_start_and_agent_exposure_indexes:
  preexisting agent_state_current table.
- remote_view::tests::remote_view_grant_is_reconnectable_only_for_exact_read_identity:
  schema 60 vs obsolete expectation 35.
- remote_view::tests::remote_view_v34_to_v35_migration_preserves_store_identity:
  preexisting policy_admission_current table.

278 distinct selected tests passed; no new failing Store test relative
to the documented prior broad runs. No full-suite-green claim or
unrelated fixture repair. Parent broad suite not independently rerun.

Scope: reviewed derived Env/File/Socket proof consumers and actual new
source-effect claims, conservative stable-actor-only disclosure. No raw
Vault credential projection, generic byte taint, retroactive protection
claim for old unmarked custody, independent external source/provider
share policy, arbitrary participant/extension execution or full data
surface qualification. Exact manifest-preserving legacy transfer and
export, general protected provider metadata/Views and live revocable
broker/socket remain to be implemented. No new listener or containment
backend; one-shot socket remains bounded delivery. Next cut: qualify
provider-owned live broker/socket with exact revocation and metadata
ceiling, then remaining disclosure transport/production dispatch,
reviewed physical containment and Sandbox/Vault host RPC/retention.


### 92aefcbe — Bind live Vault signing broker to original Process lifetime and authority

- Commit: 92aefcbe47f71535ceaf14480665560447759116
- Parent: 5941d9f9cdc5dc9ad7fff51ab7d88d3212cd4d9a
- Tree: 54ae5be0428a3f442493f4ab4ca0dc9410b21347
- Paths in signed cut (17):
  - .agents/docs/CURRENT_HANDOFF.md
  - .agents/plans/dl200-unified-jobs-agent-events-2026-11-20/TODO.md
  - crates/aw-host/src/source_process.rs
  - crates/aw-host/src/source_process/job.rs
  - crates/aw-platform-unix/src/lib.rs
  - crates/aw-platform-unix/src/process_projection.rs
  - crates/aw-process/Cargo.toml
  - crates/aw-process/src/lib.rs
  - crates/aw-process/src/linux_spawn.rs
  - crates/aw-process/src/request_socket.rs
  - crates/aw-store/src/lib.rs
  - crates/aw-store/src/sandbox_owner.rs
  - crates/aw-store/src/sandbox_owner/effects.rs
  - crates/aw-store/src/vault_grants.rs
  - crates/aw-store/src/vault_signing.rs
  - crates/aw-tools-adapter/src/process.rs
  - src/agent_lifecycle.rs

**Original signed implementation record (verbatim; historical):**

## Latest local implementation delta — 2026-11-27: live provider-owned signing broker in original Process

Parent `5941d9f9cdc5dc9ad7fff51ab7d88d3212cd4d9a`; published AW main
`0f9807f4` at preceding push, dotlink main `85ceccc1`, frozen
`576d0a1a`. L5 only, scoped clean at entry. Store v60, product 0.15.0,
Git recovery v4 and frozen release unchanged.

- Linux connected anonymous request/reply socket uses the same private
  inherited descriptor helper as the existing one-shot read capabilities.
  Both parent-side descriptors retain CLOEXEC; only the exact child peer
  inherits its descriptor. Host endpoint nonblocking, no named path,
  listener, external helper, service or second Process lifetime.
- `SpawnOnce::spawn_with_request_socket` moves the socket/handler into
  the actual Spawned/Process owner only on successful original spawn.
  Finite Process wait services the optional channel in its existing
  cancellation/deadline/leader-ready select. No detached broker task.
  Child EOF, malformed/refused request, reply failure or bounded request
  exhaustion closes the channel. Cancel/deadline/leader readiness retires
  it before stop/reap/drain and source proof. Original Linux spawn-lane
  cancellation probe moves into the channel; check before request and
  again immediately before actual reply. No borrowed non-Sync probe
  across suspension. One byte per request, max 64, max reply 4096 bytes;
  arm write readiness outside guard, one nonblocking guarded response,
  no partial continuation or delayed proof queue. Yield between requests.
  Interactive wait never retains an unserviced channel. Existing ordinary
  spawn, streams, statuses and reaping remain owned by aw-process.
  Tokio net feature enabled only for Linux in aw-process; lock unchanged.
- Original `SandboxEffectLaunch` authorizes a crate-private non-cloneable
  `SandboxEffectUse` only through the exact Broker launch path. It
  exposes no spawn or settlement operation. Reuse the same original
  intent/claim/complete lease pin, Store scope/writer, source binding,
  provider, current grant rev and ToolBinding/Actor fence for each use.
  Broker selected before the original claim via existing nonsecret
  VaultProcessProjectionClaim (Linux). Existing Env/File/Socket one-shot
  projection and direct host SigningBroker stay distinct.
- `SigningProcessBroker` belongs to the original registered provider
  and retains its selected exact policy, typed registry handle, fixed
  host-selected challenge and original effect use fence. On every byte
  'S' request re-acquire actual provider entry/key version and current
  original grant; derive a domain-separated effect-bound HMAC, then
  hold all authority through the actual bounded synchronous response.
  No raw key, cached proof, child-selected entry/scope/challenge,
  arbitrary message oracle, grant mutation or new ToolRecord. Reuse
  shared Process-proof encoding helper, preserve previous proof domains.
  `AW_VAULT_SIGNING_BROKER_FD` names the inherited descriptor; reply
  64 lowercase hex bytes + LF. Reserve all four provider integration
  names; collision refuses without fallback.
- Registered Process and serial foreground Graph route explicitly
  selects Broker on Linux through `SigningProcessProjection::for_projection`.
  Driver must independently opt in to reviewed Broker consumption.
  Adapter's existing fenced spawn seam can transfer the actual pins
  by value; legacy borrowed wrappers remain. Retain original launch
  pins and independent source authority (ordered custody) until broker
  retirement, then existing worker/driver physical proof and original
  direct/Graph settlement. No ordinary-route new custody allocation;
  optional broker uses one boxed channel/handler and shared custody.
- Real Host fixture: actual fixed builtin-only child receives two
  valid identical effect-bound replies, then independent provider
  withdrawal or removal of current Store grant causes the third request
  to receive EOF. Original pins/authority remain held during live use
  and retire before factual settlement. Existing independent authorized
  Vault metadata View is exercised while active and after revoke:
  unapproved entry/scope/challenge redacted; detached row absent.
  No new public metadata/status or credential surface.
- Real Actor fixture adds direct Broker call then native read/Broker
  node/read/conditional skip Graph in one original Turn; two replies
  per Process, only approved constant results, normal original custody
  release/revision/Run recovery and later queued Input. Earlier Env,
  one-shot file/socket, native/Process/Graph and protected history
  cases retained. Shared Process fixture checks repeated responses,
  invalid-request EOF, cancellation before actual spawn, cancellation
  during callback before response, and handler custody retired before
  the original receipt.

Validation: locked/offline L5 strict affected all-target Clippy passed.
All 300 selected tests passed: Process 10, Unix platform 14, Host source
Process 2, Store Vault 2 / Sandbox owner 4 / history owner 5, adapter 259,
Actor lifecycle 3 (56.62s), native executable 1 (34.19s). Durable and
minimal all-target checks passed (existing dead-code warnings), executable
reports aw 0.15.0. Scoped rustfmt and diff checks passed. Prior full Store
272/277 result (five previously documented legacy failures) was not rerun;
no full-workspace, pinned Nix or non-Linux qualification is claimed.

Scope: fixed host-selected, derived signing proof broker on Linux
reviewed finite registered Process and Graph consumers. Broker is an
explicit grant kind, not a reinterpretation of one-shot Socket grant.
Provider withdrawal/Store removal serialize against guarded response
publication: no newly authorized reply after withdrawal, no retroactive
erasure of already delivered or queued kernel bytes. The synchronous
provider operation must be bounded; no network wait in the guard.
No arbitrary message signing, interactive broker, raw credential
projection, public service/listener, general OS isolation, cross-platform
qualification or broader source/provider sharing. Driver must still
exclude unauthorized capability handoff and independently prove
permanent physical source quiescence. Existing actor-private disclosure
ceiling and metadata owner remain; broader metadata/data Views and
manifest-preserving legacy transfers remain held.

Next: close remaining Phase 3 production Sandbox/Vault host RPC
construction/capture/restore dispatch and physical retention authority;
qualify broader provider/extension dispatch only under reviewed
containment and independent disclosure contracts. Keep remaining
legacy participant/shared/forked layouts, raw credentials and broader
manifest transport explicitly pending. No push or pin promotion.


### 435bd7d4 — Dispatch approved source construction through original host RPC owners

- Commit: 435bd7d44430168c96f1216bdb79ede36e052569
- Parent: 92aefcbe47f71535ceaf14480665560447759116
- Tree: ba33645b61f690e8b40cec7b14887e784147ad5a
- Paths in signed cut (10):
  - .agents/docs/CURRENT_HANDOFF.md
  - .agents/plans/dl200-unified-jobs-agent-events-2026-11-20/TODO.md
  - src/checkpoint_capture.rs
  - src/checkpoint_restore.rs
  - src/checkpoint_retention.rs
  - src/headless.rs
  - src/main_full.rs
  - src/sandbox_create.rs
  - src/sandbox_derive.rs
  - src/source_construction_rpc.rs

**Original signed implementation record (verbatim; historical):**

## Latest local implementation delta — 2026-11-27: explicit source construction RPC dispatch

Parent `92aefcbe47f71535ceaf14480665560447759116`; published AW main
`0f9807f4` at preceding push, dotlink main `85ceccc1`, frozen
`576d0a1a`. L5 only, scoped clean at entry. Store v60, product 0.15.0,
Git recovery v4 and frozen release unchanged.

- Source construction RPC uses a new small host composition module,
  `src/source_construction_rpc.rs`. Explicit local Actor-owner stdio
  configuration only: `--agent-sandbox-create-approval` (exact retained
  Project baseline), `--agent-sandbox-derive-approval` (exact parent and
  revision), `--agent-checkpoint-capture-root` (private git-native.json
  directory and complete required Git capture authority),
  `--agent-checkpoint-restore-approval` (exact checkpoint/destination).
  Paths selected exclusively by trusted host, never request params.
  Native-source execution mode excludes these constructor flags; captured
  restore conflicts with existing empty-baseline restore-root flag.
- `sandbox_create(project?, from?)` uses serialized existing request-ID
  gate, current Actor/Project and exact parent selector. Select baseline
  vs derive only via explicit configured approval, no fallback. Reuses
  original `sandbox_create::create` / `sandbox_derive::derive` and the
  actual Store/SourceDriver preparation receipts, physical fences and
  redacted snapshot. Both variants use the same semantic constructor
  namespace; switching parent/baseline on same request cannot create
  another Sandbox.
- Checkpoint create can select the original captured-source Git port
  (`sources=auto` or bounded named array); canonicalize Agent ref in
  exact current Project. A changed contextual Agent on reconnect cannot
  retarget the same request. Explicit `none` delegates to existing
  history-only port only if independently enabled; without capture root,
  original history/empty-Auto capability unchanged. Configured capture
  path requires nonempty required sources for Auto, never silently
  falls back to history-only after a failed capture. Complete configured
  Git approval requirements remain; selected names cannot broaden it.
- Captured-source restore uses existing request parser and exact
  `checkpoint_restore::restore` owner. Default same Project, private
  access, taskless only; explicit project/task/other access refused.
  Checkpoint metadata determines same-Project scope before fresh work,
  exact result scope checked on replay; no activation or task enqueue.
  Existing empty restore port remains separate. Responses reuse bounded
  metadata and never return raw materialization/anchor/approval details.
- Replay follows original durable owner before current approval/path
  inspection, not a new request cache. Unknown or Prepared refuses
  ordinary retry. Existing offline `sandbox-create`, `sandbox-derive`,
  `checkpoint-capture`, `checkpoint-restore` accept
  `--agent-rpc-request` only with `--agent-recover` or
  `--agent-abandon`, retaining the raw original stdio envelope ID
  and exact original semantic selectors. Shared operation namespace
  helper preserves ordinary CLI prefixes and same RPC IDs:
  rpc:stdio:sandbox-create, rpc:stdio:checkpoint,
  rpc:stdio:checkpoint-restore. Recovery does not require the original
  RPC connection; exact independently approved inspector still
  required for unresolved physical effects. No generic recovery RPC
  or new destructive permission.
- Extend existing actual Git lifecycle fixture: new baseline, derivation,
  dirty capture and exact captured restore through the actual RPC ports;
  original index/tree/HEAD, no activated Agent, redacted metadata,
  exact replay with missing approval, conflicting semantic request,
  wrong mode/Project/access/task refusal. Existing prepared interruption
  and abandonment regression retained; actual interrupted restore and
  derive use RPC IDs and explicit offline selector; ordinary RPC retry
  refuses before rematerialization. Full transport test verifies
  advertisement, one serialized Sandbox construction, duplicate
  request and arbitrary path rejection. Existing concurrent metadata
  read order retained. Initial lint needless borrows and fixture
  dispatch order corrected; no runtime policy weakening.

Validation: L5 locked/offline headless protocol 8/8, original native
executable 1/1 (37.68s), recovery namespace 1/1 and final actual Git
checkpoint lifecycle 1/1 (84.58s; includes all four constructor ports
and interrupted RPC restore/derive recovery). Strict affected all-target
Clippy, durable/minimal all-target checks, scoped rustfmt/diff passed.
Actual CLI help verified all four public --agent-* flags and recovery
selector; missing Actor owner and conflicting restore-mode parse rejected.
11 distinct selected tests passed. Prior full Store 272/277 (five known
legacy failures) not rerun; no full-workspace or other platform claim.

Scope: existing retained-version fresh/complete required Git parent
derivation, exact configured captured-source capture and taskless
private same-Project restore only. No generic source-free Auto on the
configured capture port, broader source policy, task-bearing restore,
cross-Project restore, mutable baseline auto-selection, arbitrary
external retention cleanup or source-aware execution promotion.
Physical retention and bound-Agent structural mutation remain
independent authority gates. New constructors are qualified via real
port fixture plus transport dispatcher tests, not a full actual stdio
subprocess invocation of all four. No new Store schema or owner.

Next: physical retention authority and explicit host dispatch for exact
retired checkpoint / closed Sandbox cleanup (not automatic GC), then
remaining Phase 3 provider/extension and containment, bound-Agent
structural mutations, protected wider Views and disclosure contracts.
Retain held task-bearing/cross-Project restore and legacy participant
paths until qualified. No push.


### 05e55238 — Reconcile approved physical retention through original host owners

- Commit: 05e552380b56d457fbb2860e28769ad7f29064b4
- Parent: 435bd7d44430168c96f1216bdb79ede36e052569
- Tree: 1403b7e8e5a780ba68eb5a7b4a5a01c2a2ec1701
- Paths in signed cut (12):
  - .agents/docs/CURRENT_HANDOFF.md
  - .agents/plans/dl200-unified-jobs-agent-events-2026-11-20/TODO.md
  - crates/aw-host/src/source_checkpoint.rs
  - crates/aw-store/src/checkpoint_owner.rs
  - crates/aw-store/src/checkpoint_owner/retirement.rs
  - crates/aw-store/src/sandbox_owner/source_bindings.rs
  - src/checkpoint_retention.rs
  - src/git_maintenance.rs
  - src/headless.rs
  - src/main_full.rs
  - src/sandbox_retention.rs
  - src/source_retention_rpc.rs

**Original signed implementation record (verbatim; historical):**

## Latest local implementation delta — 2026-11-27: explicit physical retention reconciliation RPC

Parent `435bd7d44430168c96f1216bdb79ede36e052569`; published AW main
`0f9807f4` at preceding push, dotlink main `85ceccc1`, frozen
`576d0a1a`. L5 only, scoped clean at entry. Store v60, product 0.15.0,
Git recovery v4 and frozen release unchanged.

- Separate explicit local Actor-owner maintenance capabilities:
  `--agent-checkpoint-retention-approval` and
  `--agent-sandbox-retention-approval`, selecting the existing private
  version-1 exact Git administrative approvals. Serialized host methods
  `checkpoint_retention_reconcile(id)` and
  `sandbox_retention_reconcile(ref, rev)` use the original authenticated
  connection and request-ID gate, independently advertised. No implicit
  cleanup on checkpoint_delete or sandbox_close; no path, provider,
  recovery or authority supplied by the RPC client. Native-source
  execution mode excludes both new flags. Host verifies the bound
  Actor, current writer and original Agent before dispatch; exact current
  Project and configured resource/revision must match.
- Reuse existing checkpoint/Sandbox retention owners and private
  approval lease, exact original immutable anchor/Applied worktree
  provenance, driver pinning, complete source mutation barrier and
  physical proof through original settlement. The existing resource-
  scoped cleanup identity (checkpoint ID or original closed Sandbox
  revision) is the durable reconciliation identity, not a new generic
  request ledger. Retired/closed resources are required; no lifecycle
  promotion, new construction, arbitrary Git ref deletion, user edit
  disposal or object GC. Checkpoint success returns only settled status;
  Sandbox returns bounded redacted snapshot. Reconciliation of Unknown
  custody retains the exact original set and can prove already-absent
  retention, never treat a changed ref as permission to remove it.
  Current configured approval still required on the maintenance surface;
  terminal owner replay does not probe Git or rematerialize.
- Checkpoint cleanup now observes the current local Workspace writer
  before acquiring independent physical approval and compares the
  writer observation and exact retained set again in the actual claim
  transaction. Read-only or changed writer refuses before any effect
  claim. Factual settlement retains its existing independent source
  lease and dependency checks; later policy changes cannot erase
  completed physical facts.
- Whole-layout dependency gate distinguishes open aliases and retained
  children (existing rules), closed aliases with original managed
  construction/attachment provenance (still physical custody), and
  passive closed aliases with no managed descriptor (not an independent
  physical release owner). Conflicting managed aliases refuse before
  external approval. Reuse exact existing provenance readers, not a
  new dependency table or inferred path owner. Common ordinary-checkout
  fence now checks canonical protected layout overlap and exact
  directory identity as well as lexical overlap. RPC maintenance
  excludes the current controller's root/cwd from backing and cleanup
  destinations; independent host must still exclude all external
  writers/mount aliases/non-cooperating users. No stronger containment
  or linked-layout promotion.
- Actual Store retirement regression: live shared anchors, partial
  release and missing driver restart retained; read-only writer and
  writer epoch/revision change during authorization refuse with no
  cleanup hazard or changed anchors. Existing restore regression
  preserves closed passive alias semantics. Actual Host Git fixture
  uses two independent closed managed layouts and deliberately injects
  ambiguous exact materialization metadata in the isolated Store;
  both owners refuse before physical approval, exact fixture field
  restored with both worktrees intact. Actual CLI Git lifecycle
  qualifies both configured RPC maintenance paths, open/live and wrong
  target/Project/revision refusals, controller layout and symlink alias
  exclusions, original changed-ref/dirty-worktree hazards, reopen
  recovery and idempotent release with other retention and history
  preserved. Protocol tests verify separate enabled flags, duplicate
  envelopes, arbitrary path and disabled capability refusal.

Validation: 13 distinct selected tests passed: headless protocol (8), Store
checkpoint retention and restore (2), Host Git restore/publication/recovery
(1, 169.43s), CLI offline Git checkpoint lifecycle (1, final rerun
93.89s), native-source executable RPC (1, final rerun 46.65s).
Locked/offline strict all-feature/all-target Store/Host/CLI Clippy,
durable/minimal checks, executable help and required-owner/native-source
flag conflict checks, scoped rustfmt/diff passed. Initial fixture guard
and retained Store clone errors were corrected; separate RetentionApprovals
Clap group fixed the executable's duplicate flattened group error.
Only isolated fixture retention was released. Prior five historical
Store failures, full workspace, pinned Nix, and non-Linux gates not rerun.

Scope: existing exact ordinary Git retained checkpoint refs and
original managed named worktrees, independent operator-approved
maintenance only. No generic live source retention, automatic GC,
linked backing maintenance, raw/unmarked materialization disposal,
broader provider administrative capabilities, or full-workspace
qualification. The typed controller capability is a separately
trusted host decision, not authority derived from the client's
Agent ACL. RPC port qualification uses actual Git owner fixture and
headless dispatch tests; full end-to-end subprocess exercising both
new physical maintenance methods not yet qualified.

Next: registry compatibility and durable/live dependency enumeration
for safe source/Vault provider retirement and replacement, then
remaining bound-Agent structural/participant paths and reviewed
production Process/extension containment/dispatch. Keep source-bearing
task/cross-Project restore, protected broader sharing/manifest transport
and unsupported physical layouts explicitly pending. No push.


### 3c67319c — Guard quiescent source and Vault registry maintenance with original custody

- Commit: 3c67319c473ae394ceb3bbbb73b7a649b568e3bd
- Parent: 05e552380b56d457fbb2860e28769ad7f29064b4
- Tree: 5e3085603eec437cee7ae09919a19da8d0b7e04c
- Paths in signed cut (14):
  - .agents/docs/CURRENT_HANDOFF.md
  - .agents/plans/dl200-unified-jobs-agent-events-2026-11-20/TODO.md
  - crates/aw-agent-core/src/registry.rs
  - crates/aw-agent-core/src/source_driver.rs
  - crates/aw-agent-core/src/vault_provider.rs
  - crates/aw-host/src/source_checkpoint.rs
  - crates/aw-store/src/checkpoint_owner.rs
  - crates/aw-store/src/checkpoint_owner/capture.rs
  - crates/aw-store/src/construction_receipt.rs
  - crates/aw-store/src/lib.rs
  - crates/aw-store/src/sandbox_owner/source_bindings.rs
  - crates/aw-store/src/source_compatibility.rs
  - crates/aw-store/src/vault_grants.rs
  - crates/aw-store/src/vault_signing.rs

**Original signed implementation record (verbatim; historical):**

## Latest local implementation delta — 2026-11-27: quiescent SourceDriver and VaultProvider maintenance

Parent `05e552380b56d457fbb2860e28769ad7f29064b4`; last independently
verified published AW main `0f9807f4`, dotlink main `85ceccc1`, frozen
`576d0a1a`. L5 only. Recovered the interrupted eight-file unstaged
registry/Store slice on its exact parent; no unrelated staged work,
no other source-authoring host. Store v60, product 0.15.0, Git recovery
v4 and frozen release unchanged.

- Reuse the original typed leaf and private StagedRegistry CAS
  publication. SourceDriver remove/replace and VaultProvider withdrawal
  require exclusive registry ownership, including absence of readers.
  Reader weak owner pins preserve existing publisher-drop semantics;
  registration handles pin identity, not active implementation custody.
  NativeDefinition shares the existing implementation Arc through a
  small ownership cell: check exact Arc uniqueness (including escaped
  Weak users) at maintenance; no guard during actual native invocation.
  A lookup acquires only that short implementation-cell lock, not a new
  global runtime owner. Stale/foreign/type-mismatched handles and stale
  expected revisions refuse; unrelated registration handles remain
  valid after a successful publication.
- SourceDriverDependency reports bounded nonsecret schema groups and
  exact counts for retained Sandbox bindings, live and retired retained
  checkpoint anchors, managed materialization recovery schemas and
  unresolved construction descriptors/input pins. Reuse original
  binding/anchor/receipt/release decoders, including absent or
  incompatible registered definitions. Closed managed rows still pin
  their actual original recovery schema. Historical terminal receipts
  without retained materialization are not an independent dependency.
  No source locator, recovery payload or permission inferred from a
  schema support range. Malformed or over-bound dependencies fail closed.
- Store remove_source_driver/replace_source_driver use the exclusive
  persistent Store owner (no clones/live barriers), current process
  and ordinary maintenance validation, one immediate SQL fence across
  dependency inspection and staged publication. External registry
  clones cannot bypass the Store. Any retained dependency blocks both
  removal and replacement in this conservative first cut; a declared
  version range alone cannot establish semantic takeover. Unattributed
  active/hazard source-mutation scopes block maintenance globally, even
  if their binding rows are absent. No automatic recovery or mutation
  of source state, grant, receipt, provider data or Store schema.
- VaultProviderDependency reports current attached grant counts by
  projection and whether the installed descriptor advertises it;
  this is a trusted host diagnostic, not an Agent View or actual
  provider authorization. Quiescent registry withdrawal keeps all
  durable grants and encrypted SecretStore custody untouched. An
  unavailable registration denies typed lookup/use; same stable key
  reinstallation does not itself revive original authority. The
  configured signing provider still needs exact current authority/key
  and explicit grant reattachment where its generation changes.
  Existing independent live provider/grant revocation remains the
  running-Process withdrawal mechanism; registry maintenance never
  forcibly drops a live broker or implementation.
- Grouped regression: original typed source registry rejects live
  owners/readers/Arc/Weak, stale and foreign handles; successful
  dependency-free replacement/removal/reinstall advances only the
  intended registration/revision. Reader does not keep a dropped
  publisher alive. Exclusive Store fixture rejects clone bypass,
  live implementation and unattributed Unknown mutation custody;
  exact original recovery permits subsequent maintenance. Actual
  checkpoint capture/restart fixture enumerates unresolved recovery
  and binding pins even with absent driver. Retained anchor fixture
  counts retired roots, refuses replacement with actual remaining
  durable dependencies, and checks successful cleanup changes counts.
  Actual Git managed release fixture verifies closed-layout recovery
  schema counts before and after physical retirement. Configured
  signing fixture rejects live readers/Arc/Weak, withdraws definition
  without key or grant mutation, reports unavailable projection and
  requires explicit authority reattachment after reinstall. Initial
  regression compile error used a nonexistent public recovery API;
  corrected to the existing private receipt-owner transaction.

Validation: L5 locked/offline core library 102 passed / 1 existing
ignored; Store exclusive maintenance 1/1, checkpoint owner 4/4,
Vault signing 2/2 (final rerun 1.17s); Host actual Git lifecycle 1/1
(160.78s) and source Process 2/2 (6.48s); Actor lifecycle 3/3
(57.36s); actual native executable 1/1 (35.74s). 116 distinct tests
passed, no outstanding failing selected test. Strict all-feature/
all-target core/Store/Host/CLI Clippy (after boolean test assertion
cleanup), all-feature build and durable/minimal all-target checks
(existing feature-specific warnings), scoped fmt/diff passed.
The earlier test-only compile issue and lint were corrected and
relevant tests rerun. Prior five historical Store failures, full
workspace, pinned Nix and other platforms not rerun.

Scope: trusted quiescent local host maintenance only; not dynamic
ExtensionRegistry generation replacement or live reload. Source
dependency-bearing replacement remains refused until explicit
semantic compatibility validation is qualified; old missing-schema
startup remains fail-closed. Vault withdrawal is not a key purge,
grant revocation, proof erasure or generic provider migration.
No registry mutation RPC, automatic cleanup, shared participant
execution, new containment backend or frozen release changes.

Next: actual production-reviewed Process containment and dispatch
with original driver, source and Vault authority; select a coherent
bound-Agent structural mutation or remaining original host gate
if that owner is occupied. Continue explicit compatibility validation
for dependency-bearing replacement only with real provider semantics,
not a schema-range shortcut. Keep task-bearing/cross-Project restore,
partial/scratch layout and shared/participant source execution, wider
protected Views/manifest-preserving exports, dynamic Extensions and
final Phase 3 acceptance open. No push or repin.


---

# Appendix A — Previous comprehensive handoff (verbatim)

Historical snapshot: AW-DL200-PHASE3-FULL-COMPREHENSIVE-HANDOFF-2026-11-26.md, signed documentation checkpoint 7ea0980b07fc9e14556d284435fd7dbf5bb96140. Everything below through Appendix B is the prior original document, not newly executed evidence.

# AW + dotlink / DL-200 R6 — comprehensive Phase-3 continuation handoff (November 26)

**2026-11-26 · L5 · verified implementation tip `a747e78` · Store v60 · Git recovery v4**

This is the current onboarding snapshot through the last verified signed
implementation checkpoint. Read §§1–7 first; §8 preserves every subsequent
signed checkpoint since the November 25 late handoff, including its exact
changed paths and original incremental implementation, decision, validation
and remaining-work record. Appendix A reproduces the entire previous
comprehensive handoff verbatim, including its nested appendices, original
design lineage and earlier Phase 0/1/2/3 records. All original plans,
specifications and historical handoffs remain in their original locations.

This document is not a reseal, new implementation plan, or proof of work still
in progress. The signed source and executed evidence outrank dated prose.
Read live owners and the latest reconciled plan before changing behavior.
Historical "Next", status, ownership, remote and blocker statements within
§8 and Appendix A are deliberately retained but may be superseded by later
signed checkpoints. Do not repeat previously completed work.

## 1. Verified baseline, publication and ownership

| Ref / role | Observed or previously verified value |
|---|---|
| Latest verified signed AW implementation | `a747e7813b624786fca4ebd4f100cefc73290328` — Reconcile original native Turns from complete source release evidence |
| Parent | `7b5dae500bcf19e1af98c92eedc1e31256eb12fd` — pre-tool restart and native artifact recovery |
| Previous comprehensive documentation checkpoint | `94838c0caf1da105a7cf001892d630eaf66c99ec` |
| Last independently verified AW publication / observed local origin/main | `7b926864bd0aa1a733323933f56eacdf68b88e72` — Normalize Rust source formatting |
| AW local main at snapshot | `a747e7813b624786fca4ebd4f100cefc73290328` (six implementation commits ahead of origin/main, before this documentation checkpoint) |
| AW published shared Process/R6 corrective baseline | `20a63a4d4547cc20b2a154787823125b82f5e385` |
| dotlink main / HEAD | `85ceccc1088e201c98c994a46a68834440eeab32` |
| dotlink observed local origin/main | `fb1b7b97891d45e84d2a729f3eeb1a7cfe0eaa94` |
| dotlink AW Git dependency pin | `20a63a4d4547cc20b2a154787823125b82f5e385` (all six AW Git deps in Cargo.toml) |
| Frozen release/0.17 checkout | `576d0a1a3fe0a5522a02d51f1d0598c3ddc160c2` — v0.17.9 |

The previous signed handoff and its 23 subsequent first-parent commits were
independently signature-verified on L5 during the initial snapshot; the
24th (`a747e78`) was independently signature- and parent-verified during
reconciliation. The 24 commits comprise 23 checkpoints with original
incremental records and the separate
38-file mechanical formatting commit. The last authorized AW publications
covered the source setter and subsequent functional/formatting reconciliation;
the six native execution/recovery checkpoints since `7b92686` remain local.
No network verification, push, repin, tag, release or deploy is part of this
handoff. Local tracking refs and earlier publication reports are distinct.

Live committed product version 0.15.0; SQLite schema 60; Git binding schema 1,
anchor schema 2, capture recovery 2, restore recovery 3, derive recovery 4,
with existing backward-compatible recovery descriptors. No new schema in these
24 checkpoints. AGENTS.md's v33 wording is older than the live implementation.
The original 0–68 product phases are not the DL-200 phases 0–7.

### Reconciled interrupted work

At the initial snapshot (`7b5dae5`), whole-Run recovery source, tests,
CURRENT_HANDOFF and active TODO were occupied. The two independent handoff
files were left uncommitted, preserving the expected parent. That work
landed as signed `a747e7813b624786fca4ebd4f100cefc73290328` on its exact
expected parent `7b5dae5`. Its actual delta and changed paths are preserved
in §8; the active TODO records the tested results. On subsequent L5
revalidation, only these two untracked handoff files remained; no tracked
implementation or non-reserved staged changes remained. The handoff
reconciliation does not modify or repeat the recovered implementation.
Revalidate ownership afresh before the next source edit; do not infer
completion from any new dirty paths or overwrite another owner's staging.

| DL-200 phase | Last verified state |
|---|---|
| 0 / 0B | Complete and previously published; shared Process/Occupancy, release correction and replay-disclosure convergence. Actual Bubblewrap worker-retirement and Windows-native runtime qualification remain deferred. |
| 1 | Complete and published through `7f4724f`: Agent identity/ACL/principals, immutable HistoryBase/disclosure, logical Sandbox, input plan/provenance and Agent state RPCs. Queue revision and local history projection corrected in `1215c2e`. |
| 2 | Complete/published through `e0c6bb3` (v54); generic Events/Handlers, same-store delivery and legacy provenance. Missing EventInput forwarding completed in `fdcdb54` and published. Unfenced provider audience expansion remains Unknown; legacy participant Agent ACL/access_generation dispatch still needs qualification. |
| 3 | **Underway, substantially implemented; not complete.** Original source/checkpoint/Vault owners, Git offline lifecycle, narrow production stdio surfaces, exact live native Actor/Turn admission, actual CLI activation, live withdrawal, pre-tool restart, per-effect native artifact recovery and exact whole-Run/Input/queue reconciliation for the admitted direct native route verified. Unclaimed intent and independent physical/Process recovery remain open. |
| 4 | Exact Jobs/Agent high-water/cursor/tree/ancestor/control/wait/revision convergence and staged input/control formal gates pending. Existing unified Jobs runtime is substantial; do not rewrite it. |
| 5 | Final atomic typed ExtensionRegistry composition, scoped views/context/state/hooks pending. |
| 6 | Dynamic Process Extensions and TS/JS SDK on original Process owner pending. |
| 7 | Compatibility contraction after proof, drain/restart and final Rust/Nix/cross-repo qualification, separately authorized publication/repin pending. |

Do not declare Phase 3 complete from direct native execution or any single
recovery path. Do not invent Phase 69. Do not convert qualitative coverage
into a fabricated numeric percentage or task-count measurement.

## 2. Mandatory read order and original design lineage

All paths in this section are relative to AW. Only inspect relevant,
non-reserved owners. Large documents are intentionally section-addressable.

1. `AGENTS.md`; `.agents/plans/README.md`; read only the active DL-200
   ownership line from `.agents/plans/TODO.md`, not the reserved UX plan.
2. This document §§1–7. Then §8 for the complete newest implementation
   ledger. Appendix A is the full previous comprehensive handoff, including
   the previous earlier complete handoffs; use it for earlier decisions,
   exact commits, validation and initial design/source map.
3. `.agents/plans/dl200-unified-jobs-agent-events-2026-11-20/README.md`,
   `SPEC.md` (sealed normative R6 plus shared Process amendment),
   `IMPLEMENTATION.md` (phase boundaries and gates), `TODO.md` (live queue).
4. `.agents/docs/CURRENT_HANDOFF.md` (newest actual delta first).
   If this or the active TODO is dirty, distinguish its uncommitted text
   from signed facts: e.g.
   `git show a747e78:.agents/docs/CURRENT_HANDOFF.md` and
   `git show a747e78:.agents/plans/dl200-unified-jobs-agent-events-2026-11-20/TODO.md`.
   Once a new signed checkpoint exists use its actual latest record.
5. Relevant historical designs and original owner source/tests; read dotlink
   AGENTS.md / CURRENT_HANDOFF.md and consumer pin only for cross-repo work.
   Frozen physical implementation stays read-only.

### Beginning-to-current provenance

The detailed beginning-to-current provenance index is preserved in Appendix
A §2 (with the original links). The original design work and historical
records are not replaced by this summary. Read the following as applicable:

| Era | Original design and implementation references |
|---|---|
| Original AW phases 0–68, Four Primitives, Hooks/Trust, Agent/Turn runtime | [October 19 comprehensive handoff](AW-COMPREHENSIVE-HANDOFF-2026-10-19.md), [runtime primitives](../../../docs/RUNTIME-FOUR-PRIMITIVES-AND-SERVICES-2026-10-11.md), [hooks/trust](../../../docs/RUNTIME-HOOKS-TRUST-AND-POLICY-2026-10-11.md), ARCHITECTURE.md, SDK.md, STATE.md, DOMAIN-MODEL, DATABASE-ARCHITECTURE, LOCAL-OWNER, LOCAL-PROTOCOL, TOOLS, CONTEXT-FLOW, CREDENTIAL-PLACEMENT and indexed product plans. |
| DL-150 sealed filesystem, Graph, replay, Process, tool authority | [dotlink tool port](../../../plans/dotlink-tool-port/), [live DL-150 reference](../../../plans/dotlink-tool-port/reference/DL150-LIVE-CA89F959-README.md), retained DL150-SEALED snapshots. |
| Nov 9–14 unified Jobs/Agent, transcript, controls and wake | [Unified runtime plan](../../../plans/ai-native-unified-jobs-agent-runtime-2026-11-11/), [Nov 14 handoff](UNIFIED-JOBS-AGENT-FINAL-HANDOFF-2026-11-14.md), [operations/transcript](../../../plans/ai-native-operations-agents-jobs-transcript-2026-11-10/), [control/wake](../../../plans/ai-native-job-control-wake-2026-11-10/). |
| Nov 15–17 Toolset and job output, paging, ACK/EOF, stop | [Nov 15](AW-FULL-COMPREHENSIVE-HANDOFF-2026-11-15.md), [Nov 17](../../../docs/AW-DOTLINK-TOOLS-FULL-COMPREHENSIVE-HANDOFF-2026-11-17.md), [Job output](../../../plans/ai-native-tool-output-grep-2026-11-15/), [Toolset](../../../plans/ai-native-toolset-builder-2026-11-15/). |
| Nov 18–20 release/0.17 convergence and shared Process | [Nov 18](AW-DOTLINK-017-FULL-COMPREHENSIVE-HANDOFF-2026-11-18.md), [Nov 19](AW-DOTLINK-017-FULL-COMPREHENSIVE-HANDOFF-2026-11-19.md), [Nov 20 cross-repo](../../../docs/AW-DOTLINK-FULL-COMPREHENSIVE-HANDOFF-2026-11-20.md), [017 shared convergence](../../../plans/017-shared-runtime-convergence-2026-11-18/), [stop provenance](../plans/017-stop-provenance-2026-11-18/), [pre-017 convergence](../../../plans/pre-017-shared-convergence-2026-11-18/). |
| DL-200 R1–R5 decisions/reviews | [Nov 20 full handoff](AW-DL200-FULL-COMPREHENSIVE-HANDOFF-2026-11-20.md), [resolved R1–R5 checklist](DL200-R1-R5-RESOLVED-DESIGN-CHECKLIST-2026-11-21.md). |
| R6 seal and shared Process amendments / Phase 0B | [Nov 21 R6](../../../docs/AW-DL200-R6-FULL-COMPREHENSIVE-HANDOFF-2026-11-21.md), [Nov 22 R6](AW-DL200-R6-FULL-COMPREHENSIVE-HANDOFF-2026-11-22.md), [active plan](../../../plans/dl200-unified-jobs-agent-events-2026-11-20/). |
| Phase 1 | [Nov 23 Phase 1](AW-DL200-PHASE1-FULL-COMPREHENSIVE-HANDOFF-2026-11-23.md). |
| Phase 2 and first Phase 3 | [Nov 24 early](AW-DL200-PHASE3-FULL-COMPREHENSIVE-HANDOFF-2026-11-24.md), [Nov 24 late](AW-DL200-PHASE3-FULL-COMPREHENSIVE-HANDOFF-2026-11-24-LATE.md). |
| Phase 3 through empty-baseline checkpoint restore | [Nov 25 early](AW-DL200-PHASE3-FULL-COMPREHENSIVE-HANDOFF-2026-11-25.md), [Nov 25 late](AW-DL200-PHASE3-FULL-COMPREHENSIVE-HANDOFF-2026-11-25-LATE.md), reproduced in Appendix A. |
| Phase 3 production host surfaces and native execution/recovery through Nov 26 | This document §§3–8, original signed incremental records, live source and active plan. |

AGENTS.md records the older accepted product baseline
`47ee8a03abecbb3aee84a49c0a590096d76ed1a7` and the preserved off-repo
pre-rewrite bundle for deleted large historical evidence trees. Do not
recreate them in Git, read reserved UX plans, or treat this effort as a
claim to complete all unrelated AW work.

## 3. Initial design and architecture that must remain intact

DL-200 extends DL-150 rather than retroactively rewriting it. R6 (sealed
2026-11-21, with the shared Process/release-correction amendment) is the
normative owner/locality model. Refer to SPEC §§0.1–0.3 and §30–32 and
Appendix A for all original decisions and rejected alternatives.

One semantic truth has one authority/mutation boundary: Owner (mutable
linearization), Fact (immutable identity), Operation (uncertain effect
custody), Projection (rebuildable reads), Cursor (bounded progress), Scope
(one Process lifetime). These six terms describe roles, not services/traits/
a universal manager. One `aw`, one Agent/TurnMachine/ToolRegistry/ToolPolicy,
one immutable TurnJournal; Runtime, Actor, Message, Envelope; Next/Defer hooks;
Domain → Workspace → Session as existing backing/user model and the canonical
public Agent envelope under DL-200. Agents fold into unified Jobs exposure,
not finite Job execution semantics.

Canonical refs identify resources globally, but consistency, StorePos,
revision, Event cursor, ordered tree traversal and atomic admission are
authoritative-store-local. StoreScope = original StoreId + restore generation;
no global clock or implied cross-store atomicity. Agent/Job/Graph rev, source
event_rev, inputs_rev, ACL/access_generation, writer epochs and offsets are
distinct. Current ACL, original actor, account/payer/custody/inference/site,
ToolBinding and independent source authority are distinct as well.

Exact prior operation identity + fingerprint → replay first, disclosure-safe;
fresh authority → pure plan → Prepared before possible external effect →
actual held independent authority or immutable versioned evidence → original
Owner transaction revalidates/publishes immutable facts and outcome → release
guards/notify. Applied, Rejected, Unknown are factual vocabulary, not an
extra global ledger. No proof manufactured from an enum, stale persisted
grant, path pin, tool definition, absent claim, or cancellation request.
No blind retry; do not clear a whole Run from a single effect's settlement.

Projection safe prefix/caught-up swap and cursor scope/expiry remain common
private mechanics; owner-specific indexes and algorithms stay specialized.
Events use one bounded source-first scanner; proven deny/nonmatch may advance,
unavailable authority cannot. EventInput delivery and causal binding are
original queue/journal operations. Grouped staged input/constructor
publication owns its revision; ordinary new queue acceptance advances Agent
rev once; exact replay and failed CAS do not. Same-Agent disclosure seal
is not inherited data: original history/provenance projection uses one actual
inherited-base selector and includes local nodes once.

Stable DriverKey plus independent source binding/anchor/recovery schemas;
typed driver registry identity and actual compatibility through restoration.
Original complete named SourceSet, versioned binding revisions, layout and
original source barrier; private authority/grant, protected metadata and
provider/Vault signing each separately authorized. No immutable history,
metadata, retained version or registry install implies runtime execution.
Shared `aw-process` owns one Process lifetime and factual output/stop/
Occupancy; keep strict ClosedDescendants unsupported where not proven;
preserve frozen release/0.17 Sandbox/mount/config-v13 implementation.

### Current owner/source map (use exact paths from §8)

| Owner | Actual current responsibility |
|---|---|
| `crates/aw-agent-core/src/{agent,journal,control,source_driver,sandbox_driver,registry,vault_provider}.rs` | Original Agent/TurnJournal and EventInput forwarding; cooperative verified default-provider cancellation; stable driver/typed leaves and tool authority. |
| `crates/aw-store/src/{agent_owner,agent_host,history_owner,actor_admission,actor_queue,agent_input_plan,journal}.rs`, `context/mod.rs` | Agent CAS/ACL, actual history/disclosure, original Input/queue and Turn custody, current authorization/identity, exact direct native scope and factual terminal settlement. |
| `crates/aw-store/src/sandbox_owner.rs`, `sandbox_owner/{execution,grants,effects,source_bindings}.rs` and submodules, `effects/journal.rs` | Sandbox lifecycle, original source claims and exact Tool provenance, live owner-local SandboxExecution, original durable grants and barriers, pre-tool Run restart, exact driver/Sandbox source-effect recovery and whole-Run reconciliation through `effects/journal/run_recovery.rs`. |
| `crates/aw-store/src/{construction_receipt,source_barrier,coordination,cold_effect_reconciliation,source_compatibility}.rs` | Original operation/replay/claim, all-source mutation barrier, owner incarnation and writer scope, immutable original recovery and retained dependency checks. Do not add second cleanup ledger. |
| `crates/aw-store/src/checkpoint_owner.rs` and `checkpoint_owner/{capture,restore,retirement}.rs` | Immutable history and SourceSet; exact capture/restore/abandon/retire/retained anchors, existing Prepared constructor and original replay. |
| `crates/aw-git/src/source_driver.rs` and restore/replacement/tree modules | Exact Git capture, isolated marked restore, immutable retention, original partial restore/derive/replace recovery. No ambiguous destructive cleanup. |
| `crates/aw-host/src/{source_git,source_approval,source_filesystem,source_checkpoint,source_process,source_authority,checkpoint_baseline}.rs` | Independent live native approval, held guard and registered driver, protected Git administration, source-native filesystem, actual Process/Vault projection lower contracts, trusted capture/restore/retention, original per-effect recovery. |
| `crates/aw-tools-adapter/src/{native_filesystem,private_artifacts,process,local_tools}.rs` and `aw-tools-fs-unix` / Windows counterparts | Descriptor-backed native access and exact private artifacts; source single-link checks, original artifact registry cleanup; Windows strict source route fails closed. |
| Vault grant/signing/secret-store and actual host composition (see `0e68089`, `7f9a2f6`, `bcd1832`) | Private existing provider, grant/binding RPCs, exact live signing broker, provider-authorized entry metadata, no implicit key or execution grant. |
| `src/{checkpoint_capture,checkpoint_restore,checkpoint_retention,git_maintenance,private_approval,sandbox_create,sandbox_derive,sandbox_source_attach,sandbox_retention,sandbox_source_rpc}.rs` | Actual narrow offline capture/restore/recovery/abandon/retention and unused-Sandbox Git lifecycle; one original owner, approved private physical layout; stdio sources.set delegates these owners. |
| `src/{native_source_root,native_source_recovery,agent_lifecycle,actor_owner,sessions,headless,main_full}.rs` | Original CLI/stdio Host, exact native root activation, cooperative withdrawal, exact offline native artifact proof, original queue/Actor service; raw prompts disabled for owner-bound stdio. |
| `tests/native_source_rpc.rs`, `src/checkpoint_retention.rs` test module, `crates/aw-host/src/source_process.rs` tests | Existing grouped real executable Git/SQLite/loopback provider crash/restart/withdrawal and original physical custody tests. Extend these at coherent boundaries; avoid fixture proliferation. |

Schema lineage: v38 Agent/ACL, v39 principals/groups, v40 history/disclosure,
v41 Sandbox, v42–43 input/replay, v44–54 Events/Handlers/cutover, v55 bindings,
v56 Checkpoint/SourceSet, v57 construction custody, v58 SandboxGrant, v59
VaultGrant, v60 Project construction origin. Keep old compatibility only
where required; Phase 7 contracts after proof, not a premature clean-up.

## 4. Subsequent delivery summary — do not duplicate implemented features

The precise signed path lists, full approval/wire formats, exact request
identities, replay/cleanup decisions, validation and limits appear in §8.
This summary is not an alternative specification.

| Cut | Landed behavior |
|---|---|
| `78a4c54` | Explicit authenticated replay-safe logical checkpoint retirement/delete, separate from physical cleanup. |
| `0e68089` | Configured existing signing Vault activation and Agent binding RPCs with exact current scope. |
| `0c9eab3` | Offline approved Git checkpoint-retention reconciliation; only actual owned retained anchors. |
| `c99ff54` | Actual configured offline Git checkpoint capture and exact original recovery; no auto fallback. |
| `5cfc6f6` | Actual offline captured-version Git restore, exact approval/Prepared/replay/recovery. |
| `2291ac3` | Exact abandonment of original unpublished capture/restore effects, no broad cleanup. |
| `29e4d4d` | Offline closed Git Sandbox retention reconciliation. |
| `7f9a2f6` | Explicit live configured signing broker via authenticated stdio. |
| `bcd1832` | Independently provider-authorized Vault entry refs metadata, redacted default. |
| `8e0c950` | Independent exact source identity disclosure in existing metadata surfaces. |
| `bab8987` | Standalone Git Sandbox derivation from approved exact current parent, recovery/abandonment. |
| `8532f5e` | Standalone retained-version Project baseline construction, exact recovery/abandonment; shared lease-backed pinned Git layout. |
| `6974a4b` | Unused-Sandbox exact source attachment including first-source reservation. |
| `0110a2c` | Exact replacement with separately authorized post-release continuation; preserve predecessor or held gap. |
| `6cdfd88` | Named and final-source removal/release; exact historical removal replay never touches reattachment. |
| `b8564e3` | Authenticated unused-Sandbox source setter using same attach/replace/release owners; host-controlled approval, not RPC paths or version/recovery selectors. |
| `fdcdb54` | Complete omitted EventInput journal forwarding and stable-child BudgetJournal adapter, real causal regression; fix durable-only workspace guard. |
| `7b92686` | Exactly 38 formatting-only files; previous 41-path ownership misclassification resolved; published clean tree. |
| `e34da44` | Original live native Actor/Turn admission; exact scope/owner/registry/queue/dispatch/context/tool/provenance gates; real Git lifecycle. |
| `1215c2e` | Queue revision/CAS and local disclosure history correction; Actor 46/46, full build restored. |
| `c963f43` | Actual configured native Git CLI/stdio root activation, fresh grant CAS and separate held-open CAS. |
| `3e4132b` | One-way live approval withdrawal and cooperative cancellation, original request-ID gate before concurrent reader effects. |
| `7b5dae5` | Exact pre-tool original Run restart and one-effect native artifact recovery, no whole-Run clearance. |
| `a747e78` | Exact original terminal direct native Run reconciliation from all positive release facts; hazard, original Input and queue disposition, no provider replay or generic acknowledgement. |

### Important production contracts now available

The previous lower owners and narrow empty-baseline stdio surfaces remain
available. See the exact original delta for each command/approval and
`aw <command> --help` before invoking. Do not use real user state for
qualification.

- `checkpoint_create`, `checkpoint_restore` (history/empty Auto, taskless,
  independently approved empty layout), `checkpoint_delete`; offline
  `checkpoint-capture`, `checkpoint-restore`, `checkpoint-retention` with
  explicit recovery/abandonment for original operations where supported.
  Captured-source host RPCs and task-bearing/cross-Project restore remain
  held; offline captured Git capture/restore is implemented.
- Configured signing Vault and binding RPCs, `signing_broker_sign`, current
  provider-authorized entry metadata. Redacted ordinary reads; separate
  independent source metadata approval. No new disclosure of paths, anchors,
  provider secrets or execution capabilities.
- `sandbox-create`, `sandbox-derive`, `sandbox-source-attach`,
  `sandbox-source-replace`, `sandbox-source-release`, `sandbox-retention`:
  ordinary private Git checkouts/named layout, exact source set, version/
  origin, revisions and owner. Original Prepared/receipt/retention owner.
  Exact recover/abandon flags, explicit replacement continuation. No
  ambient adoption or force cleanup. Authenticated `sandbox_sources_set`
  logical ref/name/typed SourceRef/policy/rev or explicit null; approval
  selects actual version/layout/mode. Offline RPC invocation recovery uses
  actual `--agent-rpc-invocation` flag; no fresh effect in that namespace.
- Actual source root:
  ```text
  aw rpc --agent-stdio --agent-actor-owner --state-dir <existing private Store>
    --session-id <exact ID> --session-branch <ID-or-name>
    --agent-native-source-root <private git-native.json directory>
    --agent-native-source-grant-rev <expected revision>
    [--agent-native-source-open-rev <expected Agent revision>]
    --tools-mode rw --tools-allow read,write
  ```
  Current live independent policy and original native registry, exact saved
  layout/Agent/actor/writer/complete binding set. Fresh explicit grant CAS
  on process restart, held open CAS when required. No ambient tools, raw
  prompts, additional runtime, routing, shared/participant input, subagents,
  Graph/Process/shell, arbitrary resource surfaces or auto wake. Same original
  stdio queue/query/step/cancel. Durable open/grant intent alone is not a
  live authority; separate grant and open transactions can leave factual
  intent on failed startup, never a surviving executable policy.
- `native_source_withdraw` strict empty params on that bound local connection:
  close new live approval, request cooperative cancellation, retain already
  admitted guards. Idempotent with distinct transport IDs; duplicate request
  IDs rejected before reader effects. No provider/physical stop proof,
  durable grant mutation, arbitrary remote/model control, or automatic
  restoration of live authority. Config file editing alone is not revocation.
- `aw native-source-recover <private-recovery-approval.json>` in the actual
  original artifact directory, exact Store/Agent/Sandbox/Turn/call/driver,
  current binding/layout identity and independent permanent quiescence.
  Actual private registered artifact cleanup, preserve foreign lookalikes,
  original barrier release, terminal replay without probing old Git. Only
  one original source effect; no Run-hazard clearance, automatic Input/queue
  settlement or paid retry. Ordinary private Git checkout first cut only.
  Exact source-bearing pre-tool Run restart preserves interrupted_unknown
  attempt/usage and original Input/queue uncertainty, with no fabricated
  ToolStarted or provider reply.
- `aw native-turn-reconcile --state-dir <existing-private-Store> <canonical-Agent> <original-Turn>`
  reconciles the exact attached terminal direct native Run of a prior
  stopped/fenced exclusive owner using complete positive original release
  facts (or no tool intent). Original Manage/Project/Session writer, scope,
  Input/queue identity and unchanged bound layout are checked. Original
  Run hazard and Input/queue terminal facts settle atomically; unknown
  provider attempt/usage and immutable Turn remain unchanged. Replay is
  idempotent and can finish the original private payload unlink. Missing,
  ambiguous, unclaimed, mixed-driver or unsupported tool intent refuses;
  no physical recovery, grant or activation implied. See `a747e78` in §8.

## 5. Next work and acceptance — priority from signed baseline

The previously occupied whole-Run checkpoint has landed. Do not repeat its
narrow direct native reconciliation, or infer broader authority from it.
The next priority is positive original route/no-start evidence for unclaimed
ToolStarted (including loss between journal intent and claim), followed by
independently approved linked-layout and Process recovery. Revalidate HEAD,
current signed delta and actual ownership before choosing a slice.

| Boundary | Remaining work / closure |
|---|---|
| 1. Original whole-Run reconciliation (direct native cut landed) | `a747e78` settles the exact original Run hazard and Input/queue from all positive original native release facts; partial proof and unsupported intents refuse. Exact replay, actual restart and subsequent queue admission qualified. Broader intent types remain open under the following boundaries. |
| 2. Unclaimed ToolStarted and broader interruption | Absence of claim is not physical no-start. Need actual original route/no-start provenance, and proof for each unclaimed native or Process intent. Do not infer all effects from a single source barrier. Actual executable kill during native mutation has not yet been simulated; existing Host interrupted-custody tests passed. |
| 3. Production physical recovery and authority | Independent linked-checkout/worktree/admin/backing and actual original artifact namespace proof; permanent native worker quiescence and Process/descendant proof. Existing private ordinary checkout/pins/leases are not general OS containment. Strict Linux ClosedDescendants unavailable where unsupported; Windows strict source route and native Job runtime qualification remain deferred. Do not change frozen physical Sandbox. |
| 4. Complete source-aware runtime routes | Native direct owner-only works. Remaining actual source-aware Job/Process/Graph/extension/interactive dispatch and physical authority through existing Process/Job owners, multi-source policy; bound-Agent structural mutations require actual quiescence; shared/forked/participant source execution and legacy participant Agent ACL/access_generation dispatch are separate boundaries. |
| 5. Vault and protected Views | Reuse configured actual signing provider/grants/broker/entry disclosure. Complete actual production Vault Process dispatch, scoped socket/file/env projection, provider-held current authority through use/publication, remaining protected metadata/Views. No parallel SecretStore or inferred grant. |
| 6. Host Sandbox/checkpoint surfaces | Original `sandbox.create` production host surface (offline create/derive and sources.set already implemented); actual captured-source capture/restore RPC, encrypted task-bearing and cross-Project restore with independent current authority/activation; mixed/ephemeral/unversioned layouts, broader physical retention authority/Project retention-admin and remaining exact host RPCs. Never retarget bound Agent or add alternative constructors. |
| 7. Registry closure | Durable compatibility/retention/receipt/live dependency enumeration before removing/replacing definitions. Typed leaves staged into one final ExtensionRegistry Phase 5; not another catalog. |
| 8. Formal Phase 3 exit | Grouped actual production admission, physical authority, containment, recovery and public surface gates from sealed IMPLEMENTATION and live TODO. Keep phase unchecked until verified; narrow native execution is not generalized acceptance. |
| 9. Phases 4–7 | Jobs pagination/high-water/swap/ancestor fences, actual Agent lifecycle and staged input/control convergence, typed ExtensionRegistry/views/context/state/hooks, dynamic Process Extensions/TS/JS SDK, compatibility contraction after drain/restart, final Rust/Nix/native/cross-repo qualification and separately authorized publication/repin. |

If original owners remain occupied, select one genuinely independent real
consumer or blocker only after checking the live plan and ownership. Do not
proliferate alternative offline commands, change the architecture to avoid
the original owner, or turn validation into a new implementation project.

## 6. Validation truth, corrected blockers and limitations

This handoff verified signed chronology and source documents, and independently
reran the actual native executable crash/recovery integration against `a747e78`:
`cargo test --locked --offline --all-features --test native_source_rpc -- --nocapture`
(L5 Rust 1.95.0; AW_GIT/AW_BASH set to host executables), 1/1 in 19.82s.
No broader runtime suite was repeated. Per-cut exact validation, corrected
fixture issues, negative cases, build modes, durations and failures are
reproduced in §8.

- Last signed `a747e78` (recorded owner validation): actual executable
  native RPC/crash/whole-Run 1/1, Agent lifecycle 3/3, Store Sandbox 4/4,
  Input admission 2/2, queue 8/8, original recovery 2/2, Host native/Process
  2/2, Actor 46/46, strict affected all-feature/all-target Clippy,
  durable-only/minimal all-target checks, full CLI build/version/help and
  scoped fmt/diff passed. Actual process loss after real native write,
  partial-proof refusal, per-effect physical cleanup, original whole-Run
  disposition and exact replay qualified. Loss inside filesystem mutation,
  unclaimed intent and general Process containment remain unqualified.
- `7b5dae5`: actual executable crash/recovery 1/1, Host native/
  Process 2/2, Store Sandbox 4/4, source barrier 1/1, Actor 46/46, Agent lifecycle
  3/3, strict all-feature/all-target Store/Host/CLI Clippy, durable-only and
  minimal all-target checks, full CLI build/version/help, scoped fmt/diff
  passed. Rust 1.95.0, rustfmt 1.9.0 on L5. Actual process kill was before
  first tool intent; native write recovery used the actual private artifact
  registry fault fixture. No whole-Run/physical Process clearance inferred.
- `3e4132b` qualified real active provider withdrawal, detached worker guard
  drain, original unverified provider attempt and next pending Input; Actor
  46/46, headless 8/8, Agent lifecycle 3/3, Host native/Process 2/2,
  prior stdio 3/3, Core journal 14/14, strict and feature/build gates green.
- `1215c2e` resolved the prior Actor 44/46 finding (queue-revision and
  shared-Session permission fixture; actual local history double projection).
  Historical pre-native executable reproduction is not an exact parent
  rebuild. Final Actor 46/46, History 4/4, queue 8/8, staged plan 1/1,
  checkpoint 4/4, Agent lifecycle 3/3, stable child 2/2 and full executable
  build passed; earlier 180s binary-link timeout resolved. Legacy participant
  Agent ACL/access_generation dispatch itself remains separate.
- `fdcdb54` resolved missing EventInput bridge, added stable-child adapter,
  and corrected durable-only non-workspace field feature guard. No longer
  report that old binary blocker as current. Clean committed tree built
  and pushed at `7b92686`; original formatting-only paths were not parallel
  feature work. The subsequent native recovery changes are now signed at `a747e78`.
- Previous offline real Git/SQLite lifecycle, Store and Host grouped tests
  and signing/metadata/stdio tests green at their recorded cuts; see exact
  records. Do not infer full workspace pass, cross-platform or new physical
  authority from earlier focused tests. Existing feature-specific dead-code
  warnings and prior broad CLI inventory discrepancy remain historical
  qualifications unless corrected by a demonstrated run. Earlier five
  legacy Store failures (239/244 combined run) not certified all resolved
  by focused checks; inspect actual current tests before release.
- Pinned Nix Rust 1.98.1 qualification was not repeated. Earlier environment
  / archive / CA obstacles are preserved in Appendix A. Windows-native
  runtime, actual Bubblewrap worker-retirement, broad Process containment
  and cross-repo integration still require the stated real gates. No claims
  of fresh dotlink publication, retargeting, pinned qualification or release.
- Do not count new uncommitted work as validated. Reconcile the current
  recovery workstream only from its actual completed owner results.

## 7. Working constraints and safe checkpoint procedure

- **L5 only** for source authoring (dotlink---l5). AW:
  `/home/pvl/spaces/abird/src/aw`; dotlink:
  `/home/pvl/spaces/abird/src/dotlink`; frozen read-only:
  `/home/pvl/spaces/abird/src/dotlink-017-mounts`.
  No A1, other source-authoring connector, new worktree, or reserved
  `.agents/plans/ux/**` inspection/edit/staging. Do not touch another
  agent's work or staging. Respect AGENTS.md and coordinator plan ownership.
- Each implementation turn approximately 30 minutes, stop at next coherent
  tested checkpoint. Elegant, simple, clear, intuitive, composable Rust
  library. Favor static/zero-cost abstractions where useful, straightforward
  performance improvements, targeted optimization of real hot paths, not
  convoluted maintenance. Preserve reusable primitives for future models/
  hosts; no architecture churn, no unnecessary tests/evidence granularity.
- Use actual L5 environment and original real fixture paths, e.g.
  `export AW_GIT="$(command -v git)" AW_BASH="$(command -v bash)"`.
  Locked/offline cargo; relevant owner test groups, strict affected
  all-feature/all-target Clippy, durable/minimal checks, scoped fmt/diff,
  actual production integration where needed; no blanket test claims.
  No real user grants, source changes, provider calls, runtime database or
  credentials in fixtures/docs. Full/minimal/stateless and no_std/alloc
  dependency boundaries maintained.
- Discover exact `mcp__dotlink___l5__` tools if needed. Long shell command
  background:true with bounded timeout and original job ID. Poll job_get,
  inspect job_output as needed, ack only own completed jobs; don't rerun
  a durable job because its initial response ended, cancel/ack another
  agent's job, or promise background work. If interrupted revalidate
  actual HEAD/owned paths and original durable job before continuation.
- Recheck expected HEAD/main and scoped ownership before edit and commit.
  Keep concurrent paths opaque. Update CURRENT_HANDOFF and active plan TODO
  in agreement with their owner, actual tests/results and remaining work.
  Exact path-scoped diff/stat, private index/tree verification, signed
  expected-parent commit only own changes; no destructive reset/stash or
  history rewrite. Verify parent/tree/signature and scoped clean state.
  Do not write a commit merely to include its own hash. If another owner is
  preparing an expected-parent checkpoint, coordinate before advancing HEAD.
- Signing verification: existing configured public user.signingkey and
  temporary allowed-signers file for the expected signer (see Appendix A
  §7); compare expected ED25519 identity; never disable signing or include
  secrets. No push, publish, tag, deploy or repin without separate explicit
  authorization. Frozen release remains read-only.

## 8. Complete subsequent signed implementation ledger

These are the exact 24 first-parent checkpoints from the previous signed
documentation checkpoint to the last verified signed implementation. Every
non-formatting section is copied verbatim from the original newest
CURRENT_HANDOFF delta at that commit, not reconstructed from a conversation.
The path list comes from that commit's tree diff. All original validation,
limits, rejected cases, decisions and historical next-action wording are
retained. Where older deltas say "journal occupied", "durable binary
blocker", "source admission held", or "remote 4ddeed8", use the newer
checkpoint and §§1–6, not the obsolete instruction. Original code is
available by its exact Git commit and original paths.

### `78a4c54` — Expose replay-safe logical checkpoint retirement through trusted stdio

Commit: `78a4c54c1bd33e93b395550df7c61433d4c3edf1`

Parent: `94838c0caf1da105a7cf001892d630eaf66c99ec`

Paths in signed cut (7):

- `.agents/docs/CURRENT_HANDOFF.md`
- `.agents/plans/dl200-unified-jobs-agent-events-2026-11-20/TODO.md`
- `crates/aw-store/src/checkpoint_owner.rs`
- `crates/aw-store/src/checkpoint_owner/retirement.rs`
- `crates/aw-store/src/lib.rs`
- `src/headless.rs`
- `src/main_full.rs`

**Original record (historical; superseded next-actions stay verbatim):**

## Latest local implementation delta — 2026-11-25: replay-safe logical checkpoint retirement

Parent: `94838c0caf1da105a7cf001892d630eaf66c99ec` (comprehensive handoff
refresh; preceding implementation `ffa8fc940fd82468925be3505adf7aa6082399b4`).
Both signatures verified. Original Agent, Actor/Turn journal and resource CLI
owners still concurrently occupied; this independent resource slice leaves
source-bearing admission held. L5 only.

- New optional `CheckpointDeletePort` on the existing authenticated
  `StdioAgentStatePort`. Explicit local Actor-owner stdio
  `--agent-checkpoint-delete`, independent of create, read and restore.
  The existing exact durable Session/tools-off restrictions remain.
  Request `checkpoint_delete` accepts only `id`; ordinary connection
  duplicate-ID/budget/parameter gate precedes dispatch. No client-supplied
  cleanup flag, authority, source selector or driver/provider locator.
- `SessionStore::checkpoint_delete_host` composes the original retirement
  owner (`retire_in` also used by `checkpoint_delete`). One immediate Store
  transaction checks current source Agent Manage and exact Project scope,
  rejects unresolved restores, and retires the row without rewriting
  history, advancing Agent rev or touching retained anchors. No implicit
  Project-admin capability or physical deletion.
- Existing immutable indexed `commit_log.event_id` owns replay, derived
  from active user + namespaced request ID (`rpc:stdio:checkpoint-delete:{id}`
  on stdio); exact checkpoint ID in the event entity is the complete request
  semantics. Replay precedes fresh admission; differing target denied.
  `checkpoint.retired` is the one actual transition. A new authorized
  request on an already-retired row receives its own local-only
  `checkpoint.retirement.acknowledged` fact so that its ID cannot later be
  reused for another target. Exact replay appends no event and returns
  `retired`, or opaque `prior_invocation` after loss of current Manage or
  Project scope. No checkpoint metadata in either response. No new ledger,
  schema, event delivery route or driver owner.
- Retired anchor rows remain the existing cleanup intent; physical release
  requires separately authorized exact external/provider fences and the
  original retained-source reconciler. The RPC never invokes cleanup,
  probes drivers, materializes sources or implies GC safety. Complete
  physical retirement/recovery integration and Project retention/admin
  authorization remain held.

Validation on L5 (Rust 1.95.0): checkpoint owner group **4/4** (capture,
restore, original retention and host retirement; retained anchors, single
actual retirement, current Manage loss, replay with missing driver), headless
protocol **8/8**, actual Store-backed metadata/construct/restore/delete
port **1/1** (wrong caller/Project, exact vs mismatched replay, new no-op
request identity, opaque prior invocation, reopen/rebind, unchanged Agent
rev). Strict Store/CLI all-feature/all-target Clippy, durable-only lib and
minimal all-target checks, full CLI build, real flag help and required Actor
owner rejection smoke, scoped fmt/diff passed. Initial command used the
binary name rather than Cargo package `aw-cli`; corrected and reran the
remaining gates successfully. Existing durable/minimal dead-code warnings
remain. CLI smoke tests opt-in parsing, not a live provider Session. Shared
builds include concurrently owned dependencies; commit contains only owned
paths. Pinned Nix 1.98.1, native platform/Bubblewrap and unrelated broad
qualification not rerun. Store v60, Git recovery v4; no publication.

Next: exact live source-aware Actor/Turn admission when original journal,
context and queue owners are free. Otherwise take the next independent
production authority/containment or physical recovery integration from the
comprehensive handoff. Configured Git/signing approval activation and
remaining source-bearing capture/restore, task-bearing restore, protected
metadata disclosure, physical retention and other Sandbox/Vault authority
remain held. Do not repeat the completed logical checkpoint RPC slice.


---

### `0e68089` — Activate configured signing Vault through trusted stdio

Commit: `0e68089d9f5983b27325548fb667aa1940e45bb1`

Parent: `78a4c54c1bd33e93b395550df7c61433d4c3edf1`

Paths in signed cut (7):

- `.agents/docs/CURRENT_HANDOFF.md`
- `.agents/plans/dl200-unified-jobs-agent-events-2026-11-20/TODO.md`
- `crates/aw-store/src/lib.rs`
- `crates/aw-store/src/vault_grants.rs`
- `crates/aw-store/src/vault_signing.rs`
- `src/headless.rs`
- `src/main_full.rs`

**Original record (historical; superseded next-actions stay verbatim):**

## Latest local implementation delta — 2026-11-25: configured signing Vault activation and binding RPCs

Parent: `78a4c54c1bd33e93b395550df7c61433d4c3edf1` (replay-safe logical
checkpoint retirement), signature verified. Original Agent/Actor/Turn
journal and resource CLI owners remain concurrently occupied; source-bearing
admission stays held. L5 only.

- Explicit local Actor-owner stdio `--agent-signing-vault-root` activates the
  existing configured signing provider in the typed VaultProvider registry,
  retaining its live handle for the exact bound Agent. Requires the original
  tool-free durable Session/Actor host. The provider directory must already
  be canonical/private and contain the existing validated configuration and
  encrypted keys. Observed execution/Store layout overlap is refused;
  the trusted host must independently protect aliases, ancestors, mounts
  and other writers for the provider lifetime. No physical containment
  claim, implicit grant, model-supplied path, key, actor or scope.
- Optional `AgentVaultPort`: `agent_vault_list(ref=.)` requires the explicit
  host metadata capability and current Manage; only current exact-Agent
  redacted binding summaries (name/projection/grant revision/status), never
  provider/entry/authority/key metadata. `revalidation_required` is not
  authorization. `agent_vault_set(ref=., name, binding, rev)` accepts the
  exact typed entry/projection or explicit null to remove. Only configured
  broker/env decisions are supported. No broker invocation or Process
  admission RPC. Startup does not grant any Vault entry.
- Both original grant mutations and authenticated host mutations share
  the original Store transaction body. Host replay uses the existing
  indexed immutable commit-log identity (active user + namespaced request
  ID), original typed request fingerprint including literal contextual
  selector, and exact settled Agent/revision. Replay lookup precedes
  contextual resolution/provider admission; fresh mutation rechecks
  Manage, writer, CAS and the actual live provider guard through the same
  commit. Even an accepted no-op consumes the identity. Exact replay does
  not regrant or append a fact; mismatched replay denied; lost disclosure
  returns opaque `prior_invocation`. No parallel ledger/schema, secret
  receipt or new mutation owner. Removing a binding never removes keys.
- Fixed a preexisting tool-free startup mismatch: local durable hosts
  no longer register model-facing Event tools in tools-off mode, so the
  real Actor-owner attachment can enforce its existing no-tools guard.
  Tool-enabled Event registration and the Store Event owner are unchanged.

Validation: on L5 (Rust 1.95.0): existing signing Vault owner group **2/2**,
headless protocol **8/8**, source-Process integration **2/2**; actual
configured Host + Actor attachment + stdio dispatch regression **1/1**
(after the tools-off startup correction), including live broker proof,
replay after withdrawal/restart, wrong authority/selector/projection,
no-op identity consumption, removal preserving the encrypted key and
redacted metadata. Strict Store/Host/CLI all-target/all-feature Clippy,
durable-only lib and minimal all-target checks, full CLI build and actual
flag/required Actor-owner smoke passed. Initial lint caught an unnecessary
unit expression; corrected before the final strict run. Existing
durable/minimal dead-code warnings remain. No live model request.
Pinned Nix/platform qualification and broad unrelated suites not rerun.
Store v60, Git recovery v4; no publication.

Next: exact live source-aware Actor/Turn admission when original journal,
context and queue owners are free; otherwise independent configured Git
authority/physical recovery or another remaining substantive Sandbox/Vault
integration. Configured signing activation and local redacted list/set
are landed; production broker/Process dispatch, independent provider and
protected metadata authority, other Vault projections and source-bearing
admission remain held. Do not infer physical isolation or provider access
from the management port.


---

### `0c9eab3` — Reconcile retired Git checkpoint retention through trusted offline maintenance

Commit: `0c9eab3e8566fb9fc3fddc6a7a708f9b2dbd05ed`

Parent: `0e68089d9f5983b27325548fb667aa1940e45bb1`

Paths in signed cut (8):

- `.agents/docs/CURRENT_HANDOFF.md`
- `.agents/plans/dl200-unified-jobs-agent-events-2026-11-20/TODO.md`
- `crates/aw-git/src/source_driver.rs`
- `crates/aw-host/src/source_checkpoint.rs`
- `crates/aw-host/src/source_checkpoint/capture.rs`
- `crates/aw-store/src/checkpoint_owner/retirement.rs`
- `src/checkpoint_retention.rs`
- `src/main_full.rs`

**Original record (historical; superseded next-actions stay verbatim):**

## Latest local implementation delta — 2026-11-25: offline Git checkpoint retention reconciliation

Parent: `0e68089d9f5983b27325548fb667aa1940e45bb1` (configured signing
Vault activation), signature verified. Agent/Turn journal and resource CLI
owners still occupied; independent maintenance slice, L5 only.

- The original retained-source reconciler now has a fenced variant. Read
  the exact retired SourceSet under current Manage, unresolved restore and
  shared retention checks; acquire independent read-only approval outside
  SQLite; recheck the same set and authority under the immediate transaction
  before the existing cleanup claim. A denied preflight creates no new
  Unknown custody. The original compatibility method delegates to it.
  The live guard survives exact external effects and factual settlement;
  failure after claiming retains the original set and Unknown hazard.
- Git capture/retirement host and offline registered-driver path share one
  implementation. Verify and retain the original Repository objects for
  the complete selected set, then reuse exact no-deref expected-OID release
  on those objects. No rediscovery from stored locators after authorization.
  No new replay ledger, schema or driver registry. Already-cleaned retirement
  skips authority callback and Git lookup, even if the original root or driver
  has disappeared.
- Production workspace-feature CLI: `aw checkpoint-retention <absolute-private-approval.json>`.
  Explicit trusted local maintenance, **not** an Agent/model RPC, and never
  automatic. Requires an already existing private Store, exclusive owner,
  current source-Agent Manage, and an exact independent administrative
  approval. Reuses `sessions::open_sqlite_owner` and the installed Git driver
  (`AW_GIT` / build-pinned Git). The operation only releases exact retired
  Git refs and reconciles the existing Store; no live-checkpoint retirement,
  branch/index/HEAD/worktree deletion, GC, activation or inference.
- Approval format v1 (strict bounded JSON, max 1 MiB), in an existing
  owner-private canonical directory outside the Store and checkout roots:
  `version`, `store_directory`, `store_id`, `store_generation`, `manager`
  (authenticated OS PrincipalId), `checkpoint`, `repositories` (each
  `{name, repository, repository_identity:[volume, object]}`). Complete
  selected set in canonical name order; original anchor must belong to
  that checkpoint. The host chooses identities independently, never from
  a persisted grant or client path. Private ordinary checkout roots only;
  linked-worktree pointers/separate common-directory mappings unsupported.
  A host approval file is read under a real exclusive advisory lease held
  through settlement. Cooperating host writers must lock the same inode
  before editing/withdrawing; no replacement while live. The operator MUST
  independently protect the Store, approval, Git administration, objects,
  ref namespace, ancestors and aliases and exclude external writers/other
  retention users throughout. Directory pins and the lease alone are not
  kernel containment or cross-Store physical proof. No automatic general
  Git-native approval activation or broad cleanup permission.

Validation (L5, Rust 1.95.0): Store checkpoint suite 4/4; real Git
repository suite 33/33; Host source-checkpoint lifecycle 1/1; new offline
reconciliation 1/1 (live/incorrect approval denial, no preflight hazard,
changed-ref Unknown, exact restart cleanup, unchanged HEAD/index/worktree,
terminal replay without checkout/driver). Strict all-feature/all-target
Clippy for Store/Git/Host/CLI, durable lib and minimal all-target checks,
full binary build and actual required-approval CLI smoke all passed.
Initial empty Git filter corrected with the real repository suite; initial
fixture compile error (missing SessionBackend import) corrected. Existing
durable/minimal dead-code warnings remain. Pre-existing CLI inventory
fixed flag count differs from the preceding built binary; broad CLI
inventory suite and pinned Nix/native cross-platform qualification not
rerun. No deployment or publication.

Next: exact live source-aware Actor/Turn admission if the original owners
are free. Otherwise configured Git native authority activation, or the next
independent substantive source/Sandbox/Vault authority path. Offline Git
checkpoint retention now has a real narrow host consumer; general physical
containment, cross-Store/provider exclusion and Project retention-admin
capability remain outstanding. Source-bearing execution, capture/restore
RPCs and other projections remain held. Do not treat logical retirement or
this exact maintenance approval as wider execution or materialization access.


---

### `c99ff54` — Capture configured Git checkpoints through trusted offline host

Commit: `c99ff5478d657a56f61cebe50fdef01dfff90ac7`

Parent: `0c9eab3e8566fb9fc3fddc6a7a708f9b2dbd05ed`

Paths in signed cut (12):

- `.agents/docs/CURRENT_HANDOFF.md`
- `.agents/plans/dl200-unified-jobs-agent-events-2026-11-20/TODO.md`
- `crates/aw-host/src/source_checkpoint/capture.rs`
- `crates/aw-host/src/source_git.rs`
- `crates/aw-store/src/checkpoint_owner.rs`
- `crates/aw-store/src/checkpoint_owner/capture.rs`
- `crates/aw-store/src/checkpoint_owner/capture/recovery.rs`
- `crates/aw-store/src/lib.rs`
- `src/checkpoint_capture.rs`
- `src/checkpoint_retention.rs`
- `src/git_maintenance.rs`
- `src/main_full.rs`

**Original record (historical; superseded next-actions stay verbatim):**

## Latest local implementation delta — 2026-11-25: configured offline Git checkpoint capture and exact recovery

Parent: `0c9eab3e8566fb9fc3fddc6a7a708f9b2dbd05ed` (offline Git retention
reconciliation), signature verified. Agent/Turn journal and resource CLI
owners still occupied; independent offline host slice, L5 only.

- Actual production consumer of the existing configured `git-native.json`
  approval: `aw checkpoint-capture --state-dir <private-store>
  <approval-root> <canonical-agent> <request-id>` with optional
  `--agent-source <name>` (repeat for exact named selection; default Auto),
  `--agent-note <note>` and `--agent-recover`. No new config schema; the
  existing config independently selects the exact Store generation, manager,
  actor, Agent, Sandbox revision, policy, and named binding/root identities.
  Offline capture requires manager = actor = authenticated local OS principal,
  existing exclusive Store owner, and the exact selected source set.
- The configured approval loader now composes a second independently
  authorized host-operation fence after current Store/source selection and
  before probing Git or provisioning private artifact namespaces. Existing
  configured/directed native callers share the same implementation. The
  offline command is explicit authorization of the bounded Git retention
  administration effect, separate from native filesystem read/write ceilings.
  It retains the live `NativeSourceApproval` read guard, approval file's
  exclusive advisory lease, and checked ordinary checkout/admin/object
  directory pins through the original Prepared/execute/inspect/publish owner.
  No SandboxGrant publication, Agent activation or inference. The host must
  protect all config, artifact, Store and Git backing, aliases and external
  writers/other retention users; this is not kernel or cross-Store isolation.
  Separate Git common directories and non-private checkout roots are refused.
- The capture owner retains its original request fingerprint (canonical Agent
  selector, canonical selection and note). Exact Applied replay skips approval
  loading and driver lookup, including retired results. Unresolved requests
  cannot be fresh capture; explicit `--agent-recover` checks the original
  complete semantic fingerprint before the original receipt/barrier is
  reclaimed. It can only inspect/publish already completed physical capture;
  incomplete/ambiguous retention remains unresolved and is never recaptured.
  Original generic trusted recovery APIs remain compatible. No second
  receipt, replay owner, schema or driver registry. CLI request namespace is
  `cli:checkpoint-capture:<request-id>`.
- Shared private Git maintenance helpers now serve both offline capture and
  retired retention reconciliation; no duplicate lease or checkout pin logic.
  No new cleanup/disclosure authority or runtime registration is inferred
  from this metadata/maintenance path.

Validation (L5, Rust 1.95.0): Store checkpoint owner 4/4, Host
source-checkpoint lifecycle 1/1, native source-Process integration 2/2,
grouped configured offline capture/recovery/retention regression 1/1.
The grouped real Git/SQLite fixture verifies stale approval and locked
config refusal, fresh capture, exact Applied replay without the config,
interrupted Prepared physical capture/restart, wrong request refusal
(including at the lower inspection boundary), exact recovery without
recapture, unchanged Agent/SandboxGrant/HEAD/index/worktree, and retained
unrelated live refs during retirement. Strict all-feature/all-target
Store/Host/CLI Clippy, durable lib, minimal all-target checks, full CLI
build, actual capture/retention help and required-argument smoke, scoped
fmt/diff passed. Existing feature-specific dead-code warnings remain.
The preceding Git repository implementation was unchanged; its 33/33
suite, broad CLI inventory discrepancy and pinned Nix/native-platform
qualification were not rerun. Physical effects tested only in private
fixtures; no actual user checkout captured, no publication.

Next: exact live source-aware Actor/Turn admission through the original
journal/queue/context owners if free. Otherwise independent substantive
physical source restore/reconciliation or protected metadata/Vault host
integration. Configured Git approval has an actual offline capture/recovery
consumer; native Actor tool activation, complete independent physical
containment, abandoned/incomplete capture cleanup CLI and captured-source
RPC/restore remain held. Do not confuse this offline host path with live
source-bearing execution.


---

### `5cfc6f6` — Restore captured Git checkpoints through trusted offline host

Commit: `5cfc6f632dce2f41a365fd131eb1dfc98bb1f59f`

Parent: `c99ff5478d657a56f61cebe50fdef01dfff90ac7`

Paths in signed cut (8):

- `.agents/docs/CURRENT_HANDOFF.md`
- `.agents/plans/dl200-unified-jobs-agent-events-2026-11-20/TODO.md`
- `crates/aw-host/src/source_checkpoint.rs`
- `crates/aw-store/src/checkpoint_owner/restore.rs`
- `src/checkpoint_restore.rs`
- `src/checkpoint_retention.rs`
- `src/git_maintenance.rs`
- `src/main_full.rs`

**Original record (historical; superseded next-actions stay verbatim):**

## Latest local implementation delta — 2026-11-25: independently approved captured Git restore and exact recovery

Parent: `c99ff5478d657a56f61cebe50fdef01dfff90ac7` (configured offline
Git checkpoint capture), signature verified. Original Agent/Turn journal
and resource CLI owners remain occupied; independent offline restore slice,
L5 only.

- Production workspace-feature `aw checkpoint-restore --state-dir <state>
  <approval.json> <checkpoint> <request-id>` with optional `--session-title`
  and `--agent-recover`. Taskless, same source Project, private history access,
  explicit local OS principal, existing exclusive Store owner. Uses original
  captured-source Git Prepared/execute/inspect/publish and original history,
  fresh Sandbox and Agent owners. Destination Agent remains held; no task,
  activation, inherited grant or credentials, or inferred destination profile.
- The restore approval is a separate independent physical/administrative
  decision, not native filesystem access or retained-source cleanup authority.
  Strict v1 private JSON (max 1 MiB) fields: `version`, `store_directory`,
  `store_id`, `store_generation`, `manager`, `checkpoint`, `binding` (the
  existing full non-secret SessionBinding, explicitly supplied by the host),
  `destination_identity:[volume,object]`, `repositories` (each `{name,
  repository,repository_identity:[volume,object]}`). The binding's tool_root
  and working_directory must equal the exact existing canonical private
  destination parent, disjoint from approval/Store/origin state. Every
  captured named Git anchor must match the exact selected repository and
  checkpoint; targets are direct children named by the SourceName, never
  arbitrary caller/descriptor locators. Fresh parent must be empty; recovery
  admits only original named directory entries, with exact driver marker,
  content and parent identity verification. Independent ordinary private
  origin checkout roots only, not linked/separate Git administration.
- Reuse the original offline Git approval lease, typed bounded private file
  loader, Store scope validation and checkout pins across restore/retention.
  The live host must independently exclude external writers, aliases,
  mounts, other Stores and retention users through settlement. Cooperating
  configuration writers must honor the held advisory lease on the same
  inode. This is not kernel isolation or automatic physical authority.
- Applied restore replay precedes configuration/driver/layout inspection;
  stable `cli:checkpoint-restore:<request-id>` namespace. Explicit recovery
  checks original semantic request fingerprint AND SessionBinding digest
  (no alternate baseline) before reclaiming the existing receipt/hazard set
  or probing a physical location. It inspects and publishes only the
  original completed restore; incomplete or ambiguous effects remain
  Unknown. Original generic restore recovery remains compatible. Corrected
  host recovery to keep the acquired fence alive through failed inspection's
  Unknown settlement as well as successful publication. No new schema,
  recovery descriptor, replay ledger or source registry.

Validation (L5, Rust 1.95.0): grouped real offline Git/SQLite
capture/restore/retention lifecycle 1/1, Store checkpoint owner 4/4,
Host source-checkpoint lifecycle 1/1. Grouped regression verifies exact
fresh and recovered worktree content, same retained history with fresh
local roots, held admission and empty queue, no new grants, refusal of
foreign destination entries and occupied approval, original candidate
identity across restart, wrong request/layout refused before inspection,
terminal replay without the approval/driver, unchanged source HEAD/index/
worktree and unrelated retention. Initial fixture expected a parent-Agent
link instead of a fresh history root; corrected to the existing contract.
Strict Store/Host/CLI all-target/all-feature Clippy, durable lib and minimal
all-target checks, full binary build, restore/capture/retention help and
required restore arguments smoke passed. Existing feature-specific warnings
remain. Unchanged driver/Process groups, broad CLI inventory discrepancy
and pinned Nix/native-platform qualification not rerun. Only isolated
fixture worktrees materialized; no real user restore or publication.

Next: exact live source-aware Actor/Turn admission if original owners are
free; otherwise original incomplete-capture/restore reconciliation and
remaining independent authority paths. Offline restore does not expose
source-bearing Actor admission, task-bearing/cross-Project restore, native
policy/grant publication, general physical containment, protected source
metadata or abandonment/cleanup CLI. Retain original source/driver custody
until exact proof; no blind retry or broad prune.


---

### `2291ac3` — Reconcile original unpublished Git checkpoint operations

Commit: `2291ac301201c00d09852ff3edf4637cfdcb8eff`

Parent: `5cfc6f632dce2f41a365fd131eb1dfc98bb1f59f`

Paths in signed cut (10):

- `.agents/docs/CURRENT_HANDOFF.md`
- `.agents/plans/dl200-unified-jobs-agent-events-2026-11-20/TODO.md`
- `crates/aw-host/src/source_checkpoint.rs`
- `crates/aw-host/src/source_checkpoint/capture.rs`
- `crates/aw-store/src/checkpoint_owner/capture/recovery.rs`
- `crates/aw-store/src/checkpoint_owner/restore.rs`
- `crates/aw-store/src/construction_receipt.rs`
- `src/checkpoint_capture.rs`
- `src/checkpoint_restore.rs`
- `src/checkpoint_retention.rs`

**Original record (historical; superseded next-actions stay verbatim):**

## Latest local implementation delta — 2026-11-25: exact offline capture/restore abandonment

Parent: `5cfc6f632dce2f41a365fd131eb1dfc98bb1f59f` (captured Git
restore), signature verified. Original Agent/Turn journal and resource CLI
owners remain occupied; independent original-custody cleanup slice, L5 only.

- Both workspace-feature offline commands `checkpoint-capture` and
  `checkpoint-restore` accept explicit `--agent-abandon`, mutually
  exclusive with `--agent-recover`. Supply the original request ID,
  semantic arguments and existing private approval. Cleanup authorization
  is separate from native tool access, capture/restore creation and logical
  checkpoint retirement. Successful reconciliation emits only
  `{"status":"rejected"}`. Never abandons an Applied checkpoint/Agent,
  creates a candidate, recaptures, rematerializes or broad-prunes Git.
- Capture uses the exact original request fingerprint before reclaiming
  existing custody, with the registered Git driver resolved lazily. Restore
  additionally checks the exact original SessionBinding digest and excludes
  independently selected baselines. Terminal Rejected replay checks the
  original receipt and candidate absence without reloading approval, driver
  or physical layout; request mismatch still fails. Restore's read-only
  replay lookup shares the original semantic/receipt validation, not a new
  ledger. Existing general trusted SDK cleanup methods remain compatible.
- The original source claim and all-source mutation barrier own cleanup.
  Check every original descriptor/location before Git release, then use the
  existing exact retention/scratch and worktree/partial-tree cleanup methods.
  Changed refs, modified/ambiguous worktrees and unproven scratch stay
  unresolved. Rejected and barrier settlement commit atomically only after
  every original resource is absent or released. The shared Store
  reconciliation keeps returned guards through final failure's Unknown
  settlement as well as success. Git capture, restore and standalone
  Sandbox cleanup hold the acquired physical fence outside the callback
  so it also survives provider error. No new schema, config format, driver
  descriptor or cleanup owner.
- The offline commands retain their existing narrow authority contract:
  exact current local manager/actor, private approval lease, original
  named roots and explicit operator Git administration/exclusion. Capture
  still requires a current matching configured native approval; restore
  remains same-Project/private/taskless with exact protected destination.
  The operator must have continuously protected original private candidate
  and scratch namespaces, Git backing and other retention users. Advisory
  leases and directory observations do not prove physical containment.
  Unmarked/ambiguous scratch or non-exact partial materializations remain
  held, as do cleanup under a changed capture binding and broader layouts.

Validation (L5, Rust 1.95.0): grouped real offline Git/SQLite
capture/restore/abandonment/retention lifecycle 1/1; Store checkpoint
owner 4/4; Host source-checkpoint lifecycle 1/1. Grouped regression
reuses the existing interruption fixtures and proves wrong original
request/layout refusal, changed retention/modified worktree preservation
and retained hazard, exact repair/restart reconciliation, absent private
candidates, Applied cleanup refusal, never-retry Rejected receipts,
terminal replay without config/driver, unchanged published resources
and source HEAD/index/worktree. Strict Store/Host/CLI all-target/all-feature
Clippy, durable lib and minimal all-target checks, full CLI binary build,
actual capture/restore help and conflicting recover/abandon rejection,
retention help and scoped fmt/diff passed. Existing feature-specific
warnings remain. Unchanged Git/Process suites, broad CLI inventory
discrepancy and pinned Nix/native-platform qualification not rerun.
Only isolated fixture effects reconciled; no real user cleanup or
publication.

Next: live source-aware Actor/Turn admission if original owners are free;
otherwise independent protected metadata or Vault/Process authority,
or exact closed Sandbox/materialization maintenance. Offline capture,
restore, original abandonment and retired checkpoint retention now have
actual narrow host consumers. General physical/provider exclusion and
remaining authority/activation gates remain held; do not repeat offline
lifecycle wiring or weaken admission to finish Phase 3.


---

### `29e4d4d` — Reconcile closed Git Sandbox retention through trusted offline host

Commit: `29e4d4d9c60ac8d762607305a68f5968d62b3e4e`

Parent: `2291ac301201c00d09852ff3edf4637cfdcb8eff`

Paths in signed cut (9):

- `.agents/docs/CURRENT_HANDOFF.md`
- `.agents/plans/dl200-unified-jobs-agent-events-2026-11-20/TODO.md`
- `crates/aw-host/src/source_checkpoint.rs`
- `crates/aw-store/src/sandbox_owner/source_bindings.rs`
- `src/checkpoint_restore.rs`
- `src/checkpoint_retention.rs`
- `src/git_maintenance.rs`
- `src/main_full.rs`
- `src/sandbox_retention.rs`

**Original record (historical; superseded next-actions stay verbatim):**

## Latest local implementation delta — 2026-11-25: exact closed Git Sandbox retention reconciliation

Parent: `2291ac301201c00d09852ff3edf4637cfdcb8eff` (offline original
capture/restore abandonment), signature verified. Original Agent/Turn journal
and resource CLI owners remain occupied; independent closed-Sandbox physical
reconciliation slice, L5 only.

- Production workspace-feature command `aw sandbox-retention <approval.json>`
  operates only on an already-closed Sandbox with exact original managed
  Git materialization provenance. It never requests Agent or Sandbox closure,
  activates an Agent, discards queue custody, changes a live binding, releases
  checkpoint retention or prunes shared Git objects. Strict v1 private JSON
  fields: `version`, `store_directory`, `store_id`, `store_generation`,
  `manager`, `sandbox` (exact canonical ref), `sandbox_rev` (original
  closed revision), `destination_root`, `destination_identity:[volume,object]`,
  `repositories` (each `{name,repository,repository_identity:[volume,object]}`).
  Existing private Store owner, local OS principal and Project writer
  authority required. The first CLI cut accepts only a private named-child
  layout with cwd equal to tool_root, ordinary private origin checkouts,
  and independent approval of every retained source. It preserves the
  containing destination directory. Whole-root and other host layouts
  remain SDK-only or unsupported. Approval is distinct from native tool
  access, restore and retired-checkpoint permission.
- The original closed-source owner now exposes fenced read-only preflight
  before claiming cleanup. Recheck exact closed snapshot, retained set,
  quiescence, dependencies, registered binding schemas and current Project
  authority in the claim transaction. Denial before claim creates no new
  Unknown hazard. Existing generic trusted method delegates to the same
  owner, preserving its returned-guard semantics. Git host verifies original
  Applied per-binding descriptors, approved origins, exact named targets
  and whole layout before claim; actual conditional release uses the existing
  driver methods. Retain independent approval through failure and final
  settlement. Failed/partial physical release keeps the complete original
  closed set and reservation until exact reconciliation. No additional
  retention owner, schema, registry, receipt or event.
- Exact original closed revision is optional at the SDK boundary and
  mandatory in the CLI approval. Fresh cleanup advances revision once
  with the existing local sandbox.retention.released fact; terminal replay
  requires that fact at the immediately following revision. It skips
  Git lookup and physical layout inspection (the private approval and
  current Store/Project authority are still required). An arbitrary closed
  empty Sandbox or wrong revision is not a successful exact cleanup replay.
- Share canonical named-location validation and private named-layout pinning
  between restore and closed-Sandbox maintenance, reuse the bounded
  approval loader/lease, exact Store scope and private checkout observations.
  Independently exclude other layout/Git backing users, aliases, mounts,
  other Stores and external writers for the entire operation; neither
  advisory lease nor directory pins alone are physical isolation. Modified
  or unrelated files, missing/incompatible driver, unproved provenance,
  retained dependent children or ambiguous layout remain held.

Validation (L5, Rust 1.95.0): grouped real offline Git/SQLite
checkpoint/Sandbox lifecycle 1/1; Store checkpoint owner 4/4; Store
Sandbox owner 4/4; Host source-checkpoint lifecycle 1/1. The grouped
regression proves open/stale Sandbox refusal, foreign-file preservation
and no new preflight hazard, modified managed checkout retention and
Unknown custody, exact repair/restart release, preserved closed Agent
identity and unrelated live sibling/retention, and terminal replay after
the original layout and driver disappear. Strict all-feature/all-target
Store/Host/CLI Clippy, durable lib and minimal all-target checks, full
binary build, required-approval CLI smoke and scoped fmt/diff passed.
Existing feature-specific warnings remain. Unchanged Git/Process suites,
broad CLI inventory discrepancy and pinned Nix/native-platform
qualification were not rerun. Only private fixture layouts reconciled;
no real user cleanup or publication.

Next: exact live source-aware Actor/Turn admission through original
journal/queue/context owners if free. Otherwise proceed with independent
protected source metadata or Vault/Process dispatch authority. Exact closed
Sandbox managed Git maintenance is now an actual narrow host consumer;
broader Sandbox structure mutation/cleanup, physical containment and
source-bearing runtime admission remain held. Do not repeat offline
lifecycle wiring or weaken authority to finish Phase 3.


---

### `7f9a2f6` — Dispatch explicitly selected signing broker through trusted stdio host

Commit: `7f9a2f6116ef3eb0472412ad7e648c3b8d1fad69`

Parent: `29e4d4d9c60ac8d762607305a68f5968d62b3e4e`

Paths in signed cut (7):

- `.agents/docs/CURRENT_HANDOFF.md`
- `.agents/plans/dl200-unified-jobs-agent-events-2026-11-20/TODO.md`
- `crates/aw-store/src/lib.rs`
- `crates/aw-store/src/vault_grants.rs`
- `crates/aw-store/src/vault_signing.rs`
- `src/headless.rs`
- `src/main_full.rs`

**Original record (historical; superseded next-actions stay verbatim):**

## Latest local implementation delta — 2026-11-25: explicitly selected live signing broker

Parent: `29e4d4d9c60ac8d762607305a68f5968d62b3e4e` (closed Git Sandbox
retention), signature verified. Original Agent/Turn journal and resource CLI
owners still occupied; independent provider-specific broker consumer, L5 only.

- The already configured signing Vault now has a real synchronous production
  broker consumer for the authenticated local stdio Actor host. Explicit
  startup selection `--agent-signing-broker-entry <entry>` requires the
  existing `--agent-signing-vault-root`, exact SQLite Session/Actor-owner
  and tools-off constraints. The Vault binding/metadata port alone does
  not enable the service. No new provider, key configuration, model tool,
  generic Vault invoke, remote transport or Agent activation.
- The reusable `aw_store::SigningBroker<S>` pins the exact selected provider
  registration and policy identity (entry, name, scope, actor, Agent,
  authority generation, Store scope) and owning writer epoch. The cloned
  registry is the same original owner; each synchronous operation creates
  its own non-Sync reader, without an extra registry or mutex. Selection
  checks the actual configured provider, exact actor/Agent, open admission,
  Submit, Store scope, local Session owner/writer epoch and current key
  version, but issues no grant. Every operation reacquires the actual
  provider guard, rejects any different decision, and calls the existing
  shared HMAC broker with the same immediate Store transaction fencing
  Agent admission, current exact grant revision/access generation, actor,
  Store scope and original writer epoch through key use and settlement.
  The original generic SDK method still delegates to that same operation
  with its existing current-writer semantics. Replacement of the selected
  provider policy requires explicit reselection, not just attaching a new
  grant. Provider restart invalidates prior grants; no automatic regrant.
- The stdio hello advertises `signing_broker_sign` only when explicitly
  selected. After the original request ID/budget and strict parameter gate,
  the service accepts only `{grant_rev, message}` (positive exact revision,
  1..65536 bytes of non-NUL UTF-8 text) and returns `{"tag":"<64 lowercase
  hex characters>"}`. The bound host rechecks its original Actor state
  and Agent binding before invoking the selected broker; scope, entry,
  key/provider identity, target, paths and projection cannot be supplied
  by the client. No key bytes, protected locators, generic decrypt or
  arbitrary output destination. HMAC encoding is unchanged:
  `aw-vault-signing-broker-v1\0 || len(scope)_BE64 || scope ||
  len(message)_BE64 || message`. This is a pure synchronous computation,
  not a durable external mutation, so no new receipt/replay owner. Same
  connection duplicate IDs remain rejected; a fresh request revalidates
  live authority every time, including after loss. The host independently
  authorizes disclosure of the derived tag to its local stdio consumer;
  relying-service freshness/replay and post-disclosure revocation remain
  outside this cut.
- No source-bearing Actor or Process admission change, additional
  schema, credential inheritance or model registry expansion. The original
  configured provider root and ancestor/alias/writer exclusion contract
  still applies. The source Process proof projection remains a lower host
  primitive; no claim that a source-bearing runtime now dispatches it.

Validation (L5, Rust 1.95.0): configured real local Host/stdio Vault
broker lifecycle 1/1, Store Vault signing 2/2, headless protocol 8/8,
Host source-Process 2/2. The existing grouped fixture now exercises the
actual opt-in broker and verifies no implicit grant, wrong selected entry
and writer epoch refusal, exact HMAC equality with the original SDK,
strict client params/size, duplicate IDs, held admission, withdrawal,
fresh provider restart requiring regrant, removal, and no Agent revision/
queue/model tool changes from signing. Strict all-feature/all-target
Store/Host/CLI Clippy, durable lib, minimal all-target checks, full CLI
build, actual broker startup flag dependency smoke and scoped fmt/diff
passed. Initial compile rejected retaining the non-Sync registry reader;
corrected to share the registry owner and acquire a reader per call.
Corrected fixture admission argument order and feature-specific trait
import. Additional durable-only all-target check exposed an existing
non-workspace `src/subagents.rs:2744` reference to absent
`Inner.state_dir` (same source on parent; parent build not rerun);
this independent owner was not modified. Durable library/minimal/full
supported gates passed; durable-only binary gate remains unqualified.
Existing feature-specific warnings remain. Pinned Nix/native-platform
qualification and broad CLI inventory discrepancy not rerun. No real
user key or provider service invoked; only fixture-owned keys used.

Next: exact live source-aware Actor/Turn admission if original journal
owners are free. Otherwise prioritize independent production Process
projection authority/containment or protected source metadata. The narrow
configured signing broker is now reachable through the trusted local
stdio host; do not duplicate its dispatch or conflate it with model or
Process authority. Socket/file projections, production Env/Process
dispatch, broader physical containment and remaining Phase-3 gates held.


---

### `bcd1832` — Disclose Vault entry refs only under exact live provider metadata authority

Commit: `bcd18323c83f33a7d609d5d11273f1031bc64216`

Parent: `7f9a2f6116ef3eb0472412ad7e648c3b8d1fad69`

Paths in signed cut (6):

- `.agents/docs/CURRENT_HANDOFF.md`
- `.agents/plans/dl200-unified-jobs-agent-events-2026-11-20/TODO.md`
- `crates/aw-store/src/lib.rs`
- `crates/aw-store/src/vault_grants.rs`
- `crates/aw-store/src/vault_signing.rs`
- `src/main_full.rs`

**Original record (historical; superseded next-actions stay verbatim):**

## Latest local implementation delta — 2026-11-25: exact provider-authorized Vault entry metadata

Parent: `7f9a2f6116ef3eb0472412ad7e648c3b8d1fad69` (live signing broker),
signature verified. Original Agent/Turn journal and resource CLI owners
still occupied; independent protected Vault metadata consumer, L5 only.

- Production Process dispatch was not promoted: existing source Process
  consumes original journaled ToolStarted and source custody; no live
  source-aware Actor admission without the original journal owners. Actual
  L5 execution environment has cgroup v2 mounted read-only, no effective
  capabilities, NoNewPrivs=1; no independently qualified closed-descendant
  Linux scope. Existing direct Unix scope remains best-effort; strict
  containment continues to refuse. Frozen dotlink Sandbox is untouched.
- Close the corresponding VaultProvider metadata portion of SPEC §28.10
  on the existing authenticated `agent_vault_list` stdio surface. No new
  RPC method, selector, capability registry or flag. Existing configured
  signing.json v1 entry gains optional boolean `disclose_entry_ref`
  (default false; managed provisioning also defaults false). This is a
  separate provider-owned disclosure decision for that entry's configured
  exact manager, not inferred from the attach/use grant or broker startup
  capability. Existing configs and unapproved entries retain the original
  redacted output. The existing explicit local provider activation grants
  redacted binding metadata for its exact current Agent; the provider
  must independently approve each additional entry reference.
- Reuse the original bounded Store list, exact canonical Agent and current
  Manage check, same SQLite snapshot, actor/Store scope and access-generation
  revalidation. `VaultGrantView` contains the original flattened summary
  plus optional typed `entry: VaultEntryRef` (provider ID and opaque entry
  ID), omitted when unauthorized. `agent_vault_list_signing_metadata`
  obtains the real registered provider, holds its read guard through the
  Store snapshot and projection, and matches exact live policy, manager
  principal AND stable user, current grant, lifecycle and supported
  projection. Revoked/rotated, stale ACL, wrong manager/provider and
  old-provider-after-restart grants stay redacted; no key read or entry
  enumeration. Base summary's revalidation_required still describes the
  Store observation, not live provider-use authority. Reattach is still
  an explicit independent mutation. No scopes, authority/secret/backend
  locators, key bytes, history/ACL inheritance, or new persistence.
  Redacted generic SDK `agent_vault_list` remains compatible.
- Metadata disclosure does not authorize execution, and the host's provider
  configuration exclusion contract still applies. Changing configuration
  requires the existing live withdrawal and explicit activation; already
  disclosed metadata cannot be recalled.

Validation (L5, Rust 1.95.0): Store Vault signing 2/2 and actual
configured Host/stdio Vault lifecycle 1/1. Existing grouped fixtures
prove default-redacted legacy config, opt-in exact typed entry projection,
separate host metadata denial, ACL broadening/regrant and Manage-only
peer redaction, provider withdrawal, restart without regrant, and
current exact reattachment; no protected scope/key/authority locator or
revision fanout. Initial fixture moved a borrowed provider key; corrected
with a clone. Strict Store/CLI all-feature/all-target Clippy, durable
library and minimal all-target checks, full binary build, real CLI help
and scoped fmt/diff passed. Unchanged Process and headless suites not
rerun this slice. Prior durable-only non-workspace binary field blocker,
feature-specific warnings and broad inventory discrepancy remain;
pinned Nix/native-platform qualification not rerun. Only private test
provider entries used; no real user Vault disclosure or publication.

Next: exact live source-aware Actor/Turn admission if the original journal
owners are free. Otherwise protected SourceBinding/checkpoint anchor
metadata under an independent exact disclosure decision, remaining
physical recovery or actual Process projection/containment only when
its authority can be established. The configured signing broker and
provider-authorized Vault binding metadata are now actual consumers;
do not repeat their wiring or enable unsupported Process execution.
Socket/file/env production dispatch remains held.


---

### `8e0c950` — Disclose exact source identities under independent host metadata approval

Commit: `8e0c950332afd210ffe9cfe7b5ee7c656f9737b7`

Parent: `bcd18323c83f33a7d609d5d11273f1031bc64216`

Paths in signed cut (13):

- `.agents/docs/CURRENT_HANDOFF.md`
- `.agents/plans/dl200-unified-jobs-agent-events-2026-11-20/TODO.md`
- `crates/aw-store/src/checkpoint_owner.rs`
- `crates/aw-store/src/checkpoint_owner/retirement.rs`
- `crates/aw-store/src/lib.rs`
- `crates/aw-store/src/sandbox_owner.rs`
- `crates/aw-store/src/sandbox_owner/source_bindings.rs`
- `crates/aw-store/src/source_metadata.rs`
- `src/checkpoint_retention.rs`
- `src/git_maintenance.rs`
- `src/main_full.rs`
- `src/private_approval.rs`
- `src/source_metadata.rs`

**Original record (historical; superseded next-actions stay verbatim):**

## Latest local implementation delta — 2026-11-25: independent source identity metadata disclosure

Parent: `bcd18323c83f33a7d609d5d11273f1031bc64216` (Vault entry metadata),
signature verified. Original Agent/Turn journal and resource CLI owners
still occupied; independent source metadata consumer, L5 only.

- Close the protected identity portion of SPEC §§18.5 and 25.4 on
  existing local stdio `sandbox_get`, `sandbox_sources_list`,
  `checkpoint_get`, `checkpoint_list`. No new RPC method/selector,
  model tool, source execution, driver call, grant, schema or resource
  owner. `sandbox_list` remains its compact redacted summary page.
  Default unconfigured responses remain unchanged; other resources/
  named sources stay redacted. No extension Views or provider-specific
  recovery fields disclosed.
- Explicit local startup `--agent-source-metadata-approval <file>`
  requires the original exact SQLite Actor-owner/stdio/tools-off binding.
  Private bounded JSON v1: `{version:1,store_directory,policy:{store_id,
  store_generation,actor,actor_user_id,project,sources:[...]}}`.
  Each selection is either
  `{kind:"binding",sandbox,sandbox_rev,binding_rev,source:{name,driver,
  schema,source_ref}}` or `{kind:"anchor",checkpoint,source:{name,
  driver,schema,source_ref,version}}`. The `version` is the exact
  immutable SourceAnchor.identity, not a locator or caller assertion
  of availability. Store generation is the original restore generation,
  actor_user_id the original stable user. No wildcard, duplicate,
  arbitrary provider fields, materialization/retention paths, or
  new grant. Selection count bounded by existing hard source limit,
  file 1 MiB. Host independently approves these exact metadata identities
  for this subject/current Project, not merely because it can manage
  a Sandbox or read history. Policy stays outside Store and execution
  layout; host excludes other access, aliases, ancestor and external
  writers. Existing private approval loader/lease extracted from Git
  maintenance and reused, no second file-policy mechanism. File is
  reread under its actual exclusive advisory lease per disclosure read
  and held through complete Store snapshot, JSON projection and size
  check. Cooperating policy writers honor same inode lease; no replacement
  while leased. Policy edits/empty selection govern future reads without
  a Store write. Invalid/missing/busy/stale-scope configured approval
  fails closed; no previously approved metadata cached or replayed.
- Reusable Store `SourceMetadataApproval` validates the exact typed
  selection and bounded scope; `SourceMetadataView<T>` is deliberately
  nonserializable and returns the original snapshot plus exact approved
  identities. The Store checks current Project View or original
  checkpoint source Agent View, stable principal/user and Store scope
  inside the same read transaction; checkpoint pagination/cursor
  semantics remain unchanged. Binding match includes exact open
  Sandbox and binding revision, name/driver/schema/source identity;
  anchor match includes live checkpoint identity and exact immutable
  version. No extra provider lookup, no backing availability assertion.
  Host output adds optional `source` (typed name/driver/schema/source_ref
  and anchor version only) to the matching redacted source summary.
  Closed Sandbox/retired checkpoints do not disclose retained private
  custody. Reads remain meaningful with an unavailable driver/repository
  when the independent metadata decision still covers the immutable
  identity. No SourceRef use/materialize permission, raw locators or
  secret bytes returned. No retroactive recall of prior disclosure.

Validation (L5, Rust 1.95.0): grouped real Git/SQLite offline
checkpoint/Sandbox lifecycle 1/1, actual configured stdio tests 2/2,
Store checkpoint 4/4, Store Sandbox 4/4. Exact binding/version projection,
default and stale-selection redaction, wrong stable-user scope denial,
policy lease contention, no inherited checkpoint permission, explicit
additional checkpoint selection and retired-anchor redaction, live
immutable anchor disclosure after the driver/repository disappear,
policy withdrawal and unchanged source grants/Agent revision are covered
in existing grouped fixtures. Actual bound Host accepts explicit policy
selection and refuses duplicate activation. Initial compile caught
SourceName's intentionally unordered type as a BTreeMap key; corrected
to existing name strings without changing core type semantics.
Strict all-feature/all-target Store/Host/CLI Clippy, durable library
and minimal all-target checks, full binary build, actual startup
dependency smoke and scoped fmt/diff passed. Previous durable-only
non-workspace binary blocker, feature-specific warnings and broad
CLI inventory discrepancy remain. Unchanged Host physical/Process
suites and pinned Nix/native-platform qualification not rerun.
Only isolated fixture identities disclosed; no real user source
disclosure, mutation or publication.

Next: exact live source-aware Actor/Turn admission through original
journal owners when available. Otherwise take another substantial
independent boundary (actual physical recovery/containment or original
Sandbox construction/attachment host composition). Both Vault and
source identity metadata now have actual independent host consumers;
do not repeat metadata or offline lifecycle wiring. Remaining
provider-specific extension Views and broader metadata authority,
production Process projection/containment and source-bearing admission
remain held. Prior L5 strict Linux containment restriction unchanged.


---

### `bab8987` — Derive standalone Git Sandboxes through exact offline host approval

Commit: `bab8987c86260e906a8266f5c4763c0615698a77`

Parent: `8e0c950332afd210ffe9cfe7b5ee7c656f9737b7`

Paths in signed cut (7):

- `.agents/docs/CURRENT_HANDOFF.md`
- `.agents/plans/dl200-unified-jobs-agent-events-2026-11-20/TODO.md`
- `crates/aw-host/src/source_checkpoint.rs`
- `crates/aw-store/src/sandbox_owner/construction.rs`
- `src/checkpoint_retention.rs`
- `src/main_full.rs`
- `src/sandbox_derive.rs`

**Original record (historical; superseded next-actions stay verbatim):**

## Latest local implementation delta — 2026-11-26: exact offline standalone Git Sandbox derivation

Parent: `8e0c950332afd210ffe9cfe7b5ee7c656f9737b7` (source identity
metadata), signature verified. Original Agent/Turn journal and resource
CLI owners remain occupied. Independent standalone Sandbox constructor
consumer, L5 only; no source-bearing runtime activation.

- New workspace-feature offline `aw sandbox-derive --state-dir <existing
  private Store> <approval.json> <canonical-parent-Sandbox> <request-id>`.
  `--agent-recover` inspects/publishes the original candidate;
  `--agent-abandon` reconciles only unpublished effects. Modes are
  mutually exclusive. Parent supplies exact canonical Project; no redirect.
  Stable invocation namespace `cli:sandbox-derive:<request-id>` uses
  original SandboxCreate fingerprint (Project/from/request), no second
  constructor, ledger, receipt or candidate. Layout and parent revision
  are independently selected host inputs, not client request parameters.
  Applied replay before approval/driver selection returns the original
  current redacted Sandbox snapshot. Rejected cleanup replay verifies
  original source claim and candidate absence, without config/driver.
  Fresh retry of unresolved/Rejected, and abandonment of Applied, refused.
- Private v1 JSON: `{version,store_directory,store_id,store_generation,
  manager,parent,parent_rev,binding,destination_identity,repositories}`.
  Manager is authenticated local OS principal; original Project writer,
  exclusive Store owner and exact Store scope required. `binding` is
  existing SessionBinding (only cwd/tool_root are Sandbox layout facts),
  cwd=tool_root; destination identity is [volume,object]. Each repository
  is existing GitSourceLocation {name,repository,repository_identity}.
  Exact current open parent revision pins complete observed required
  bindings, sorted exact names and actual registered Git implementation.
  First CLI cut admits only ordinary private origin checkouts at parent
  root (one source) or named children, and fresh existing private
  destination parent with named child targets. Parent cwd=tool_root;
  layouts and approval/Store directories disjoint. Reuse bounded private
  approval lease, ordinary checkout and named-layout pins; reject
  unrelated files and mismatched origins/identity. Host must independently
  exclude all other users/writers, mounts, aliases, Git backing/retention
  users, Store and approval access through operation and interruption.
  Advisory leases/observations do not establish physical containment.
  Linked parent worktrees and other layouts remain outside this CLI cut.
- Original Store `sandbox_prepare_derive_exact` checks approved parent
  revision in the initial transaction before the planner; original
  immutable parent observation and layout/writer fences are rechecked
  before Prepared and publication. Exact inspection/abandonment check
  original stored parent revision and Sandbox layout digest before
  reclaiming the original all-source claim. The same original
  SandboxCreateBoundary, candidate, descriptors, source mutation barrier,
  inspection, held publication and cleanup owners remain. Host shares
  the existing derive/capture+restore implementation; recovery holds
  independent approval through failed inspection/Unknown as well as
  success. No reexecution in recovery, no public checkpoint, Agent,
  queue or grant creation. Derived child uses original private retention
  and materialization ownership. Parent content/HEAD/index unchanged.
  Ambiguous/modified worktree or uncertain scratch remains held.
- No new schema, driver recovery format, Sandbox namespace, metadata
  disclosure, RPC method, model tool or execution authority. Existing
  generic trusted SDK construction and cleanup methods remain available
  through the same owner. Exact terminal cleanup additionally checks
  the original reconciled claim rather than trusting a Rejected enum.

Validation (L5, Rust 1.95.0): production all-feature binary type-check;
grouped real offline Git/SQLite lifecycle 1/1 (46.99s), Store Sandbox
owner 4/4, Host source-checkpoint lifecycle 1/1 (164.74s). Existing
grouped fixture proves stale parent rejection before planning, held
approval lease/foreign destination refusal, real isolated dirty child,
Applied replay, exact wrong parent revision/layout recovery refusal
before inspection, original completed child publication after restart,
modified unpublished checkout preserved with hazard, exact repair and
restart cleanup, terminal rejection/no retry, published children intact,
unchanged parent/Agent/checkpoint lists and source HEAD/index/worktree,
terminal replay without config/driver/repo. Existing Host multi-source
and partial cleanup regression passed. Strict all-feature/all-target
Store/Host/CLI Clippy, durable library/minimal all-target checks, full
binary build, actual help/required args and mutually exclusive mode
smoke, scoped fmt/diff passed. Prior durable-only non-workspace binary
blocker, feature-specific warnings and broad CLI inventory discrepancy
remain; unchanged Process suites and pinned Nix/native-platform
qualification not rerun. Only isolated fixture effects; no real user
Sandbox creation/cleanup or publication.

Next: exact live source-aware Actor/Turn admission if the original journal
owners are free. Otherwise independent standalone versioned baseline
construction or original unused-Sandbox source attachment/replacement
under exact approval and Prepared custody; never bypass bound-Agent
quiescence or original effects. Do not repeat standalone derivation,
offline checkpoint/retention or metadata wiring. Broader linked-layout,
ephemeral/mixed baselines, original Sandbox host RPCs and source-bearing
runtime/Process containment remain held.


---

### `8532f5e` — Create standalone Git Sandboxes from exact approved retained baselines

Commit: `8532f5e12a02477e22c4cb9ab5938c076935d39a`

Parent: `bab8987c86260e906a8266f5c4763c0615698a77`

Paths in signed cut (13):

- `.agents/docs/CURRENT_HANDOFF.md`
- `.agents/plans/dl200-unified-jobs-agent-events-2026-11-20/TODO.md`
- `crates/aw-host/src/source_checkpoint.rs`
- `crates/aw-store/src/lib.rs`
- `crates/aw-store/src/sandbox_owner.rs`
- `crates/aw-store/src/sandbox_owner/construction.rs`
- `src/checkpoint_restore.rs`
- `src/checkpoint_retention.rs`
- `src/git_maintenance.rs`
- `src/main_full.rs`
- `src/sandbox_create.rs`
- `src/sandbox_derive.rs`
- `src/sandbox_retention.rs`

**Original record (historical; superseded next-actions stay verbatim):**

## Latest local implementation delta — 2026-11-26: offline retained-version Project Sandbox creation

Parent: `bab8987c86260e906a8266f5c4763c0615698a77` (standalone
Git derive), signature verified. Original Agent/Turn journal and resource
CLI owners remain occupied; independent versioned baseline consumer,
L5 only. No source-bearing runtime activation.

- Production workspace-feature `aw sandbox-create --state-dir <existing
  private Store> <approval.json> <canonical-Project> <request-id>`
  uses the original Project-scoped SandboxCreate Prepared/inspection/
  publication owner, with from=None. Explicit mutually exclusive
  `--agent-recover` inspects/publishes original effects and
  `--agent-abandon` reconciles only unpublished original materializations.
  Stable namespace `cli:sandbox-create:<request-id>`. Applied replay
  returns the original current redacted Sandbox before config/driver
  selection; Rejected abandonment verifies original claim/candidate
  absence. Fresh unresolved/Rejected retry, Applied abandonment,
  substituted Project/request and absent original recovery refuse.
  Neither host-selected layout nor baseline is a public request selector.
- Strict private approval JSON v1:
  `{version,store_directory,store_id,store_generation,manager,project,
  baseline,binding,destination_identity,repositories}`.
  Manager is authenticated OS principal; current Project writer and
  active exclusive Store scope required. `baseline` is a canonical
  `SourceSet {coverage:"selected", anchors:[SourceAnchor...]}`
  selecting nonempty complete required retained Git versions, not
  mutable HEAD, branch names or unversioned/ephemeral assets. Each
  anchor is the existing typed driver/schema/name/source_ref/access/
  checkpoint_policy/identity/retention/fields descriptor, checked by
  GitSourceAnchor conversion and actual driver retention/content
  verification. The original host independently approves exact metadata,
  backing objects, retention and materialization for this destination
  Project; no history grant or existing checkpoint ID confers this
  authority. Retained versions may be independently selected from
  existing retention, but no new retention acquisition/ownership is
  fabricated. Binding has cwd=tool_root; ordinary private origin
  checkouts and existing disjoint private named-child destination only.
  Same bounded config lease, pins and exact destination identity; host
  excludes all other writers/users, aliases, mounts, other Stores and
  retention users through execution, inspection, publication and
  interruption. No global physical containment or autonomous policy.
- `SandboxRecoverySelection::{Baseline(&SourceSet),Parent{reference,rev}}`
  shares exact baseline/parent + layout check in original Store recovery
  before claiming the original barrier or running driver inspection.
  Original exact derive SDK wrappers delegate; generic SDK APIs remain
  compatible. Baseline anchors sorted by name at approval loading as
  at original preparation; compare complete original set including
  immutable retention identity, access/policy/schema/fields. Same
  `resume_sandbox_create_exact` and
  `abandon_sandbox_create_exact` Git host paths, holding approval
  through failed inspection/Unknown as well as final publication or
  cleanup. No additional receipt format or recovery ledger. Baseline
  abandonment does not release the independently retained anchor.
- Consolidate duplicate offline Git layout guard structs into one
  `PinnedGitLayout` borrowing the original file lease and owning the
  actual directory pins, with shared destination lexical preflight.
  Existing checkpoint restore, Sandbox derive and closed-Sandbox
  retention use the same guard. No new physical authority from this
  refactor. Original Prepared, source barrier and Git materialization
  ownership unchanged. No new Agent, history, checkpoint, grant, model
  tool, RPC or schema.

Validation (L5, Rust 1.95.0): production all-feature binary type-check;
grouped real offline Git/SQLite lifecycle 1/1 (46.89s), Store Sandbox
owner 4/4, Host source-checkpoint lifecycle 1/1 (160.41s). Existing
grouped fixture proves missing/mismatched retained version refusal,
held approval refusal, exact fresh baseline despite changed mutable
origin, Applied replay, changed original baseline/layout recovery
refusal before inspector, original child publication after restart,
exact unpublished abandonment/rejection and no retry, unchanged
baseline retention refs/parent/Agent/checkpoint lists and original
HEAD/index/content, terminal replay without config/driver/repo.
Existing Host multi-source construction and partial cleanup passed.
Strict all-feature/all-target Store/Host/CLI Clippy, durable library
and minimal all-target checks, full binary build, actual help/required
args and mode-conflict smoke plus derive help, scoped fmt/diff passed.
Prior durable-only non-workspace binary blocker, feature-specific
warnings and broad CLI inventory discrepancy remain; unchanged Process
suites and pinned Nix/native-platform qualification not rerun.
Only isolated fixture effects; no real user Sandbox creation or cleanup.

Next: exact live source-aware Actor/Turn admission when original journal
owners are available. Otherwise independent unused-Sandbox attachment/
replacement and final-source release with original Prepared descriptors
and current exact layout authorization. Standalone retained-version
creation and mutable parent derivation are now actual offline consumers;
do not duplicate them. Empty/unversioned/mixed baseline effects, linked
checkout policy, Sandbox host RPCs, bound-Agent structural mutation
and source-bearing Process/Actor admission remain held.


---

### `6974a4b` — Attach retained Git versions through exact offline Sandbox authority

Commit: `6974a4b35ad5281326eb1237bb846c0c7ce74029`

Parent: `8532f5e12a02477e22c4cb9ab5938c076935d39a`

Paths in signed cut (10):

- `.agents/docs/CURRENT_HANDOFF.md`
- `.agents/plans/dl200-unified-jobs-agent-events-2026-11-20/TODO.md`
- `crates/aw-host/src/source_checkpoint.rs`
- `crates/aw-store/src/lib.rs`
- `crates/aw-store/src/sandbox_owner.rs`
- `crates/aw-store/src/sandbox_owner/source_bindings.rs`
- `crates/aw-store/src/sandbox_owner/source_bindings/attachment.rs`
- `src/checkpoint_retention.rs`
- `src/main_full.rs`
- `src/sandbox_source_attach.rs`

**Original record (historical; superseded next-actions stay verbatim):**

## Latest local implementation delta — 2026-11-26: exact offline Git source attachment

Parent: `8532f5e12a02477e22c4cb9ab5938c076935d39a` (standalone
retained-version Sandbox baseline), signature verified. Original Agent/
Turn journal and resource CLI owners remain occupied. Independent
unused-Sandbox attachment consumer, L5 only; no Agent/runtime activation.

- Production workspace-feature `aw sandbox-source-attach --state-dir
  <existing private Store> <approval.json> <canonical-Sandbox> <request-id>`
  uses the original SandboxSourceAttach Project receipt and existing
  named-source publication. Mutually exclusive `--agent-recover`
  (inspect/publish original effects) and `--agent-abandon` (reconcile
  only the original unpublished incoming worktree). Namespace
  `cli:sandbox-source-attach:<request-id>`. No replacement or removal
  is admitted by this command; occupied name refuses.
  Unlike standalone create/derive, the original attachment fingerprint
  includes exact incoming anchor and expected Sandbox revision, so
  terminal replay still requires the independent private approval
  containing those semantic inputs. Applied replay returns the current
  redacted Sandbox snapshot, no driver/layout access. Rejected replay
  verifies the original indexed Prepared/current Rejected fact, not a
  later current layout; a later successful attachment may legitimately
  advance the old Sandbox revision. No cleanup can target that later
  source. Fresh unresolved/Rejected retry and Applied abandonment refuse.
- Private v1 JSON:
  `{version,store_directory,store_id,store_generation,manager,sandbox,
  sandbox_rev,anchor,destination_root,destination_identity,repositories}`.
  Manager authenticated local OS principal, active exclusive Store scope,
  original current Project writer, exact open unused Sandbox/rev
  required. `anchor` is exact existing SourceAnchor for a retained
  required Git version; no newly acquired retention, branch/HEAD
  selection or implicit source permission. `repositories` covers
  complete sorted final named layout (all old origins and incoming
  origin); exact original Applied descriptors and retained siblings
  verified by Git host. Shared private approval lease and pinned Git
  layout: cwd=tool_root=destination_root, ordinary private origin
  checkouts, disjoint existing private named-child layout. Fresh
  incoming target must be absent, foreign files/links refused; recovery
  uses original descriptors, not new path discovery. Only unused
  Sandboxes, including the empty first-source layout or originally
  managed siblings, qualify. Original Store rejects bound/shared/
  active/unresolved layouts and preserves first-source layout
  reservation plus source barrier. Independent host excludes all
  outside users/writers, aliases, mounts, other Stores, backing and
  retention users through operation and interruption; no physical
  containment claim. Approval is separate from any native execution,
  checkpoint history, retention cleanup or metadata grant.
- Reusable `SandboxMaterializationRequest {expected_rev,anchor,replace}`
  checks original semantic fingerprint before recovery reclaim;
  `sandbox_inspect_attachment_exact` and
  `sandbox_abandon_attachment_exact` share existing original receipt
  and barrier owner. Exact Rejected replay checks immutable indexed
  claim; the original transactional Rejected fact is authoritative
  even after unrelated later revisions. Existing SDK methods remain
  available. Shared Git attachment inspection/abandonment now retain
  the actual independently authorized physical guard outside the
  inspector/reconciler callback through Unknown settlement on error
  as well as successful publication/cleanup (including existing SDK
  replacement). No reexecution, adoption of a new candidate or
  physical cleanup of any Applied resource. First attachment increments
  original Sandbox rev and binding rev once, retains exact layout,
  other binding identities and source retention. No new schema,
  receipt, resource owner, Agent, checkpoint, grant, model tool or RPC.

Validation (L5, Rust 1.95.0): production all-feature binary type-check;
grouped real offline Git/SQLite lifecycle 1/1 (57.11s), Store Sandbox
owner 4/4, Host source-checkpoint lifecycle 1/1 (164.82s). Existing
grouped fixture proves exact first-source attachment, stale revision/
busy approval/foreign destination refusal, bound-Sandbox refusal before
planning, original unresolved layout reservation, edited unpublished
candidate preserved through failed cleanup, exact repair/restart
abandonment, subsequent fresh attach and old Rejected replay without
touching the new binding, changed anchor/revision/replacement request
refusal before inspection, original interrupted candidate publication
after restart, terminal replay with original approval but no Git or
physical origin. Parent content/HEAD/index, retained refs, Agent and
public checkpoint lists unchanged. Existing Host multi-source,
replacement and partial cleanup regression passed. Strict affected
all-feature/all-target Clippy, durable library/minimal all-target
checks, full binary build, actual CLI help/required args and mutually
exclusive mode smoke passed. Scoped fmt/diff and signed exact commit
checked. Prior durable-only non-workspace binary blocker, feature-specific
warnings and broad CLI inventory discrepancy remain; unchanged Process
suites and pinned Nix/native-platform qualification not rerun. Only
isolated fixture effects; no real user source mutation.

Next: exact source-aware Actor/Turn admission when original journal
owners are available. Otherwise production unused-Sandbox replacement
(including separately authorized post-release-gap continuation and
original old+incoming origin fences), or exact final-source release
through original release claim and factual event. Attachment is
now a real offline consumer; do not duplicate it. Broader linked
checkouts, mixed providers, ephemeral assets, bound-Agent structural
mutation, Sandbox host RPCs and source-bearing Actor/Process admission
remain held.


---

### `0110a2c` — Replace managed Git sources through exact offline Sandbox authority

Commit: `0110a2c09d5a4fcaaa1c8c2bc8ded4acd8baf0be`

Parent: `6974a4b35ad5281326eb1237bb846c0c7ce74029`

Paths in signed cut (8):

- `.agents/docs/CURRENT_HANDOFF.md`
- `.agents/plans/dl200-unified-jobs-agent-events-2026-11-20/TODO.md`
- `crates/aw-host/src/source_checkpoint.rs`
- `crates/aw-store/src/sandbox_owner/source_bindings/attachment.rs`
- `src/checkpoint_retention.rs`
- `src/git_maintenance.rs`
- `src/main_full.rs`
- `src/sandbox_source_attach.rs`

**Original record (historical; superseded next-actions stay verbatim):**

## Latest local implementation delta — 2026-11-26: exact offline Git source replacement

Parent: `6974a4b35ad5281326eb1237bb846c0c7ce74029` (source
attachment), signature verified. Original Agent/Turn journal and
resource CLI owners remain occupied; independent unused-Sandbox
replacement consumer, L5 only. No source-bearing runtime activation.

- Production workspace-feature `aw sandbox-source-replace --state-dir
  <existing private Store> <approval.json> <canonical-Sandbox> <request-id>`.
  Shares attachment's original Project SandboxSourceAttach Prepared/
  barrier/inspection/publication owner and existing replacement
  fingerprint (Sandbox, original expected rev, exact incoming anchor,
  separate replace domain). Stable namespace
  `cli:sandbox-source-replace:<request-id>`.
  Mutually exclusive `--agent-recover` (inspect only),
  `--agent-abandon` (reject only an intact exact original predecessor
  with no incoming registration), and `--agent-continue`
  (explicit driver-proven post-release continuation of the original
  operation). No fresh preparation or rematerialization in normal
  recovery. After a genuine post-release gap the old logical binding
  and original revision remain fenced; only exact continuation may
  repair the gap, never abandonment of that old row. Fresh retries
  of unresolved/Rejected claims refuse. Terminal Applied or Rejected
  replay requires original semantic approval, not physical layout
  or installed Git, and never touches later resources.
- Reuse attachment private v1 approval fields; replacement additionally
  **requires** `replaced_repository: GitSourceLocation` naming the
  selected incoming anchor's name but the exact original origin, and
  optionally `allow_continuation: true` (default false). The final
  `repositories` set contains all unchanged sibling origins plus
  incoming origin. The old origin decision is explicit disposal
  permission, not inferred from a binding or incoming anchor. The
  original host authenticates current OS manager, exclusive Store
  generation, Project writer, exact open unused Sandbox revision and
  complete protected named-child layout. Current independent authority
  must cover both origins, retained versions, administration,
  materializations and other backing dependencies; all existing
  ordinary private-checkout/disjoint-layout/external-writer exclusions
  apply. Attachment rejects replacement-only approval fields (a null
  old origin and false continuation retain legacy semantics).
  `--agent-continue` requires a renewed approval explicitly enabling
  continuation; already Applied replay does not need this additional
  effect permission. No extra request scope or persistent continuation
  authority, no generic retry or prune. Replaced location is pinned
  in the same lease-backed `PinnedGitLayout` at the already selected
  destination and parent identity; the actual driver verifies original
  Applied descriptor and unchanged predecessor, incoming version,
  exact sibling identities and final predecessor release. No new
  retention acquisition, deletion of baseline refs, or inferred grant.
- `sandbox_recover_attachment_exact` shares the original receipt
  recovery before any reclaim; exact request checks revision, anchor
  and operation fingerprint. The existing exact inspection wrapper
  delegates to it. `continue_sandbox_replacement_exact` shares
  the existing driver proof/continuation, rejects attach mode before
  reclaim and holds the actual renewed fence through revalidation,
  driver effect/inspection, final publication or Unknown. Untouched
  predecessor, modified or ambiguous incoming, unaccounted backing,
  changed descriptor or missing independent authority refuses. Actual
  driver reuses original candidate and existing exact partial cleanup;
  completed incoming is preserved. Successful publication advances
  the original Sandbox and selected binding once, preserves siblings
  and layout, and records existing release provenance. No new schema,
  driver recovery format, receipt, Agent, checkpoint, grant, tool,
  resource owner or RPC.

Validation (L5, Rust 1.95.0): production all-feature binary type-check;
grouped real offline Git/SQLite lifecycle 1/1 (79.81s), Store Sandbox
owner 4/4, Host source-checkpoint lifecycle 1/1 (197.79s). Existing
grouped fixture proves real independent different-backing replacement,
modified predecessor and wrong old-origin refusal, attach/replace
approval separation, untouched original candidate continuation refusal
and exact abandonment, fresh replacement with one revision advance,
post-release gap preserves original logical binding/revision and rejects
inspect-only recovery/abandonment, default-deny continuation, changed
request refusal before reclaim, explicit renewed continuation after
restart, terminal replay without Git/physical origins and old Rejected
replay after later publication. Original and incoming retained refs,
original HEAD/index/content, layout, Agent and public checkpoint lists
preserved. Existing Host multi-source/partial replacement recovery
regression passed. Strict affected all-feature/all-target Clippy,
durable library/minimal all-target checks, full binary build, actual
replacement and attachment help, required args, continuation conflict
and attach continuation rejection smoke passed. Scoped fmt/diff and
signed exact commit checked. Prior durable-only non-workspace binary
blocker, feature-specific warnings and broad CLI inventory discrepancy
remain; unchanged Process suites and pinned Nix/native-platform
qualification not rerun. Only isolated fixture effects; no real user
source mutation.

Next: exact source-aware Actor/Turn admission when original journal
owners are available. Otherwise production exact source release
(including final-source removal) using the original release claim
and factual provenance, including replay after settlement without
physical reinspection. Standalone creation/derive, attachment and
replacement are now actual offline consumers; do not repeat them.
Broader linked checkout policy, mixed providers, ephemeral assets,
bound-Agent structural mutation, source-bearing Actor/Process
admission and Sandbox host RPCs remain held.


---

### `6cdfd88` — Release managed Git sources through exact offline Sandbox authority

Commit: `6cdfd88d9fc65792abc4f6216d0016ab34b7bc60`

Parent: `0110a2c09d5a4fcaaa1c8c2bc8ded4acd8baf0be`

Paths in signed cut (7):

- `.agents/docs/CURRENT_HANDOFF.md`
- `.agents/plans/dl200-unified-jobs-agent-events-2026-11-20/TODO.md`
- `crates/aw-host/src/source_checkpoint.rs`
- `crates/aw-store/src/sandbox_owner/source_bindings/release.rs`
- `src/checkpoint_retention.rs`
- `src/main_full.rs`
- `src/sandbox_retention.rs`

**Original record (historical; superseded next-actions stay verbatim):**

## Latest local implementation delta — 2026-11-26: exact offline Git source release

Parent: `0110a2c09d5a4fcaaa1c8c2bc8ded4acd8baf0be` (source
replacement), signature verified. Original Agent/Turn journal and resource
CLI owners remain occupied. Independent unused-Sandbox named release,
including final-source removal, L5 only; no runtime activation.

- Production workspace-feature `aw sandbox-source-release --state-dir
  <existing private Store> <approval.json> <canonical-Sandbox> <source-name>`
  consumes the existing structural release owner. Same original
  Sandbox/name/CAS revision identifies the operation; no invented
  invocation ID, extra receipt or ledger. Current Project writer and
  exclusive Store owner must observe an exact open unused isolated
  Sandbox; original Applied construction/attachment/replacement descriptor
  and complete retained set must remain available. Existing source
  mutation barrier claims the full old set before the driver effect;
  exact layout/source and writer observations revalidated through commit.
  Same original release claim may reconcile after interruption; no
  general retry or source adoption. Failed effects or failed final
  publication retain the old binding set/revision and Unknown hazard.
  No separate recover flag: re-submit the exact original approved
  removal; original coordinator/driver distinguishes first claim and
  exact reconciliation. Changed, ambiguous or shared materialization
  stays held; no force delete, prune, broad backing GC or arbitrary
  physical locator. Final release proves named parent empty, retains
  it and exact layout identity, and removes just the binding at one
  Sandbox revision advance. No Agent creation/activation.
- Share existing offline closed-Sandbox maintenance private approval:
  v1 `{version,store_directory,store_id,store_generation,manager,sandbox,
  sandbox_rev,destination_root,destination_identity,repositories,source}`.
  Named removal requires `source` exactly equal to the command source
  name; closed retention requires absent/null source, never consumes
  named-removal approval. Exact canonical target and OS manager,
  current Store scope, full original named source locations and actual
  registered Git driver. Reuse the existing lease-backed pinned named
  layout and independent host exclusion of all users/writers, backing/
  retention users, aliases, mounts, other Stores through operation and
  interruption. Only ordinary private origin checkouts and existing
  private named-child layouts with cwd=tool_root; all siblings' exact
  identity verified without discarding their edits. No implicit
  disclosure, capture/restore, retention or execution grant.
- `SessionStore::sandbox_replay_source_release` returns None for the
  original current CAS (normal admission avoids history lookup).
  For a later revision, current Project View and exact canonical
  Sandbox required; the existing entity-indexed commit history must
  contain the exact original local `sandbox.sources.changed` release
  fact (`sbx-release:` identity, selected source_name, expected_rev+1,
  released=true). Metadata-only changes, replacement provenance,
  later names/revisions, or missing source alone cannot acknowledge
  release. Successful replay returns current redacted snapshot, before
  selecting the Git driver or probing the physical layout. It still
  requires the independent original semantic approval and current Store
  scope. A subsequent attachment at the same name is never touched.
  Original strict-CAS SDK release remains compatible; no schema,
  provenance index, operation ledger, recovery format or new resource
  owner. New command only invokes original Host and Store owners.

Validation (L5, Rust 1.95.0): production all-feature binary type-check;
grouped real offline Git/SQLite lifecycle 1/1 (81.56s), Store Sandbox
owner 4/4, Host source-checkpoint lifecycle 1/1 (167.01s). Existing
grouped fixture proves separate named/closed cleanup approvals, wrong
original origin and foreign layout refusal, modified worktree preserved
under unresolved release, exact repair/restart reconciliation, final
empty parent preserved, one revision advance, wrong name/revision and
replacement-fact replay refusal, exact replay after same-name
reattachment without touching the new materialization, and terminal
replay without installed Git or physical origins. Original retention
refs, other Sandbox content, Agent and public checkpoint lists preserved.
Existing Host multi-source interrupted physical removal, sibling
preservation and exact release-fact replay passed. Strict affected
all-feature/all-target Clippy, durable library/minimal all-target checks,
full binary build, actual source-release/retention help and required
args/unsupported continuation smoke passed. Scoped fmt/diff and signed
exact commit checked. Prior durable-only non-workspace binary blocker,
feature-specific warnings and broad CLI inventory discrepancy remain;
unchanged Process suites and pinned Nix/native-platform qualification
not rerun. Only isolated fixture effects; no real user source mutation.

Next: exact source-aware Actor/Turn admission through original journal
owners when available. All narrow offline standalone Git creation/
derive, unused-Sandbox attach/replace/continue/release and closed
retention consumers are now landed. Do not proliferate alternative offline
commands. If original journal ownership remains blocked, prioritize
remaining genuine production authority/containment or other sealed
Phase 3 owner boundaries. Broader mixed/unversioned assets, linked
checkout policy, task-bearing/cross-Project effects, protected host
RPCs, bound-Agent structural mutation and source-bearing Actor/Process
admission remain held.


---

### `b8564e3` — Expose approved Git Sandbox source mutations through the original stdio host

Commit: `b8564e3047e4cc180e6bc935dbbf046584236739`

Parent: `6cdfd88d9fc65792abc4f6216d0016ab34b7bc60`

Paths in signed cut (7):

- `.agents/docs/CURRENT_HANDOFF.md`
- `.agents/plans/dl200-unified-jobs-agent-events-2026-11-20/TODO.md`
- `src/headless.rs`
- `src/main_full.rs`
- `src/sandbox_retention.rs`
- `src/sandbox_source_attach.rs`
- `src/sandbox_source_rpc.rs`

**Original record (historical; superseded next-actions stay verbatim):**

## Latest local implementation delta — 2026-11-26: authenticated Sandbox source setter

Parent: `6cdfd88d9fc65792abc4f6216d0016ab34b7bc60` (source
release), signature verified. Original Agent/Turn journal and resource
CLI owners remain occupied. Independent production host surface,
L5 only. No source-bearing runtime activation.

- Complete the narrow Git-backed unused-Sandbox portion of sealed
  SPEC §25.4 `sandbox.sources.set` through the existing authenticated
  local stdio transport (`sandbox_sources_set`). Explicit workspace-
  feature startup `--agent-sandbox-source-approval <file>` requires
  `--agent-actor-owner` and the existing exact local SQLite Session,
  tools-off/no MCP/subagents/extensions guard. Default disabled.
  Real Host verifies original Actor/Agent and writer epoch at actual
  dispatch; the original Store checks current Project authority and
  quiescent/unused isolated Sandbox. Dispatch serialized **after**
  transport request-ID/budget/parameter gates, not speculative
  concurrent input reader execution. Hello advertises only the
  explicitly enabled setter; no new model tool or resource owner.
- Exact wire params `{ref,name,binding,rev}`. Explicit null is named
  removal; omission refuses. Non-null
  `binding:{source:{driver:DriverKey,source_ref},checkpoint:"required",
  access:"ro"|"rw"}` is only the opaque typed source identity and
  requested maximum policy. Nested and top-level unknown fields
  refuse; no version, path, retention locator, configuration selector,
  destination Project, physical target, attach/replace override or
  recovery/continuation mode from RPC. Independent host selects
  exact incoming retained version and attach/replace mode; match
  every logical field and original positive revision. No implied
  SourceRef disclosure or mount/runtime grant.
- Reuse the existing private v1 attachment/replacement or named-release
  approval file, no new policy schema. Read exactly one strict typed
  variant under its existing bounded exclusive advisory file lease
  at activation and anew per request; retain actual lease through
  the original Host/Store effect, publication/Unknown or terminal
  replay. Current approved file may be renewed by trusted cooperating
  host writer; invalid/missing/busy or mismatching policy fails closed.
  Original canonical current Project and Store scope/manager matched.
  Approval, destination and origins must not overlap bound Agent
  execution paths, in addition to existing Store/approval exclusions.
  Actual driver/pins verify original source/materialization identities
  and whole layout, with extra bound layout exclusions. Host still
  independently excludes other users, physical aliases/mounts,
  ancestor/external writers and backing/retention/private-state users
  through operation and interruption; no new kernel containment proof.
  Closed-retention approval is not a setter approval. Same shared
  loaded approvals and existing materialize/release owners used by
  offline commands; do not duplicate physical implementation.
- Both incoming effect modes share original semantic receipt namespace
  `rpc:stdio:sandbox-sources-set:<request-id>`. Exact existing fingerprint
  includes Sandbox, revision, complete host-selected anchor and attach/
  replace mode; replay cannot substitute a new version, mode or target.
  Only fresh or exact Applied replay in RPC; unresolved or Rejected
  refuses. Existing offline `sandbox-source-attach` / `sandbox-source-replace`
  accept explicit `--agent-rpc-invocation` only with recover, abandon or
  replacement continuation, using the original raw RPC ID and approval.
  No replan or fresh effect under this namespace. Removal retains
  original name/revision/descriptor release claim and immutable fact,
  including safe exact reconciliation and settled replay; no extra
  request ledger. Current redacted bounded Sandbox snapshot response
  only. Original Agent/admission/queue, grant and history unchanged.
  No schema or driver recovery format change.

Validation: real stdio integration 3/3 (including approved attach,
replacement, final release, wrong/nested/duplicate-ID refusal, exact
terminal replay and original-ID interrupted attachment recovery after
Store reopen); existing offline Git lifecycle 1/1; headless protocol
8/8. All-feature/all-target strict CLI Clippy, durable library check,
minimal all-target check (two pre-existing dead-code warnings), full CLI
build, actual approval/Actor dependency and explicit recovery-only flag
smoke, scoped fmt/diff passed. Initial fixture retained an external
shared tool-router reference and prevented exclusive Store reopen; use
fresh tool options per test host, then restart passed. Strict Clippy
required boxing both cold approval variants; final grouped stdio run
passed. Unchanged Store/Host suites and pinned Nix/native-platform
qualification not rerun; existing durable-only binary blocker remains.
No physical containment promotion.

Next: exact live source-aware Actor/Turn admission through original
journal owners when available. Otherwise narrow actual host
`sandbox.create` production consumer or original independently
authorized native artifact/Process recovery proof acquisition.
The narrow Git attachment/replacement/release setter and offline
lifecycle are now actual host consumers; do not duplicate them or
enable recovery from untrusted request-selected paths. General mixed/
unversioned baselines, linked-checkout policy, bound-Agent structural
mutation, source-bearing Actor/Process admission and remaining
checkpoint/Sandbox host surfaces remain held.


---

### `fdcdb54` — Complete EventInput causal binding through original journal adapters

Commit: `fdcdb54946774f64e004c07b079ef1e3504f1c1d`

Parent: `b8564e3047e4cc180e6bc935dbbf046584236739`

Paths in signed cut (6):

- `.agents/docs/CURRENT_HANDOFF.md`
- `.agents/plans/dl200-unified-jobs-agent-events-2026-11-20/TODO.md`
- `crates/aw-agent-core/src/agent.rs`
- `crates/aw-agent-core/src/journal.rs`
- `crates/aw-store/src/journal.rs`
- `src/subagents.rs`

**Original record (historical; superseded next-actions stay verbatim):**

## Latest local implementation delta — 2026-11-26: reconcile EventInput journal bridge and formatting

Parent `b8564e3047e4cc180e6bc935dbbf046584236739` (authenticated
Sandbox source setter) was independently verified published to main.
User explicitly authorized reconciliation of the whole previously dirty
worktree. L5 only.

- Read-only audit identified 41 modified tracked files: 38 exact
  rustfmt-only outputs from existing committed source, three actual
  EventInput journal adapter changes. Comparison normalized both HEAD
  and worktree versions with the same Rust 1.95.0 rustfmt (1.9.0);
  output equality, not whitespace-diff heuristics. Earlier dirty-path
  ownership inference was wrong: no separate unfinished UX, resource
  CLI or networking implementation was present in those changes.
- Phase 2 cutover `e0c6bb31` already calls
  `Agent::bind_event_input/clear_event_input` from the original Actor
  queue; `bd18dcd` already owns durable EventInput scope/one-time
  binding in SessionHandle. The three forwarding edits were omitted
  from signed history. Earlier full CLI checks consumed these working
  copies, so clean published source lacked the required methods.
  Reconcile them together: trusted-host Agent delegates to its existing
  TurnJournal; default bind fails closed for unsupported backends,
  matching clear is idempotent; SQLite SessionHandle delegates to
  its original scope validation and pending hint consumed in begin.
  No new Event, queue, journal, grant, schema or execution owner.
- Complete stable child Agent's BudgetJournal adapter in
  `src/subagents.rs`: forward both methods directly to the original
  journal, without altering delegation reservation or settlement.
  Extend the existing real stable-child lifecycle fixture, not a new
  scheduler: use actual future-only Event subscription, source
  publication and accepted EventInput, the existing trusted Actor
  queue/wake bridge, original budgeted child Turn and result Event.
  Same delivery enqueue replay deduplicates; original source Event ID
  becomes descendant causal root, hop increments once, actual
  delegation attempts account for the one extra Turn. Next ordinary
  continuation has no stale causal root/hop. Existing legacy coalesced
  wake, ordinary continuation and stable child close still exercised.
  Generic Event scheduling beyond that trusted bridge remains out of
  scope. First test observation incorrectly opened an active child
  Session; use the original branch-settlement observation, and the
  source Event's actual ID (fresh root is implicit until delivery).
- Correct the known durable-only non-workspace binary compilation
  failure in the same child adapter file: the workspace-only private
  artifact state directory assignment now has its existing workspace
  feature guard. Service::new still denies tool-enabled children
  without workspace support. No runtime permission change.
- Separate exact 38-file formatting commit from functional correction.
  No additional formatter churn, reserved UX plan changes, reset,
  stash, destructive cleanup, or unrelated feature changes.

Validation: Agent core journal integration 14/14; Store Event causal/
cutover 2/2; original Actor queue 1/1; Agent Jobs wake/disclosure 1/1;
stable child lifecycle 2/2 (including actual accepted EventInput and
ordinary subsequent Turn). Strict all-feature/all-target Core/Store/CLI
Clippy, durable library, minimal all-target, full binary build and
scoped rustfmt/diff passed. Reproduced durable-only missing workspace
field compile error, restored feature guard, then durable-only
all-target check passed (existing feature-specific dead-code warnings);
final strict Clippy, child lifecycle 2/2 and full binary build passed.
No whole-workspace full test suite, pinned Nix/native-platform
qualification or unrelated inventory-test rework claimed.

Next: the earlier journal/resource CLI dirty-path blocker is resolved
by this reconciliation. Recheck current ownership at the next turn
and prioritize original live source-aware Actor/Turn admission under
independent current host authority. Do not infer active concurrent work
from historical dirty-path lists. Phase 3 remains underway; Store v60,
Git recovery v4 unchanged. No new physical containment proof.


---

### `7b92686` — Normalize Rust source formatting

Commit: `7b926864bd0aa1a733323933f56eacdf68b88e72`

Parent: `fdcdb54946774f64e004c07b079ef1e3504f1c1d`

Paths in signed cut (38):

- `src/awnet.rs`
- `src/awnet/identity_continuity.rs`
- `src/awnet/remote_workspace_registry.rs`
- `src/awnet/remote_workspace_surface.rs`
- `src/awnet/remote_workspace_target.rs`
- `src/awnet/services.rs`
- `src/child_actors.rs`
- `src/minimal_sessions.rs`
- `src/resources_cli.rs`
- `src/routing_runtime.rs`
- `src/skill_package.rs`
- `src/tui/agent_chrome.rs`
- `src/tui/agent_resources.rs`
- `src/tui/commands.rs`
- `src/tui/composer.rs`
- `src/tui/extensions.rs`
- `src/tui/markdown.rs`
- `src/tui/onboarding.rs`
- `src/tui/performance.rs`
- `src/tui/picker.rs`
- `src/tui/settings.rs`
- `src/tui/syntax.rs`
- `src/tui/terminal_session.rs`
- `src/tui/theme.rs`
- `src/workspace/agent_view.rs`
- `src/workspace/background.rs`
- `src/workspace/mod.rs`
- `src/workspace/native_dock.rs`
- `src/workspace/native_dock/persistent.rs`
- `src/workspace/owner.rs`
- `src/workspace/persistence.rs`
- `src/workspace/syntax.rs`
- `src/workspace/terminal_control.rs`
- `src/workspace/terminals.rs`
- `src/workspace/ui/async_work.rs`
- `src/workspace/ui/commands.rs`
- `src/workspace/ui/render.rs`
- `src/workspace/viewport.rs`

**Original record (historical; superseded next-actions stay verbatim):**

### Mechanical formatting checkpoint

The preceding EventInput reconciliation (fdcdb549) records the full audit, ownership correction, formatter equality proof, and final functional tests. This separate signed commit preserves exactly the 38 existing Rustfmt-only files; no behavior changes. Both normalized versions were identical with Rustfmt 1.9.0. The subsequent clean all-target check and full binary build passed, both signatures and exact trees were verified, and the authorized fast-forward push was independently confirmed at this commit. No discarded source, stash, reset or unrelated change. This is a distinct checkpoint, not another Phase-3 feature.


---

### `e34da44` — Admit original native source Actors under live approval

Commit: `e34da446d08157a87cac72a65175511fb34c5905`

Parent: `7b926864bd0aa1a733323933f56eacdf68b88e72`

Paths in signed cut (18):

- `.agents/docs/CURRENT_HANDOFF.md`
- `.agents/plans/dl200-unified-jobs-agent-events-2026-11-20/TODO.md`
- `crates/aw-host/src/source_git.rs`
- `crates/aw-store/src/actor_admission.rs`
- `crates/aw-store/src/actor_queue.rs`
- `crates/aw-store/src/agent_host.rs`
- `crates/aw-store/src/agent_owner.rs`
- `crates/aw-store/src/context/mod.rs`
- `crates/aw-store/src/journal.rs`
- `crates/aw-store/src/lib.rs`
- `crates/aw-store/src/sandbox_owner.rs`
- `crates/aw-store/src/sandbox_owner/effects.rs`
- `crates/aw-store/src/sandbox_owner/effects/journal.rs`
- `crates/aw-store/src/sandbox_owner/execution.rs`
- `crates/aw-store/src/sandbox_owner/source_bindings.rs`
- `crates/aw-store/src/source_barrier.rs`
- `src/actor_owner.rs`
- `src/agent_lifecycle.rs`

**Original record (historical; superseded next-actions stay verbatim):**

## Latest local implementation delta — 2026-11-26: live native source Actor/Turn admission

Parent `7b926864bd0aa1a733323933f56eacdf68b88e72` (formatting)
and `fdcdb549` (EventInput forwarding) are signed, published to AW main;
the worktree was clean at entry. L5 only. No new schema (Store v60),
receipt ledger, Actor, queue, execution or tool registry owner.

- Add the owner-local `SandboxExecution` scope: explicit trusted-host
  acquisition of the live independent policy guard on every admission,
  exact original Agent/actor/StoreScope and writer epoch, current
  registered native tool authority (weak identity, exact snapshots),
  isolated bound Sandbox, original named binding/grant/ACL ceilings,
  and exact immutable Session layout. Require all approved bindings,
  matching execution site, no shared Session/Sandbox/layout, no
  unresolved layout reservation, and unleased complete source set
  before new Input/Turn. No source-unaware execution gate is widened.
- `agent_open_with_source` is explicit Manage/CAS under live policy,
  not approval provisioning or implicit admission on activation.
  `activate_with_source` returns the original SessionHandle, carrying
  that scoped acquisition. Persisted open intent survives restart
  but is not live authority; a fresh configured host decision and
  durable grant publication are needed. Original held admission,
  source-free activation, factual close and retirement remain.
- Existing Actor queue claim, Input prepare/accept/dispatch and
  original journal begin recheck current scope; begin requires the
  exact original Dispatching Input (branch anchor, Turn, epoch and
  prompt digest), never an ambient prompt. Original context and
  disclosure gates are retained; journal authority/model/tool starts
  acquire the live policy through their Store transaction. Existing
  actual native effects keep their own live ToolBinding admission
  fence and physical realization guard through effect custody.
  Factual terminal records are not conditional on current approval.
  The source scope is direct native-only; participant authority,
  steer/interrupt/freeze/resume, argument revision, retry/routing/web
  submission and non-native tools do not acquire new source effects.
  Cancellation remains supported by the original owner.
- Correct original tool intent observation for the first owner Input
  segment without participant evidence: corroborate the Run identity
  with the immutable historical Dispatching Input, produced-from
  branch anchor, prompt node/digest, writer epoch and exact Input
  segment identity. No ACL inference or new durable evidence.
  Preserve the original recovery path for journal-linked source
  custody even if persisted admission was open. Broader unresolved
  Run recovery without an original source claim is still held.
- Existing `GitNativeSourceHost` builds the native route and exact
  execution scope together. Acquire actual live approval, verify
  original registered driver and Git materialization pins plus base
  identity before Store admission. This is an independently controlled
  layout, not OS-level containment; no physical proof promotion.
  The original `HostAgentActivation` now consumes the scope, either
  using already-open intent or explicit Manage/CAS opening. No new
  worker or alternate inference loop. No CLI flag activates a
  source-bearing root yet.
- Real configured Git-backed Actor test: deny before grant and while
  held, deny source-unaware activation and journal begin without an
  original Input; first direct Actor Turn executes read/write against
  actual checkout (Git index unchanged), next original queue item
  stays pending on hold and live revocation; reopen Store preserving
  open intent, observe the actual new Sandbox rev after write, create
  fresh independent approval, reject stale persisted grant, publish
  new grant by CAS, activate existing host worker and settle original
  queued Turn once; factual close. No fixture-only authority shim.

Validation: focused real native Actor lifecycle 1/1 (8.13s), grouped
Agent lifecycle 3/3, Store Sandbox 4/4, Host source Process/native 2/2
passed. Broader original Actor suite 44/46: two failures in unchanged
legacy paths, `jobs_send_agent_queue_is_replay_safe_and_revision_fenced`
(expected stale Agent revision Conflict) and
`shared_session_submit_keeps_one_agent_branch_and_uses_participant_provider_authority`
(Session-only permission setup cannot read the Agent binding). The
failure sites are outside new native scope; baseline was not independently
re-run, so neither failure is certified pre-existing or dismissed.
No weakening of those checks or unrelated fixture changes. Strict
all-feature/all-target Store/Host/CLI Clippy and durable-only/minimal
all-target checks passed (existing feature-specific dead-code warnings).
Full all-feature CLI binary link exceeded the 180s time budget; stopped
without a new executable/version claim. All-target Clippy/type checks
passed. Pinned Nix/native-platform and cross-repo qualification not repeated.

Next: investigate the two legacy Actor qualification failures before
broader release. Explicit production configured source-root activation
through the original CLI/stdio owner is the next implementation slice,
followed by live withdrawal/stop and original restart reconciliation of
incomplete source-bearing Turns.
General shared/forked/multi-source-policy dispatch, source-aware
Job/Process/Graph/extension execution and physical recovery proof
remain independently held. Do not treat this direct native scope as
a generic containment or provider-fence implementation. Git physical
verification is intentionally conservative per admission; reuse of
verified live pins without redundant full Git probes remains a hot
path optimization, subject to preserving exact current mapping proof.


---

### `1215c2e` — Reconcile Agent queue revision and local history disclosure

Commit: `1215c2e3c7c9e63c475a271099f266f34714c59a`

Parent: `e34da446d08157a87cac72a65175511fb34c5905`

Paths in signed cut (5):

- `.agents/docs/CURRENT_HANDOFF.md`
- `.agents/plans/dl200-unified-jobs-agent-events-2026-11-20/TODO.md`
- `crates/aw-store/src/actor_queue.rs`
- `crates/aw-store/src/history_owner.rs`
- `src/actor_owner.rs`

**Original record (historical; superseded next-actions stay verbatim):**

## Latest local implementation delta — 2026-11-26: reconcile committed queue revision and local history projection

Parent `e34da446d08157a87cac72a65175511fb34c5905` (live native
source Actor/Turn admission); published AW main remains `7b92686`.
L5, clean at entry. No new durable schema, receipt, owner or mode.

- Reproduced both earlier Actor qualification failures with retained
  pre-native-change test executable `aw-0e4d37c92bc526ba` (mtime
  2026-11-25 12:13 UTC; lacks the new native Actor test), with the same
  assertion/permission failure sites. Exact parent source comparison
  confirms the queue acceptance and Agent ACL binding paths were
  unchanged by e34da44. The old binary is historical reproduction,
  not a rebuilt or cryptographically attributed exact parent.
- Ordinary encrypted queue publication in the original immediate
  transaction now requires exact branch and open lifecycle (held
  admission still permits staging/queueing), checks optional original
  Agent revision, appends the Pending fact and advances the same
  branch's authoritative Agent rev once. No schema, new index or
  receipt. `actor_queue_enqueue_minted_at_revision` shares the original
  owner with existing unconditional/direct enqueue APIs. Self and
  delegated-parent jobs_send compatibility CAS now reaches the
  actual transaction; normal additive model-facing input has no CAS
  requirement. Original prior exact request replay still occurs
  before fresh CAS; rejected or repeated custody does not advance
  rev. Delegated capacity reservation/cleanup unchanged. Prepared
  construction and staged input Send retain their original publication
  owner and rev behavior, so no double increment or per-item rev fanout.
- Shared Session/Agent regression now demonstrates Session
  participation alone cannot read the exact Agent binding; explicitly
  grant View+Submit via the existing Agent ACL/HistoryGrant owner.
  No automatic synchronization, grant broadening or public Session
  authority resurrection. This uncovered actual duplicated history
  after same-Agent audience expansion: the current HistoryBase may
  seal the Agent's own local span for disclosure/retention, but it is
  not a second inherited data prefix. Reuse the existing self-span
  skipping selector (renamed `inherited_base_for_branch`, bounded)
  for effective history and factual Turn provenance as well as sealing.
  Verify actual inherited spans as before; append the original local
  projection once. Existing exact settled-Turn lookup, local immutable
  nodes, HistoryGrant pointer, retained seals and manifest authorization
  are preserved. No new persistence or lazy writes. Extend existing
  real fork lifecycle with inherited seed, local Turn, new audience,
  exact original provenance and refork; both Turns appear once.
- The older explicit participant dispatch still uses its legacy
  Session participation/audience evidence. This slice corrects the
  fixture's independent Agent binding grant and actual history owner,
  not a full legacy participant execution/access_generation cutover.
  Keep that separate qualification item; do not infer source-bearing
  or shared execution from the corrected test. Native source execution
  remains deliberately exact owner-only.

Validation (final source, L5 Rust 1.95.0): full Actor owner suite
46/46 (44.06s; both previous failures now pass); History owner 4/4
(2.38s), Store queue 8/8 (13.01s), staged input plan 1/1,
checkpoint owner 4/4, Agent lifecycle 3/3 (actual native source Turn/
restart included), stable child lifecycle 2/2. Strict affected
Store/Host/CLI all-feature/all-target Clippy, durable-only and minimal
all-target checks, full all-feature CLI build (35.94s incremental)
and actual version smoke `aw 0.15.0` passed; prior link timeout resolved.
Existing feature-specific dead-code warnings remain. Scoped rustfmt/
diff and exact signed checkpoint. No full workspace test-suite,
pinned Nix or cross-platform qualification claimed. No parent rebuild;
historical earlier-binary reproduction and source comparison as above.

Next: explicit production configured Git source-root activation
through the existing CLI/stdio owner, without ambient root realization
or implicit grant/admission. Reuse `GitNativeSourceHost::build_execution`,
`SandboxExecution`, original SessionHandle and Actor service. Keep
live withdrawal and incomplete-Turn recovery, legacy participant
Agent ACL/evidence cutover, broader Job/Process/Graph/extension
containment and independent physical recovery held until individually
qualified. No frozen dotlink changes.


---

### `c963f43` — Activate approved native Git source Agents through stdio

Commit: `c963f43d4143b5a663cf9940f2e51269f3914b9f`

Parent: `1215c2e3c7c9e63c475a271099f266f34714c59a`

Paths in signed cut (6):

- `.agents/docs/CURRENT_HANDOFF.md`
- `.agents/plans/dl200-unified-jobs-agent-events-2026-11-20/TODO.md`
- `src/headless.rs`
- `src/main_full.rs`
- `src/native_source_root.rs`
- `tests/native_source_rpc.rs`

**Original record (historical; superseded next-actions stay verbatim):**

## Latest local implementation delta — 2026-11-26: production configured native source-root stdio

Parent `1215c2e3c7c9e63c475a271099f266f34714c59a` (queue/history
correction); published AW main remains `7b92686`. L5, clean at entry.
Original source-aware Actor, journal and Git native route from e34da44
now consumed by the actual CLI, not a second owner or scheduler.

- Workspace-feature startup:
  ```text
  aw rpc --agent-stdio --agent-actor-owner --state-dir <existing-private-Store>
    --session-id <exact-ID> --session-branch <ID-or-name>
    --agent-native-source-root <existing-private-approval-directory>
    --agent-native-source-grant-rev <expected-grant-revision>
    [--agent-native-source-open-rev <expected-Agent-revision>]
    --tools-mode read-only|rw --tools-allow <explicit-native-tool-names>
  ```
  The explicit grant CAS is required (0 only for first grant); new
  process authority is fresh, not reconstructed from persisted grant.
  Held Agent additionally needs explicit matching Manage-authorized open
  revision. Already-open intent alone gives no live authority; open
  flag optional there, still CAS if specified. Startup does not create
  a Store/Agent/Session, infer a grant, resume an ambient root, or
  dispatch an Input. No context/layout transfer, implicit model setup
  wizard, shared provider, routing, project-resource/skill/system
  overrides, subagents, MCP/extensions, shell, Remove, Graph or Process
  route. No other optional checkpoint/Sandbox/Vault admin capability in
  this initial narrow execution mode. Exact saved local Session ID
  required; branch selector resolves to the exact canonical Agent
  pinned by the independent config. Other RPC modes remain unchanged
  except raw prompt now truthfully disabled at the transport gate for
  all bound Actor owners, including templates.
- `native_source_root::Selection::activate` selects the existing
  Session/Agent/active writer through the authenticated local OS owner.
  Checks exact saved cwd/tool root/system/provider destination (no
  transfer), explicit native tool mode/unique allowlist, original
  open/held CAS, current grant revision, read-only original history/
  reconciliation state, private canonical state/approval dirs and
  physical/lexical separation. Reuse the existing strict v1
  `git-native.json` approval format and
  `GitNativeSourceResolver::provision_configured_approval_with`;
  callback checks the exact selected Agent, Sandbox, full source set,
  immutable layout, actual same stable owner identity (configured
  actor is local authenticated principal or original Session owner),
  writer and access ceiling before Git checkout/artifact probes.
  Registered actual Git and native filesystem drivers only. No
  persisted policy minting or new source schema. Host independently
  excludes other writers/users, aliases, mounts, backing/private state
  access through execution and interruption, as with existing native
  approval; no kernel containment claim.
- Existing configured provider selection (including separately
  authorized local/OAuth/server-account provider selection), current
  live host decision, explicit grant CAS, `build_execution`, optional
  explicit Agent-open CAS, `activate_with_source`, original history/
  SessionHandle and `Service::attach_for_agent_with_source`. Existing
  Host receives that actual Agent and Actor owner; bypass only ambient
  tool construction and duplicate tool-free RPC Runtime attachment.
  Same `aw::headless::serve_stdio`, original encrypted queue, step,
  query, inspect/disposition, cancellation, state/messages operations.
  No event router/automatic wake, new resource admin ports or model
  tools registered. RPC cannot choose policy paths, versions, provider,
  source set, Actor, grant or recovery selectors. Explicit grant and
  Agent open are original separate durable mutations: a subsequent
  startup failure can leave a factual grant/open intent, but no live
  policy or executable route survives failed startup/process exit.
  Do not silently roll back these facts or retry effects. Observe
  current revisions using original Store/SDK owners before startup.
- Existing native approval is a live in-process decision from a
  protected configuration snapshot. Editing/removing that file alone
  does not withdraw an already-live decision. Restart requires fresh
  configuration including actual current Sandbox rev after writes and
  a fresh explicit grant CAS. No new live withdrawal endpoint or
  incomplete-Run proof; separately qualify next. Normal source-unaware
  activate still denies. Original native tool fences and factual
  settlement unchanged.

Validation (L5 Rust 1.95.0, final source): actual executable
native-source RPC 1/1 (7.35s) with private Git/SQLite fixture and
loopback SSE provider, no real credentials. Ordinary resume, missing
grant CAS, held/stale open, shell selection, unrelated admin flag,
wrong physical root identity refuse before first grant/model; valid
startup runs real read/write and leaves second Input queued; stale
Sandbox/grant approval refuses; fresh approval/regrant on restart
settles original queued Input once, then idle. Exact two native tools
at provider, raw prompt disabled, no extra model dispatch, unchanged
Git HEAD/index/original tracked content; durable grant revisions 1/2.
Headless 8/8, prior stdio integration 3/3, Agent lifecycle 3/3 passed.
Strict all-feature/all-target CLI Clippy, durable-only/minimal
all-target checks (existing dead-code warnings), full all-feature
executable build (47.08s incremental), actual version/help and
Actor-owner required flag smoke, scoped rustfmt/diff passed.
Initial routing-option type-check correction was completed before
final validation (role/lineage are defaulted strings, not optional
route selectors). No full workspace test-suite, pinned Nix or
native-platform qualification repeated.

Next: explicit live withdrawal/stop and original incomplete-source
Turn recovery, including independent physical native artifact proof.
Do not promote broader source-bearing Process/Job/Graph/extension
dispatch or general shared/participant/forked source execution.
Legacy participant Agent ACL/access_generation cutover remains a
separate qualification item. Store v60, Git recovery v4 unchanged.
Frozen dotlink physical Sandbox untouched.


---

### `3e4132b` — Withdraw live native source authority and cancel the original Turn cooperatively

Commit: `3e4132bf9b646e45e26b5b62e22f5699c09a911b`

Parent: `c963f43d4143b5a663cf9940f2e51269f3914b9f`

Paths in signed cut (11):

- `.agents/docs/CURRENT_HANDOFF.md`
- `.agents/plans/dl200-unified-jobs-agent-events-2026-11-20/TODO.md`
- `crates/aw-agent-core/src/control.rs`
- `crates/aw-host/src/source_approval.rs`
- `crates/aw-host/src/source_git.rs`
- `crates/aw-host/src/source_process.rs`
- `src/actor_owner.rs`
- `src/headless.rs`
- `src/main_full.rs`
- `src/native_source_root.rs`
- `tests/native_source_rpc.rs`

**Original record (historical; superseded next-actions stay verbatim):**

## Latest local implementation delta — 2026-11-26: live native source withdrawal and cooperative Turn cancellation

Parent `c963f43d4143b5a663cf9940f2e51269f3914b9f` (production
configured native source-root stdio). Published AW main `7b92686`.
L5 only, clean at entry; no new durable schema or execution owner.

- `NativeSourceApproval::request_withdrawal` is monotonic, nonblocking
  withdrawal of this one independently selected live policy. The shared
  atomic fence is checked after acquisition of the original read guard:
  new admission fails immediately, already admitted guards retain the
  actual decision/pins through the original factual worker settlement.
  Existing async `revoke` first withdraws then drains those guards via
  the original write lock. Neither operation claims physical Process
  stop, and neither mutates durable SandboxGrant evidence. The revoked
  in-process owner can never be reactivated. Nonblocking withdrawal may
  retain the decision/pins until explicit drain or owner destruction.
- The explicitly configured native root returns the same Git host
  approval as a narrow `LiveSourceWithdrawalPort`. Only that bound
  local stdio mode advertises `native_source_withdraw`; strict empty
  object params, no target/ref/path/provider/revision/recovery selection.
  Reader thread invokes the one live decision and signals the existing
  active cancellation token, if any. Response states
  `{admission:"withdrawn",newly_withdrawn:bool,cancel_requested:bool,
  durable_grant:"unchanged",note:...}`. No "stopped" or "drained"
  acknowledgement; no new persisted withdrawal receipt or grant/Agent
  mutation. Repeated distinct-ID withdrawal is monotonic/idempotent;
  duplicate frame identity rejected before the port. Existing queued
  items are not deleted or requeued, no auto resume/renew. New custody
  crossing during withdrawal can remain uncertain at its original
  boundary; never assert such a race is a no-effect disposition.
  Editing/removing private config alone remains insufficient to withdraw
  an existing live decision; new process startup still needs fresh
  independent approval and explicit grant CAS. This host control is
  not available to model tools, shared participants or remote peers.
- Move the original bounded connection-local request ID/budget check
  from the response loop to the original stdio input reader, before all
  concurrent live operations including abort. Single bounded identity
  set; ordered Rejected response through the same channel. Previously
  an invalid duplicate identity could reach a concurrent port even
  though the response loop rejected its result. Existing strict
  parameter validation and original durable operation receipts remain.
  No new transport queue or durable request ledger. Live operations
  still use the bounded reader lane; no claim of hard real-time stop or
  bypass of reader backpressure.
- `AgentSessionController::run_once_verified_with_cancel` and
  `Service::run_once_with_cancel` pass the existing trusted host token
  into the original default-provider/verified-Input Turn path. Existing
  selected-provider/participant restrictions retained. Replace stdio
  Actor step's outer select (which dropped the active future) with this
  cooperative path. A signal is not a provider-side cancellation proof;
  attempted paid work records its actual failed/cancelled attempt and
  unverified usage. Already-started native blocking work retains its
  original lease/guard until factual completion, or Unknown requiring
  recovery. A cancelled Turn may still have original independent
  hazards; protected-output disclosure validation is not weakened.
- Extend actual executable/loopback fixture: rejected duplicate and
  malformed withdraw, actual dispatched provider request, withdraw while
  active, distinct-ID repeated withdrawal, factual cancelled Turn and
  unverified original attempt, no more model dispatch, next Input
  remains pending, durable grant still active at original revision,
  unchanged original Git state. Extend existing detached native worker
  test: immediate withdrawal denies new admission before drain,
  existing worker still owns exact source mutation barrier/guard
  through factual worker settlement; no synthetic ToolFinished.
  Existing concurrent constructor test also verifies duplicate ID
  cannot reach its actual port.

Validation (L5, Rust 1.95.0): actual executable native source RPC
1/1 (9.09s), including live withdrawal during actual seventh provider
request, duplicate/malformed refusal, repeated withdrawal, cancelled
original Turn with unverified provider usage, one pending Input left,
no more dispatch and unchanged grant/Git state. Headless 8/8 (duplicate
concurrent constructor blocked), Actor owner 46/46, Agent lifecycle
3/3, Host native/Process 2/2 (immediate withdrawal + detached worker
drain), prior stdio integration 3/3, Core journal 14/14 passed.
All-feature/all-target type-check and strict affected Core/Host/CLI
Clippy, durable-only/minimal all-target checks (existing feature-specific
dead-code warnings), full all-feature binary build (51.06s incremental)
and actual version smoke aw 0.15.0, scoped fmt/diff and signature.
No complete workspace suite, pinned Nix or native-platform qualification
claimed. No real provider or user source effects.

Next: original incomplete-source Turn restart reconciliation and
production independent native artifact/Process recovery proof
acquisition. Live withdrawal is separate from durable grant CAS and
does not give physical stop or recovery proof. Broader source-aware
Process/Graph/Job, shared Agent/participant access-generation cutover
and OS containment remain held. Store v60, Git recovery v4 unchanged.
Frozen physical Sandbox unchanged.


---

### `7b5dae5` — Recover pre-tool source Runs and exact native artifact custody

Commit: `7b5dae500bcf19e1af98c92eedc1e31256eb12fd`

Parent: `3e4132bf9b646e45e26b5b62e22f5699c09a911b`

Paths in signed cut (10):

- `.agents/docs/CURRENT_HANDOFF.md`
- `.agents/plans/dl200-unified-jobs-agent-events-2026-11-20/TODO.md`
- `crates/aw-host/src/source_git.rs`
- `crates/aw-store/src/lib.rs`
- `crates/aw-store/src/sandbox_owner.rs`
- `crates/aw-store/src/sandbox_owner/effects.rs`
- `crates/aw-store/src/sandbox_owner/effects/journal.rs`
- `src/main_full.rs`
- `src/native_source_recovery.rs`
- `tests/native_source_rpc.rs`

**Original record (historical; superseded next-actions stay verbatim):**

## Latest local implementation delta — 2026-11-26: pre-tool restart and exact native artifact recovery

Parent `3e4132bf9b646e45e26b5b62e22f5699c09a911b` (live withdrawal);
published AW main `7b92686`. L5, clean at entry. Store v60, Git
recovery v4 unchanged; no new execution owner or receipt ledger.

- The exclusive owner startup compatibility gate previously refused
  every unresolved source-bearing Run lacking an original source
  claim, including process loss during its first provider request.
  `require_pre_tool_run_in` accepts only exact direct owner Input
  provenance with no ToolStarted/ToolFinished/ToolRevised, no possible
  mutation effect, no unresolved Run hazard, original first attempt
  and no routing/web dispatch. Require original Store/owner-lock
  incarnation, exact prompt/branch anchor/revision/writer epoch,
  original immutable Dispatching Input and owner identity; if an
  authority segment exists it must be the single exact first owner
  Input segment. No current grant, provider or SourceDriver needed
  merely to reconstruct the interrupted Run. Direct/staged modes
  remain quiescent-only; the existing claimed-effect recovery gate
  remains unchanged. Original Store recovery reconstructs a failed
  Turn with unknown provider usage/attempt, not a new attempt or
  a fabricated provider result. Original Input/queue uncertainty
  remains independently inspectable; no automatic replay or retire.
  **Unclaimed ToolStarted remains held**, even a native/read intent:
  absence of a source claim alone is not physical no-start proof.
- Add `SandboxToolRecoverySelection` and
  `sandbox_recover_tool_source_effect_exact` sharing the original
  recovery transaction with the generic SDK method. Exact original
  driver and optional Sandbox selection is checked before consuming
  any recorded quiescence or immutable release. No cross-driver
  replay. Existing `GitNativeSourceResolver::recover` and configured
  recovery share the same physical inspection/custody implementation.
  Registered typed native/Git driver selection is lazy for missing
  physical proof; released replay needs no checkout or artifact
  namespace probe. Recorded quiescence retains its original Store
  binding revalidation/release path. No second cleanup mechanism.
- New actual offline command:
  `aw native-source-recover <private-recovery-approval.json>`.
  The strict v1 file is in the **original private artifact state
  directory**, whose identity is independently approved. Fields:
  `{version,store_directory,store_id,store_generation,manager,agent,
  sandbox,turn,call,base,base_identity,artifact_state_identity,
  repositories:[{location:GitSourceLocation,binding_rev,access}]}`.
  GitSourceLocation is `{name,repository,repository_identity}`;
  directory identities are volume/object pairs. Exact local OS
  principal/exclusive existing Store, current Agent View and Project
  writer authority, original tool journal/claim and original driver
  required. Private advisory approval lease across operation; match
  exact original complete named source set, current binding revisions
  and access ceilings, original base and physical identities. First
  physical recovery consumer deliberately supports only private
  ordinary checkouts (one base or named children), with contained
  Git administration and disjoint Store/artifact roots. Linked
  worktrees/other drivers not promoted. Independently trusted host
  must ensure permanent quiescence of original native worker and
  actual original artifact namespace custody, excluding surviving/
  external writers, aliases, mounts, other Stores and backing users
  throughout. Exclusive Store/pins are not kernel containment or
  sufficient evidence of arbitrary Process death. No creation of a
  missing artifact namespace; original driver verifies exact backing/
  materialization, protected Git paths and actual existing registry.
  Cleanup only exact owned artifacts using original lower capability;
  preserve unowned lookalikes. Guard and pins through original
  release/Unknown settlement. Terminal replay matches original
  Agent/Turn/call/Sandbox/driver without re-running physical proof
  or requiring old checkout. Outcome is explicitly source_effect_only;
  no whole-Run hazard acknowledgement, queue disposition, new grant,
  activation, tool retry or modification of the original Turn.
- Extended existing executable fixture (one private Store, Git
  checkout, loopback provider): actual process kill during first
  provider request of a new Turn, no tool intent; reopen preserves
  interrupted_unknown/unverified provider attempt, exact Dispatching
  Input/Accepted queue, later pending item. Original explicit Input
  and queue inspection (not provider/no-effect proof) lets a fresh
  independent approval dispatch the next Input. At real private
  Stage fault fixture boundary (reserved/finalized record and actual
  owned stage file), actual native write leaves source custody
  unresolved. Restart and offline recovery wrong artifact identity
  refusal, exact cleanup, unowned lookalike retained, original
  source barrier released, one Sandbox rev advance, history
  unchanged; wrong Sandbox/driver replay denied, exact released
  replay with checkout temporarily absent succeeds. No fixture DB
  row fabrication, real provider credentials or user source effects.

Validation (L5 Rust 1.95.0, final source): expanded actual executable
native-source RPC/recovery 1/1 (14.78s), including original no-tool
Run process loss and separate real native write with fault-injected
original artifact record. Initial fixture comparison used a HistoryState
without PartialEq; compare the same serialized history instead. Initial
queue-priority fixture accidentally used negative (urgent) priority;
corrected to positive later priority. Both corrections are test-only.
Host native/Process 2/2 (7.71s), Store Sandbox 4/4, source barrier 1/1,
Actor 46/46 (46.71s), Agent lifecycle 3/3 passed. Strict all-feature/
all-target Store/Host/CLI Clippy, durable-only/minimal all-target checks
(existing feature-specific dead-code warnings), full all-feature CLI
build (48.13s incremental), actual version/help smoke, scoped fmt/diff
and signed checkpoint. No full workspace, pinned Nix or native-platform
qualification claimed. Actual process loss during a native mutation
was not simulated in the executable test; the existing Host interrupted
custody suite also passed. No broad Run-hazard or containment promotion.

Next: original whole-Run hazard and custody reconciliation using
complete original native effects/proofs; handle unclaimed ToolStarted
only with actual original route/no-start evidence, never merely
absence of a claim. Production explicit original Input/queue
disposition and physical recovery of linked layouts/Process sources
remain separate; no blanket inspection acknowledgement, Process
containment or source-aware shared/Graph/Job execution promotion.
Frozen physical Sandbox unchanged.


---

### `a747e78` — Reconcile original native Turns from complete source release evidence

Commit: `a747e7813b624786fca4ebd4f100cefc73290328`

Parent: `7b5dae500bcf19e1af98c92eedc1e31256eb12fd`

Paths in signed cut (15):

- `.agents/docs/CURRENT_HANDOFF.md`
- `.agents/plans/dl200-unified-jobs-agent-events-2026-11-20/TODO.md`
- `crates/aw-store/src/actor_admission.rs`
- `crates/aw-store/src/actor_queue.rs`
- `crates/aw-store/src/journal.rs`
- `crates/aw-store/src/lib.rs`
- `crates/aw-store/src/sandbox_owner.rs`
- `crates/aw-store/src/sandbox_owner/effects.rs`
- `crates/aw-store/src/sandbox_owner/effects/journal.rs`
- `crates/aw-store/src/sandbox_owner/effects/journal/run_recovery.rs`
- `crates/aw-store/src/sandbox_owner/source_bindings.rs`
- `src/agent_lifecycle.rs`
- `src/main_full.rs`
- `src/native_source_recovery.rs`
- `tests/native_source_rpc.rs`

**Original record (historical; superseded next-actions stay verbatim):**

## Latest local implementation delta — 2026-11-26: exact whole-Run native recovery and Input/queue disposition

Parent `7b5dae500bcf19e1af98c92eedc1e31256eb12fd` (pre-tool restart
and native artifact recovery). Published AW main remains `7b92686`.
L5, clean at entry; Store v60, Git recovery v4 unchanged. No new
durable receipt, schema, effect owner or execution path.

- New original Store logical recovery consumer:
  `SessionStore::reconcile_native_turn(manager,canonical_agent,turn)`,
  actual offline `aw native-turn-reconcile --state-dir <existing-private-Store>
  <canonical-Agent> <original-Turn>`. No physical config selector
  or approval implied: each actual effect must already be released
  by its original owner (including explicit native-source-recover
  when necessary). Exact local OS principal/exclusive existing Store,
  current Agent Manage and Project writer/Session owner with original
  active writer epoch, exact bound open Git Sandbox/layout. Terminal
  attached original Run of a prior stopped/fenced owner-lock
  incarnation in the same Store scope, no live Run in the backing
  Session. Current live owner, unrelated/foreign Run, noncanonical
  Agent, attachment conflict or changed owner epoch refuses.
- Reuse the existing exact direct owner Run provenance from pre-tool
  startup compatibility: original first attempt, immutable prompt
  node and branch admission anchor, epoch, original Dispatching
  Input/prompt digest, original owner identity/process/Store scope
  and first owner authority segment (if recorded), no web/routing
  lineage. Preserve the existing pre-tool no-intent-only startup
  predicate. No generic no-start inference from missing claim.
- Scan the entire bounded original immutable Run journal. Every
  ToolStarted must be original direct local trusted-host non-Remove
  native Read/Write, unique exact original intent; original
  Sandbox/native driver claim, same complete named Git sources and
  original versioned binding digest, exact ToolFinished or original
  Interrupted Turn and actual immutable positive release. Missing/
  Unknown/unclaimed/mixed driver/unsupported intent, orphan terminal,
  revised tool or partial release refuses. ToolDenied is not a started
  effect. Compare actual write intents to original Run possible_effect
  and exact hazard root/session. Use the same claim binding validator
  as per-effect recovery, with a read-only durable binding selection;
  factual logical recovery does not require registered live drivers or
  checkout probes. Never release source barriers here or manufacture
  source settlement.
- In one original immediate Store transaction, settle only this Run's
  needs_inspection hazard with existing effects.inspected audit fact
  (or retain already-settled/no hazard), then use original Input
  and queue fact owners. Exact dispatching/Unknown Input becomes
  Inspected, never successful or retryable; existing terminal Input
  retained. Exact Accepted queue must match original Run process,
  Store generation, Input sequence/Turn/epoch/target/digest/priority/
  Session/branch and local site. Retire as Inspected, or Settled only
  if original Input was already factually Settled (missed queue ACK).
  Direct owner Input without queue supported; missing reserved qi_
  receipt refuses. Shared original claim validation/retire helper
  used by normal finalization too. No pending unrelated Input changed.
  One Agent revision advance for actual reconciliation, no write on
  exact terminal replay. Delete only original private encrypted
  queue payload after immutable terminal commit; replay can finish a
  missed unlink (original idempotent SecretStore delete). Return
  redacted `{turn,source_effects,hazard_cleared,input,queue,changed}`;
  hazard_cleared/changed indicate this invocation's mutation, not
  provider success or new authority.
- Do not rewrite original failed/interrupted/cancelled Turn,
  provider attempt/usage, retry policy or hints, source release,
  Sandbox revision, grant or other Run/import/coordination hazards.
  Generic Session journal acknowledgement now retains the original
  source-unaware layout gate; it cannot blanket-clear source-bearing
  hazards, even from a live source-aware journal. Existing legacy
  source-free inspection remains. No automatic replay, grant/open or
  source-bearing retry promotion. Explicit fresh live approval and
  grant still required for subsequent Input.
- Extend the existing actual native RPC fixture, not parallel mock
  owners: no-tool process kill + original unknown provider Run,
  production reconciliation/terminal replay instead of manual Input/
  queue inspection. Then real read (already released), native write
  with injected exact Stage reservation and unowned lookalike,
  actual process kill awaiting the following provider response.
  Original interrupted Run has both native intents, unknown last paid
  attempt, original Dispatching Input/Accepted queue and next pending
  Input. Partial-release whole-Run refusal preserves all custody;
  existing native-source-recover removes exact artifact only, releases
  original write and advances Sandbox rev once, but Run hazard
  remains. Exact whole-Run reconciliation clears only this hazard,
  retires original Input/queue, one Agent rev, no Turn/history payload
  rewrite; replay no changes. Fresh approved native root settles
  only the next pending Input. Actual Git HEAD/index/tracked contents
  preserved. Existing real Host lifecycle also checks generic
  acknowledgement and same-current-owner whole-Run refusal.
  Crash after real write before final Run settlement is qualified;
  actual OS loss inside native filesystem mutation remains separate.

Validation (L5 Rust 1.95.0, final source): actual executable native
RPC/crash/whole-Run recovery 1/1 (18.62s), including no-tool and
post-native-write process kills, partial proof refusal, original
Input/queue disposition, idempotent replay and subsequent pending
Input only. Agent lifecycle 3/3, Store Sandbox 4/4, Actor Input
admission 2/2, Store queue 8/8, original recovery 2/2, Host native/
Process 2/2, full Actor owner 46/46. Initial type-check corrections
used the original Transaction for release lookup and imported the
existing SecretStore trait; final check passed. Strict all-feature/
all-target Store/Host/CLI Clippy, durable-only and minimal all-target
checks (existing feature-specific dead-code warnings), full all-feature
CLI build (56.59s incremental), actual version/help smoke, scoped
rustfmt/diff and signed checkpoint. No full workspace suite, pinned
Nix or native-platform qualification repeated. No real user source
or provider effects.

Next: narrow unclaimed ToolStarted proof/recovery only if actual
original source route/no-start can be established, including
journal-boundary loss before claim. Also qualify linked checkout
artifact proof and independent Process quiescence/containment.
Current direct native lifecycle now has explicit startup, live
withdrawal, pre-tool/claimed-effect restart, per-effect physical
recovery and whole-Run/Input/queue reconciliation. Do not create
alternate recovery ledgers or broaden held shared/participant,
Graph/Job/Process/extension execution. Frozen dotlink unchanged.


---

## 9. Copy-ready next-agent prompt

See [standalone copy-ready prompt](AW-DL200-PHASE3-NEXT-AGENT-2026-11-26.md).

Use **dotlink---l5 as the ONLY source-authoring connector**.

Continue DL-200 R6 / Phase 3 in:

- AW: `/home/pvl/spaces/abird/src/aw`
- dotlink: `/home/pvl/spaces/abird/src/dotlink`
- Frozen read-only release: `/home/pvl/spaces/abird/src/dotlink-017-mounts`

Read these files in order (relative to AW):

1. `AGENTS.md`
2. `.agents/plans/README.md` and only the active DL-200 line in `.agents/plans/TODO.md`
3. `.agents/archive/2026-q4/notes/AW-DL200-PHASE3-FULL-COMPREHENSIVE-HANDOFF-2026-11-26.md`
4. The active plan `.agents/plans/dl200-unified-jobs-agent-events-2026-11-20/`:
   `README.md`, `SPEC.md`, `IMPLEMENTATION.md`, `TODO.md`
5. `.agents/docs/CURRENT_HANDOFF.md`, newest actual signed delta, and relevant live owner source/tests.

Read §§1–7 of the comprehensive handoff first, then §8 (all 24 subsequent
signed checkpoints), and Appendix A (the full preceding comprehensive
handoff including nested historical records, initial design and original
R1–R6 decisions). Follow the historical design index to any needed original
plan. The sealed SPEC governs behavior; live source and actual executed
tests establish implementation truth. Historical pending statements are not
current instructions.

Last verified signed implementation at handoff:
`a747e7813b624786fca4ebd4f100cefc73290328`.
Last independently verified published AW main:
`7b926864bd0aa1a733323933f56eacdf68b88e72`.
Store v60, Git derive recovery v4, version 0.15.0.

**Revalidate before editing.** The previously interrupted whole-Run native
recovery changes landed at `a747e78` on exact parent `7b5dae5`. Read its
signed delta and actual owner tests. The direct native whole-Run hazard and
original Input/queue disposition from complete positive release proofs is
implemented; do not repeat it, pre-tool restart, individual native source-
effect recovery, live withdrawal, native Actor/Turn admission, source-root
CLI activation or the already qualified offline Git lifecycle. Preserve any
new concurrent changes and staging; inspect only actual signed deltas or
owned live paths.

**Priority:** narrow unclaimed ToolStarted recovery only with positive
original route/no-start proof (including journal-boundary loss before
claim). Absence of claim or cancellation is not proof. Then close the
remaining production physical authority and recovery boundaries in §5,
including linked Git layouts, native/Process recovery and actual source-
aware Job/Process/Graph/extension dispatch, without broadening unsupported
containment or shared/participant execution. If owners are occupied, select
one substantive independent remaining production authority/host integration
from §5 or checkpoint without colliding. Phase 3 remains underway until
the actual sealed acceptance gates pass.

Keep everything elegant, simple, clear and intuitive. This is a composable,
efficient Rust library: favor zero-cost abstractions where natural, preserve
reusable primitives for future models/hosts, and choose simple high-performance
design where practical. Target real hot paths; avoid convoluted maintenance,
over-granular tests/evidence pinning, fixture proliferation and duplicate
semantic owners. One grouped meaningful test per affected owner plus actual
integration and relevant strict lint/build checks.

Limit each implementation turn to approximately 30 minutes. Stop at the next
coherent tested checkpoint, update the durable CURRENT_HANDOFF and active
TODO with actual results and pending items in coordination with their owner,
sign only owned changes and verify the exact tree/parent/signature. Preserve
other agents' changes and staging, no A1, no new worktree, no reserved UX
plans, no frozen physical Sandbox/mount/config-v13 modifications. No push,
publish, tag, deploy or repin without separate authorization.

Begin by revalidating current repository state and actual owner availability.

---

# Appendix A — full historical November 25 late comprehensive handoff

The following is reproduced verbatim from the prior signed documentation
checkpoint. It includes nested prior comprehensive handoffs; their
dates, statuses, ownership and next actions are historical. The original
design corpus remains intact at the referenced paths.

# AW + dotlink / DL-200 R6 — comprehensive Phase-3 continuation handoff (November 25, late)

**2026-11-25 · L5 · implementation tip `ffa8fc9` · Store v60 · Git recovery v4**

This is the canonical current onboarding document for the DL-200 effort. Start
with §§1–7; use §8 for the complete subsequent implementation record and
Appendix A for the full previous comprehensive handoff, reproduced verbatim.
That appendix already includes the previous late handoff, original design and
R1–R6 decisions, full Phase 0/1/2 lineage and the earlier Phase-3 ledger. All
original design files and historical handoffs remain intact at their original
paths. The current incremental record remains in `CURRENT_HANDOFF.md`; no
historical content has been deleted or replaced. Prior dated status, hashes,
next actions, blockers and test results are historical facts, not today's queue.
The sealed SPEC governs behavior; live source and executed results establish
implementation truth. This handoff does not reseal or change the design.

## 1. Exact continuation and publication state

Latest verified signed implementation checkpoint:

```text
ffa8fc940fd82468925be3505adf7aa6082399b4
Expose replay-safe empty-baseline checkpoint restore through trusted stdio
parent: 077ac07803d9fa19db9743393cc4e68f2a6f4676
```

HEAD/main matched this implementation tip when the documentation was prepared;
expect a signed docs-only checkpoint above it. Revalidate actual HEAD/main,
expected parent, owned paths and signature before any new implementation. All
ten intervening implementation signatures since `cf0b131` were independently
verified in this handoff turn with the expected ED25519 key. No unfinished job
from these ten turns is required for continuation. Acknowledged completed jobs
are historical; do not restart them just to reconstruct evidence.

| Ref / role | Observed or previously verified value |
|---|---|
| AW implementation tip | `ffa8fc940fd82468925be3505adf7aa6082399b4` |
| Previous comprehensive docs checkpoint | `cf0b131e3f6e7beb681060f4cbdaf430ff0df2b1` |
| Last independently verified AW remote main (prior authorized push) | `4ddeed8d0023cd0222633fc496f0d252e3dda54c` |
| AW local origin/main at handoff | `4ddeed8d0023cd0222633fc496f0d252e3dda54c` |
| AW shared Process/R6 published corrective baseline | `20a63a4d4547cc20b2a154787823125b82f5e385` |
| dotlink main/HEAD | `85ceccc1088e201c98c994a46a68834440eeab32` |
| dotlink local origin/main at handoff | `fb1b7b97891d45e84d2a729f3eeb1a7cfe0eaa94` |
| dotlink AW dependency pin (read Cargo.toml) | `20a63a4d4547cc20b2a154787823125b82f5e385` |
| Frozen release/0.17 checkout | `576d0a1a3fe0a5522a02d51f1d0598c3ddc160c2` — v0.17.9 |

AW has 19 first-parent commits beyond its observed local origin/main at the
implementation tip (18 implementation commits and one earlier documentation
commit). The current documentation commit is additional. Nothing was pushed in
the subsequent implementation or handoff turns. The previous separately
authorized AW push covered through `4ddeed8`. Earlier records describe dotlink
`85ceccc` as published; the current dotlink tracking ref is older. No fresh
network remote query was made in this handoff: do not interpret either local
tracking ref or historical publication as a newly verified remote fact. No
repin, tag, publish, deploy or release is authorized.

Live schema is `LATEST_SCHEMA_VERSION = 60` in `crates/aw-store/src/lib.rs`.
Git driver binding schema 1, anchor schema 2, derive recovery schema 4 with
prior recovery schemas supported. Product version remains 0.15.0. AGENTS.md's
older v33 wording and plan-index older Phase-0 wording are historical; actual
schema and active per-plan TODO govern this effort. No recent schema change.

| DL-200 phase | Current state |
|---|---|
| 0 / 0B | Complete and published. Shared Process/Occupancy and release corrections; real Bubblewrap worker-retirement and Windows-native runtime qualification still deferred. |
| 1 | Complete and published through `7f4724f`: Agent identity/ACL/principals, immutable history/disclosure, logical Sandbox, input plan, provenance and Agent state RPCs. |
| 2 | Complete and published through `e0c6bb3` / v54: one generic Event/Handler owner, same-store delivery, exact source cutover and legacy provenance. Provider audience expansion stays Unknown without a real fence. |
| 3 | **Advanced, underway, NOT complete.** Trusted lower source/checkpoint/Vault owners, source custody and real Git driver, structural mutations, native/Process execution and recovery, explicit host policy configuration and production read/history-only checkpoint surfaces now substantial. Exact live production source-aware Actor/Turn admission remains held. |
| 4 | Formal Jobs/Agent lifecycle, staged input/control, pagination/high-water/ancestor-fence convergence pending; underlying Jobs/Agent runtime exists. |
| 5 | Final atomic typed ExtensionRegistry composition and scoped views/context/state/hooks pending. |
| 6 | Dynamic Process Extensions + TS/JS SDK over the original Process owner pending. |
| 7 | Compatibility contraction, drain/restart, final Rust/Nix/cross-repo qualification and separately authorized publish/repin pending. |

Do not invent a Phase 69 or extra DL-200 phase. Earlier qualitative percentage
estimates are not task-count measurements; do not equate foundation coverage
with production admission or a complete phase.

## 2. Mandatory read order and beginning-to-current provenance

All paths below are relative to AW. Use section-level reads for long files;
never rely on lost conversation context. Read the actual source/tests before
editing an owner.

1. `AGENTS.md`, `.agents/plans/README.md`, the active DL-200 ownership line in
   `.agents/plans/TODO.md` (do not enter reserved UX paths or staging).
2. This file §§1–7. Read §8 for the exact changed slices; Appendix A for
   earlier decisions, exact history and source map.
3. `.agents/plans/dl200-unified-jobs-agent-events-2026-11-20/README.md`.
4. Same plan `SPEC.md` (normative) — especially §0.1–0.3 shared roles, §17.2
   replay/constructor identity, §18 Checkpoints, §25.4 Sandbox, §25.5 Vault,
   §25.6 Views, §25.11 Process, §26 Events, §28–29 public surfaces and
   §30–32 invariants/seal. Select other sections as required by the cut.
5. Same plan `IMPLEMENTATION.md` (phase boundaries and grouped gates), then
   `TODO.md` (live queue). Phase 3 stays unchecked until actual acceptance.
6. `.agents/docs/CURRENT_HANDOFF.md` — exact newest delta and all original
   incremental records. Historical prose remains useful but does not outrank
   live code or the latest verified state.
7. Read historical design originals indexed in the following table and
   Appendix A §4/5/8/10, as needed for the implementation. For cross-repo work
   read dotlink `AGENTS.md`, `CURRENT_HANDOFF.md`, consumer source and pin.
8. Read precise live owner source and tests; check ownership and expected
   parent again. Do not reconstruct/reimplement completed work from a stale
   pending entry in an earlier appendix.

### Beginning-to-current provenance index

The underlying work did not begin in Phase 3. The original AW foundations and
all prior handoffs remain in Git under the following live paths; these are the
detailed records of designs, rejected options, scope, implementation and tests.

| Era | Authoritative/historical reading |
|---|---|
| Original AW foundations, numbered phases 0–68, Four Primitives, Hooks/Trust, Agent/Turn runtime | [October 19 comprehensive handoff](AW-COMPREHENSIVE-HANDOFF-2026-10-19.md), [runtime primitives](../../../docs/RUNTIME-FOUR-PRIMITIVES-AND-SERVICES-2026-10-11.md), [hooks/trust](../../../docs/RUNTIME-HOOKS-TRUST-AND-POLICY-2026-10-11.md), [architecture](../../../docs/ARCHITECTURE.md), [SDK](../../../docs/SDK.md), [state](../../../docs/STATE.md) |
| DL-150 exact remote/tool authority and replay | [dotlink tool port plan](../../../plans/dotlink-tool-port/), [DL-150 reference](../../../plans/dotlink-tool-port/reference/DL150-LIVE-CA89F959-README.md) |
| Nov 9–14 unified Jobs/Agent (Agents folded into Jobs, provenance, control, wake) | [Unified runtime plan](../../../plans/ai-native-unified-jobs-agent-runtime-2026-11-11/), [Nov 14 comprehensive handoff](UNIFIED-JOBS-AGENT-FINAL-HANDOFF-2026-11-14.md), [operations/transcript plan](../../../plans/ai-native-operations-agents-jobs-transcript-2026-11-10/), [Job control/wake plan](../../../plans/ai-native-job-control-wake-2026-11-10/) |
| Nov 15–17 shared Toolset, job output, stop and ACK/EOF | [Nov 15 AW handoff](AW-FULL-COMPREHENSIVE-HANDOFF-2026-11-15.md), [Nov 17 AW/dotlink tools handoff](../../../docs/AW-DOTLINK-TOOLS-FULL-COMPREHENSIVE-HANDOFF-2026-11-17.md), [Job output plan](../../../plans/ai-native-tool-output-grep-2026-11-15/), [Toolset builder plan](../../../plans/ai-native-toolset-builder-2026-11-15/) |
| Nov 18–20 release/0.17 convergence and shared runtime | [Nov 18 handoff](AW-DOTLINK-017-FULL-COMPREHENSIVE-HANDOFF-2026-11-18.md), [Nov 19 handoff](AW-DOTLINK-017-FULL-COMPREHENSIVE-HANDOFF-2026-11-19.md), [Nov 20 cross-repo handoff](../../../docs/AW-DOTLINK-FULL-COMPREHENSIVE-HANDOFF-2026-11-20.md), [shared runtime](../../../plans/017-shared-runtime-convergence-2026-11-18/), [stop provenance](../plans/017-stop-provenance-2026-11-18/), [pre-017 convergence](../../../plans/pre-017-shared-convergence-2026-11-18/) |
| DL-200 R1–R5 design/reviews and explicit decisions | [Nov 20 full handoff](AW-DL200-FULL-COMPREHENSIVE-HANDOFF-2026-11-20.md), [R1–R5 resolved checklist](DL200-R1-R5-RESOLVED-DESIGN-CHECKLIST-2026-11-21.md) |
| R6 seal, shared Process correction, publication and phase-0B | [Nov 21 R6 handoff](../../../docs/AW-DL200-R6-FULL-COMPREHENSIVE-HANDOFF-2026-11-21.md), [Nov 22 R6 handoff](AW-DL200-R6-FULL-COMPREHENSIVE-HANDOFF-2026-11-22.md), [active normative plan](../../../plans/dl200-unified-jobs-agent-events-2026-11-20/) |
| Phase 1 Agent/state/ACL/history foundation | [Nov 23 Phase-1 handoff](AW-DL200-PHASE1-FULL-COMPREHENSIVE-HANDOFF-2026-11-23.md) |
| Phase 2 Events and first Phase-3 DriverKey prerequisite | [Earlier Nov 24 Phase-3 handoff](AW-DL200-PHASE3-FULL-COMPREHENSIVE-HANDOFF-2026-11-24.md) |
| All later Phase-3 cuts through task-only baseline | This document (§6, §7, §10), active TODO and CURRENT_HANDOFF, signed commits |

The older handoffs are deliberately not rewritten as current status. Original
archived pre-rewrite material and its bundle locator remain described in
AGENTS.md / plan index; do not reconstruct deleted massive evidence trees,
invent Phase 69, or pull frozen or separately owned work into this effort.
Additional relevant live docs: DOMAIN-MODEL, DATABASE-ARCHITECTURE,
LOCAL-OWNER, LOCAL-PROTOCOL, TOOLS, CONTEXT-FLOW, CONTEXT-FLOW-IMPLEMENTATION,
CREDENTIAL-PLACEMENT, GIT-WORKFLOW, RESTORED STATE authority plan, and the
rest of the indexed product plans. Scope is the AW/dotlink DL-200 continuation,
not a claim of completion of every unrelated AW initiative.

The November 25 morning/early comprehensive handoff is preserved at
[its original path](AW-DL200-PHASE3-FULL-COMPREHENSIVE-HANDOFF-2026-11-25.md)
and reproduced in full in Appendix A below. The ten subsequent implementation
cuts are enumerated with exact commits, paths, decisions, checks and remaining
limitations in §8. The original numbered AW phases and DL-150, Nov 14 unified
Jobs/Agents, Nov 17 Toolset, release/0.17 and R1–R6 review decisions all remain
in their original designs. Do not overwrite them with today's implementation.

## 3. Initial design and current architecture — mental model and owner map

The original product model remains one `aw`, one Agent/TurnMachine/
ToolRegistry/ToolPolicy and immutable TurnJournal, Runtime/Actor/Message/
Envelope primitives, Next/Defer hooks, Domain → Workspace → Session. The
unified Jobs/Agents design folds Agents into Jobs exposure/namespace, not into
finite execution semantics. One original authority and persistence owner per
truth; R6 internal roles are descriptive reusable primitives, not a class
hierarchy, manager-of-managers, second runtime or second ledger. Store-local
positions belong to the exact StoreScope and restore generation; no global
clock. Preserve original attribution, access generation, writer epochs,
ToolBinding, execution site, source and effect boundaries. No grants derived
from an immutable history prefix, ACL alone, cached policy, restored queue,
registry descriptor, local pin or metadata. Original detailed architecture and
rejected alternatives are in Appendix A and sealed SPEC.

| Layer / actual owner paths | Current implementation and boundary |
|---|---|
| `crates/aw-agent-core/src/{source_driver,sandbox_driver,registry,vault_provider}.rs` | Stable DriverKey, independent binding/anchor/recovery schemas, Prepared/ExternalEvidence, typed staged leaves. SourceDriver handles now retain exact registry ownership (including clones), reject foreign handle; durable descriptor compatibility remains independent of live owner. No dynamic removal/replacement before complete retained/unresolved/live dependency proof. |
| `crates/aw-store/src/{agent_owner,agent_host,history_owner,actor_queue,agent_input_plan}.rs`, principal/group and Events/Handlers owners | Authority envelope, ACL, immutable history and disclosure, encrypted input plan, generic EventScan/Event delivery; original Agent/Actor/journal/context/queue gates still required for source-bearing execution. No new admission abstraction. |
| `crates/aw-store/src/{sandbox_owner,source_compatibility}.rs`, `sandbox_owner/{source_bindings,grants,effects}.rs` and submodules | Logical Sandbox, exact named bindings and versioned schema compatibility, independent SandboxGrant, direct effect claims, original journal-linked ToolStarted/Finished and worker settlement. Agent association immutable. Source-bearing admission held; no ambient fallback. |
| `construction_receipt.rs`, `source_barrier.rs`, `coordination.rs` under Store | Prepared-before-effect, exact complete source sets, Project origin (v60), original immutable recovery/receipt and layout reservation. Standalone baseline/derive/attach/release/replacement in unused isolated named layouts, exact partial replacement continuation; unknown/unmarked/changed data protected. |
| `checkpoint_owner.rs`, `checkpoint_owner/{capture,restore,retirement}.rs` under Store | Immutable history anchor and SourceSet, history/empty Auto construction, exact capture/restore/retirement, versioned baseline, encrypted task and initial ACL, original stable replay. `CheckpointCreateScope` preserves literal requested ref through replay; resolves `.` only for fresh admission. |
| `crates/aw-git/src/source_driver.rs`, `source_driver/{tree,restore}.rs`, `source_driver/restore/replacement.rs` | Actual exact Git capture, private synthetic commit/index, isolated marked restore, original retention, partial recovery v4; previous compatible recovery retained. No destructive repair of ambiguous/unmarked state. |
| `crates/aw-host/src/{source_checkpoint,source_git,source_approval,source_filesystem,source_authority,source_process,checkpoint_baseline}.rs` and source checkpoint submodules | Explicit live approval, exact registered Git resolver, complete source/layout/administration checks, durable private artifacts, native read/write and original Process/Vault finite/interactive projection. `provision_configured_approval` consumes explicit private configuration and returns fresh revocable owner, not a grant. EmptyCheckpointRestore composes exact original restore into independently selected private empty baseline; no Agent activation. GitSourceFence/GitRestoreFence still require actual independent host authority through effect/commit. |
| `crates/aw-tools-fs-unix/src/scoped_fs.rs` and `scoped_fs/{capability,port}.rs`, `port/lifecycle.rs`; Windows counterpart; adapter `native_filesystem.rs`, `private_artifacts.rs` | Original descriptor-backed native filesystem and exact artifact recovery. Source-only opt-in single-link policy rejects observed hardlink aliases at content/metadata/publication/lifecycle boundaries; normal capabilities unchanged. Strict Windows source capability unavailable. Physical aliases/external writers still independent host problem. |
| `crates/aw-process`, `aw-tools-adapter/src/{process,local_tools}.rs` and shell/Job owners | One shared Process lifetime, spawn lane, cancellation/deadline, factual Occupancy and stop/output. BestAvailable/ClosedDescendants intersection; strict unsupported Unix refuses before spawn. Trusted shell minimum covers local native direct/finite/Graph launches; startup setting `AW_LOCAL_SHELL_CONTAINMENT` exact once, default legacy. Not general Process, terminal, MCP, extension, remote or independent source route. Windows Job runtime unqualified. |
| `crates/aw-store/src/{vault_grants,vault_signing,secret_store}.rs` | Agent-owned grant evidence, live broker signing and reserved derived Process projection. Explicit configured provider opens existing encrypted keys, no silent key/backend creation; fresh live authority, explicit attach, revoke decision (host-managed keys retained), detection of changed key under same opaque ref. Production activation and other projections pending. |
| `src/sessions.rs`, `src/main_full.rs`, `src/team.rs` | `open_sqlite_owner` installs the actual registered Git driver before durable owner activation (`AW_GIT`/`AW_DEFAULT_GIT`, no implicit PATH), missing driver degraded. Resource CLI still occupied. Main root/schedule/web composition carries trusted shell containment. |
| `src/headless.rs`, `src/main_full.rs`, `src/agent_lifecycle.rs` | Original authenticated stdio ports now expose actual redacted Sandbox summaries, checkpoint list/get, explicitly enabled history/empty Auto create and explicitly approved empty-baseline restore. Reuse Store and original request gates. No protected locator disclosure, no restore task activation or general captured-source restore. Source-aware Actor admission still held. |

Schema lineage retained: v38 Agent/ACL, v39 principal/groups, v40 History/
Disclosure, v41 Sandbox, v42–43 input/replay, v44–54 generic Events/Handlers
and cutover, v55 bindings, v56 Checkpoint/SourceSet, v57 construction custody,
v58 SandboxGrant, v59 VaultGrant, v60 Project construction origin. No new
schema since v60. Preserve v36 compatibility until Phase 7 drain/restart.

## 4. Most recent ten cuts — what's actually available now

The complete record and actual commands/results are in §8, not just this table.
Do not repeat these cuts merely because an old handoff calls them pending.

| Commit | Implemented behavior |
|---|---|
| `def7bba` | Trusted local shell containment propagates through actual direct, finite and Graph launches via shared PreparedPipeLaunch; strict no-launch before unsupported spawn. |
| `e2f3e66` | Real Git SourceDriver installed before production SQLite owner compatibility validation; exact typed handle, missing provider degradation without repo probing. |
| `80f1ca0` | Persistent signing Vault configuration loads existing private encrypted keys, validates exact configured target and scope, fresh live authority; explicit grant attach only. |
| `9566d10` | Registry-bound SourceDriver handle ownership, complete Git materialization/artifact-state preflight before any namespace, original recovery pins reused. |
| `9121572` | Trusted startup `AW_LOCAL_SHELL_CONTAINMENT` captured once for root/schedule and minimal shell consumers; exact accepted spellings, invalid fails closed. |
| `3d2fd31` | Source-aware single-link native filesystem capability; actual content, metadata, staged/recursive operations and Git/non-Git source paths share checks. |
| `44d92bc` | Explicit owner-private v1 `git-native.json` policy loader; exact Store generation/manager/Agent/Sandbox/root pins; new live owner, separate grant CAS; not automatic product admission. |
| `1518684` | `sandbox_get` real summaries, `sandbox_sources_list`, checkpoint list/get via authenticated current Store owner; bounded redaction, no provider/anchor locators. |
| `077ac07` | `--agent-checkpoint-create`: literal-ref replay-first history and empty-Auto checkpoint constructor, explicit capability, no required-source fallback. |
| `ffa8fc9` | `--agent-checkpoint-restore-root`: reusable existing-private-empty-layout task-less checkpoint restore and replay-first original Agent/Sandbox constructor. |

### Current host contracts and deliberate limitations

- `AW_LOCAL_SHELL_CONTAINMENT`: unset/`best-available`, or `closed-descendants`;
  invalid/empty/nonUnicode fail before launch setup. It only sets the minimum
  on native local shells, including actual direct/finite/Graph shell paths.
  Strict Unix Direct refuses; do not imply physical isolation on Linux.
- Configured signing Vault uses private `signing.json` and existing keys;
  distinct entries/key refs and exact actor/manager/Agent; no implicit grant
  or dynamic provision in configured mode. Live revoke retains externally
  managed key; durable withdrawal is explicit host config update/restart.
  Provider identity and decision not synonymous with source authority.
- Explicit `GitNativeSourceResolver::provision_configured_approval(manager,
  root)` uses `root/git-native.json`, same private artifact root, bounded v1
  schema and exact Store generation/canonical directory, current manager,
  Agent/Sandbox/rev, policy and complete named roots, physical identity/
  binding rev/access. It does not discover repositories or publish grants.
  Fresh authority per load; revoke old owner before reconfiguration. Editing
  config file does not revoke a live guard. Independently protect paths and
  external writers/aliases through actual operation/commit.
- Stdio metadata methods use current Agent view/Project checks. No raw paths,
  source_ref, anchor payload, provider/extension identity or layout digest;
  extension kinds generic. List limits/cursors and response bounds retained.
  No automatic independent protected-metadata disclosure.
- `checkpoint_create` requires `--agent-checkpoint-create` with explicit
  local exact durable `--agent-actor-owner`/`--agent-stdio` (tools off).
  `ref` defaults to `.`, `sources` defaults to `auto`, `none` is history-only;
  Auto only when no required sources; selected/captured sources held. Replay
  fingerprint includes literal ref and semantics. Host ID namespace
  `rpc:stdio:checkpoint:{id}`. Dispatch after ordinary duplicate-ID/budget
  checks; queues behind active RPC. Does not make Agent rev advance.
- `checkpoint_restore` requires explicit trusted
  `--agent-checkpoint-restore-root <absolute-canonical-private-empty-dir>`
  in same local owner mode. Same source/destination Project only; task-less
  live history-only/empty-Auto, private default or original authorized ACL.
  Exact replay before destination probe, even after original checkpoint
  retirement or layout disappearance; new local history root over retained
  immutable history base, not same node ID. Namespace
  `rpc:stdio:checkpoint-restore:{id}`. Original Store fresh layout/CAS/
  history/Project checks; no creation/deletion/materialization of directories,
  no automatic activation or queue. Caller must exclude physical aliases,
  other layouts and external writers; no complete ancestor/mount proof.
  Fresh restore with captured sources or task refused. `checkpoint_delete`
  host RPC unavailable; lower logical retirement and retained-anchor cleanup
  owners remain implemented. Sandbox source mutations/creation remain held
  on public stdio except already implemented close/read surface.

## 5. Next work, in priority order — do not mistake a partial path for closure

**Priority 1: exact live source-aware Actor/Turn admission through original
owners.** At handoff the following paths are still dirty with concurrent work:

```text
crates/aw-agent-core/src/agent.rs
crates/aw-agent-core/src/journal.rs
crates/aw-store/src/journal.rs
src/resources_cli.rs
```

Do not edit, stage, reset, or absorb these paths. Revalidate actual ownership
first; earlier other concurrent work also included TUI/Workspace, networking,
child Actors, etc. If the three journal paths are available, read original
Agent/Actor/TurnJournal/context/queue lifecycle and exact live approved native
host composition; coordinate the original journal changes. Trace real
production caller -> current independently approved policy -> actual pinned
layout/registered definition -> original ToolBinding/actor/site/writer/source
admission -> original journal/queue/Turn -> effect/settlement/recovery. Keep
actual independent policy guard through the authority-bearing boundary. No
promotion of the gate from registry install, configured router, observation,
persisted grant, cached preflight or successful metadata read. Qualify the real
approved native Actor end-to-end, including restart/authority withdrawal, then
promote only the supported route. Unknown effects retain custody; no blind
retry or second journal. Do not enable unsupported Graph/Job/Process/control
paths. No speculative wrapper to avoid conflicting original owner.

If unavailable, take ONE independent real consumer/owner slice, not further
subdivision of already qualified structural primitives. Ordered remaining
work is dependency-sensitive; the exact next cut must follow live source and
ownership, not this table blindly:

| Remaining boundary | Closure still required |
|---|---|
| Production independent host policy and physical authority | Actual trusted native source approval selection/activation through product owner; independently protected layouts and artifact/config state, real revocation and host/provider fences through publication. Configured Git and signing provisioning are already done; don't add another configuration wrapper. Existing `GitSourceFence`/`GitRestoreFence` generic fence is not actual production physical proof. Resource CLI Store startup helper when owner available. |
| Actual Process/Job containment and dispatch | Complete source-aware finite/interactive/Graph/extension Process authority through original Process and Job owners; actual independent per-source physical policy. Strict local shell minimum and startup consumer done; unsupported Linux ClosedDescendants must remain refused; Windows native qualification deferred. Do not thaw frozen mount/config-v13/release work. |
| Vault provider/broker | Actual configured signing-provider activation in product owner without implicit grant; remaining scoped broker/socket/ephemeral-file/other env projection with provider-held current proof through use. Existing signing, proof env, finite/interactive settlement and persistent configuration must be reused. |
| Checkpoint host surface | Logical retirement/delete RPC under explicit host capability/current manage (or authorized retention admin), original receipt/retention owners, replay-first; real independently fenced retained-source cleanup. Task-bearing restore and captured-source capture/restore only through original encrypted task/Prepared and driver fences + actual activation. Empty-baseline task-less and history/empty Auto create are already landed. |
| Sandbox host surface | Original construction/derive/attach/replace/release/close owners, replay-first and current independent materialization authority. Do not introduce another constructor or caller-supplied paths. Bound-Agent structural mutations require actual quiescent Actor integration; whole-root, unversioned, mixed/ephemeral/different backing baselines still need explicit policy/custody. No Agent-to-Sandbox rebinding. |
| Protected metadata and Views | Current metadata-read disclosure independently authorized per source/ref/anchor and live dependency; expose only approved projection. Existing redacted read/list is implemented, not authorization to show locators. Remaining Vault and Sandbox metadata/mutation RPCs and extension views. |
| Broader Run-hazard/recovery | Original interrupted Tool/Run owner and independently acquired physical/provider proof. Exact marked Git partial/scratch and native artifact reconciliation exist; ambiguous/unmarked/modified effects remain Unknown. No new cleanup ledger, blind retry, deletion of foreign artifacts or invented terminal proof. |
| Registry closure | Durable compatibility/retention/receipt/owner enumeration before removing/replacing definitions; compose typed leaves into final registry in Phase 5, not parallel catalog. |
| Phase 3 acceptance | Grouped actual production admission, provisioning, containment, recovery and public surfaces qualification; phase stays unchecked until real acceptance. |
| Phases 4–7 | Complete exact unified Jobs high-water/cursor/tree/ancestor/control/wait/revision semantics; scoped views/context/state/hooks + one atomic ExtensionRegistry; dynamic Process Extensions and TS/JS SDK; compatibility contraction only after drain/restart and real Rust/Nix/AW/dotlink qualification. Separate explicit publication authorization. |

## 6. Validation truth and blockers

Every recent checkpoint has its actual targeted gates and limitations in §8.
The handoff turn verifies the commit chain and signing identity and document
integrity, not a new product qualification run. Existing owner tests remain
the original acceptance; do not count repeated fixture reruns as new features.

- L5 installed Rust 1.95.0; prior required/pinned Nix Rust 1.98.1 qualification
  not repeated (previous Nix environment/archive/CA problem recorded earlier).
  Existing minimal/durable dead-code warnings, prior five legacy Store
  failures in earlier combined 239/244 run remain historical known blockers
  until a real corrected run proves otherwise. Do not claim full workspace
  test pass from focused checks.
- Current `ffa8fc9` real metadata/create/restore integration 1/1, original
  restore-owner 1/1, headless 8/8, strict Host/full-product all-target/all-feature
  Clippy, durable-only lib/minimal all-target check, actual full binary build
  and CLI opt-in parse smoke passed. CLI smoke did not activate a live provider
  Session. Source-bearing checkpoint full capture not requalified at this cut;
  original lower restore test includes captured-source/recovery. Earlier
  incorrect assertion about local restored head fixed to retained history
  semantics. No hidden background implementation.
- Previous native source cut Unix filesystem 42/42, real Git source Process/
  native 2/2 and non-Git native 1/1. Source strict mode rejects observed file
  aliases; no racing external/mount exclusion proof. Windows strict filesystem
  route fails closed. Process strict native Linux actual closed containment
  unimplemented; Windows suspended Job runtime qualification and real
  Bubblewrap worker-retirement remain deferred; frozen physical Sandbox.
- Concurrent journal and resource CLI owners block priority integration.
  Shared validation builds may include concurrent dependencies; each signed
  tree contains only owned changes. Check actual scoped owners again before
  assuming the same paths are free. No A1, new worktree or reserved UX work.
- Remote AW last verified `4ddeed8`; no new network remote verification;
  dotlink local tracking discrepancy above. No push or repin authorization.

## 7. Durable working instructions and safe hand-back

- Use **dotlink---l5 only** for source authoring. AW
  `/home/pvl/spaces/abird/src/aw`, dotlink `/home/pvl/spaces/abird/src/dotlink`,
  read-only release `/home/pvl/spaces/abird/src/dotlink-017-mounts`. No A1 or
  new worktree. Never list/read/inspect/write/stage/reset/stash/commit
  `.agents/plans/ux/**` or its staging. Keep concurrent paths opaque.
- Limit each implementation turn to approximately 30 minutes, checkpoint at
  the next coherent tested point and pause. Elegant, simple, clear, intuitive
  Rust library design, composable and reusable primitives for future models/
  hosts. Static/zero-cost abstractions where natural; favor easy performance
  wins, avoid convoluted maintenance and target real hot paths. Retain useful
  alternate primitives rather than deleting reusable work gratuitously.
  No overengineered test granularity/evidence pinning, repeated fixtures or
  test-only ledgers. One grouped real failure-boundary check per affected
  owner and relevant strict Clippy/check/fmt/diff; cross-repo gate when actually
  crossing repos. Full/minimal/stateless, no_std/alloc boundaries preserved.
- One original truth per resource; stable DriverKey schemas; Prepared before
  effects; immutable original replay; no blind retry, no ambient fallback;
  actual independent live authority through operation/publication; exact full
  source set and original ToolStarted/Finished custody; real stop evidence,
  Unknown distinct from absent/terminal; no credentials, secrets or runtime
  state in docs/git. StoreScope/writer/site/Actor/ToolBinding/current ACL
  boundaries remain intact. Do not thaw mount/config-v13/release/0.17 without
  explicit promotion. No push/tag/release/publish/deploy without separate
  authorization. Keep XDG paths and original feature boundaries.
- Discover L5 tools by exact normalized `mcp__dotlink___l5__` prefix if needed.
  Use `bash({dir: ..., command: ..., background:true, timeout_secs:...})` for
  long local commands, then `job_get` with bounded wait/tail; `job_output`
  for actual needed result; `job_ack` only own completed jobs. Do not rerun
  commands that returned a durable job handle. If interrupted, first verify
  HEAD/main, exact own path status and original job outputs; never cancel or
  ack other agents' jobs or overwrite work. Keep user updated and pause at
  next coherent result. On L5 `export AW_GIT="$(command -v git)" AW_BASH="$(command -v bash)"`
  for actual NixOS Git/shell tests; offline locked cargo builds; earlier
  cached CARGO_HOME `/tmp/home/.cargo`. Respect actual installed environment.
- Check expected parent and scoped worktree/index before writing and again
  before commit. Update `CURRENT_HANDOFF.md` and active DL-200 `TODO.md`
  factually. Validate exact own tree with private `GIT_INDEX_FILE`; inspect
  exact path-scoped diff/stat, no unrelated staging inspection. One terse
  signed commit only owned paths; verify parent/tree/signature and own
  cleanliness. Prior successful private-index expected-parent CAS and normal
  `git commit --only -S` workflows are recorded in Appendix A and Git history.
  Prefer normal signed path-scoped commit where practical; new files may
  need intent-to-add only for owned paths. Stop/coordinate if owner/HEAD
  changed or operation denied, never bypass refusal. No destructive reset.
  Do not create a second commit merely to insert first commit's own hash.
- Expected signature: `pvl@prasannavl.com`, ED25519
  `SHA256:4aB+NvRb1shCx4xjtZDr2Y7FzfHGph80eFtpF+pHuCI`. L5 default allowed
  signers may be absent; verify using temporary allowed-signers file with
  configured public `user.signingkey`, compare fingerprint with `ssh-keygen
  -lf -`, `git -c gpg.ssh.allowedSignersFile=<temp> verify-commit <sha>`;
  remove temp file. Never include private signing material.

### Exact local-only first-parent chronology at this implementation tip

| Commit | Subject |
|---|---|
| `a446b8632487620e8291db64f115c12fa10c40ba` | Own standalone Sandbox construction in Project-scoped receipts |
| `950965b98b9f24b0c9f5f7af078f507f62c5d1d0` | Derive isolated Sandboxes through original source custody |
| `17fdc07e16efc65040a219b00245e06a9f793646` | Release managed Sandbox sources through original materialization custody |
| `04d058de343f96e12e79a543195ddbb35d245215` | Attach versioned Sandbox sources with exact materialization provenance |
| `3181bd01163f0b2be4da7bbdc15bf6e77449c242` | Replace managed Sandbox sources through one Prepared materialization |
| `2541805a68b1e9e87340da1713f7f461b912a7cf` | Reserve empty Sandbox layouts through first-source attachment |
| `f3a7535262d588e08a8d058201467fcd3decf0e7` | Reconcile exact partial Sandbox replacements through original custody |
| `2b4fac33d8345f284ecfd3e0585f332c72037dc6` | Enforce trusted minimum Process containment before launch |
| `cf0b131e3f6e7beb681060f4cbdaf430ff0df2b1` | Refresh comprehensive DL-200 Phase 3 continuation handoff |
| `def7bba2549567dce1c06877fd1d59857f7ea213` | Enforce trusted containment for local shell Jobs |
| `e2f3e667fd7438bb317f0fccb19e8e0dfcf48288` | Install Git SourceDriver at production Store startup |
| `80f1ca09ae6129266410c099d103be94794c54f1` | Load persistent signing Vault provider configuration |
| `9566d10ef3578b0834d30d74dfc8a944fe9f60b3` | Bind SourceDriver handles and preflight complete Git artifact state |
| `9121572780b24e3c4fd382016e6914d818b5d183` | Configure trusted native shell containment at startup |
| `3d2fd314cbaf8cccb6bdd0c69ab7d39cd6c9b559` | Enforce single-link file policy for source-native capabilities |
| `44d92bc0cfe0eff269942e49c8b9832dbb76aa62` | Provision Git native source approval from trusted host configuration |
| `1518684de8c74fe9c5df1f65765b9bbc71a921ec` | Expose redacted source and checkpoint metadata through authenticated stdio |
| `077ac07803d9fa19db9743393cc4e68f2a6f4676` | Expose replay-safe history checkpoint creation through trusted stdio |
| `ffa8fc940fd82468925be3505adf7aa6082399b4` | Expose replay-safe empty-baseline checkpoint restore through trusted stdio |

## 8. Complete ten-checkpoint subsequent implementation ledger

Each section is anchored to the exact signed commit and original incremental
record. These records are copied in chronological order from the unchanged
CURRENT_HANDOFF delta blocks. The subsequent sections and §5 supersede prior
next-action wording. They retain actual tests, decisions, limitations and
implementation owner context; no claims are reconstructed from an unavailable
conversation. For earlier implementation and design, see Appendix A and the
original indexed plans. The Git commit is the exact code source.

### `def7bba` — Enforce trusted containment for local shell Jobs

Commit: `def7bba2549567dce1c06877fd1d59857f7ea213`
Parent: `cf0b131e3f6e7beb681060f4cbdaf430ff0df2b1`
Paths in the signed cut:

- `.agents/docs/CURRENT_HANDOFF.md`
- `.agents/plans/dl200-unified-jobs-agent-events-2026-11-20/TODO.md`
- `crates/aw-tools-adapter/src/job_host.rs`
- `crates/aw-tools-adapter/src/job_tools.rs`
- `crates/aw-tools-adapter/src/lib.rs`
- `crates/aw-tools-adapter/src/process.rs`
- `crates/aw-tools-adapter/src/shell.rs`
- `src/main_full.rs`
- `src/main_minimal.rs`
- `src/web.rs`
- `src/web/agent_view_tests.rs`

**Original incremental record (verbatim; its next-action statements are historical):**

## Previous local implementation delta — 2026-11-25: trusted local shell containment

This checkpoint follows the signed comprehensive documentation parent
`cf0b131e3f6e7beb681060f4cbdaf430ff0df2b1` (implementation predecessor
`2b4fac33d8345f284ecfd3e0585f332c72037dc6`). Phase 3 remains underway. The
original Agent/Turn journal paths (`aw-agent-core/src/agent.rs`,
`aw-agent-core/src/journal.rs`, `aw-store/src/journal.rs`) remain concurrently
occupied; source-bearing production admission stays held. The dated comprehensive
handoff remains the historical design and implementation index, with this live
delta superseding its local checkpoint position.

- The existing trusted local `LocalToolOptions` supplies a typed
  `local_process_containment` minimum for the configured native shell only.
  Both Bash and PowerShell construction feed that minimum into the original
  shared shell registry. Default/CLI behavior stays `BestAvailable`; there is
  no new CLI/model selector, delegated authority, or filesystem isolation claim.
- `PipeSpec::prepare` validates host input and produces the same owned
  `PreparedPipeLaunch` as the existing driver path. The prepared Job-output
  launch shares the original spawn-control/custody and Process owner with
  ordinary prepared launch. Both local direct execution and the original
  finite Job/Graph ShellNode consume that capability. The source-fenced launch
  and its original independent authority/Prepared custody are unchanged.
- Exact shell runtime bindings include the stronger minimum without changing
  historical `BestAvailable` identities; subsequent weakening cannot satisfy a
  sealed strict plan. The original `JobHost` settles typed `NotStarted` versus
  `Unknown`, without inventing Process terminals. Foreground known no-launch
  failures project their actual retained diagnostic instead of an exit label.
  Strict closed-descendant containment refuses current Unix DirectScope before
  spawn; the Windows native Job path remains unqualified on this host.
- One grouped regression exercises standalone direct, foreground/background
  finite and multi-node Graph shell dispatch through the configured runtime:
  no markers, no fabricated ProcessTerminal, finished empty output streams,
  factual retained denial, exact strict runtime bindings. Existing default
  behavior and monotonic binding tests remain covered. The shell fixture now
  retains the actual configured JobRuntime instead of constructing a duplicate.

Validation on L5: grouped regression **1/1**, complete adapter all-feature
library suite **259/259**, strict adapter all-target/all-feature Clippy, original
source Process host regressions **2/2** with `git-source-effects`, full and
minimal `aw-cli` all-target checks, scoped Rust formatting and owned-path diff
checks passed. Minimal retains two existing dead-code warnings. The pinned
1.98.1 Nix shell could not evaluate offline (missing flake input/SSL CA setup);
validation used the existing installed/cached Rust 1.95.0 toolchain. Literal-only
minimal CLI and web-test changes preserve their pre-existing formatting. Builds
ran in the shared live checkout including concurrently owned dependencies; the
signed checkpoint tree is constructed from the exact expected parent plus only
these owned paths. Broad Store/workspace runtime and Windows/Bubblewrap native
qualification were not rerun. No schema changes (Store v60, Git recovery v4),
release/mount changes, UX changes, or publication.

Next: exact live source-aware Actor/Turn admission across the original Agent,
Actor, TurnJournal, context and queue owners once ownership is available;
otherwise continue one independent production physical authority/provisioning or
containment consumer. Do not repeat the completed structural mutations or enable
unsupported routes.


### `e2f3e66` — Install Git SourceDriver at production Store startup

Commit: `e2f3e667fd7438bb317f0fccb19e8e0dfcf48288`
Parent: `def7bba2549567dce1c06877fd1d59857f7ea213`
Paths in the signed cut:

- `.agents/docs/CURRENT_HANDOFF.md`
- `.agents/plans/dl200-unified-jobs-agent-events-2026-11-20/TODO.md`
- `crates/aw-agent-core/src/source_driver.rs`
- `crates/aw-store/src/sandbox_owner.rs`
- `src/main_full.rs`
- `src/sessions.rs`
- `src/team.rs`

**Original incremental record (verbatim; its next-action statements are historical):**

## Previous local implementation delta — 2026-11-25: install production Git SourceDriver at owner open

Parent: `def7bba2549567dce1c06877fd1d59857f7ea213` (trusted local shell
containment). Verified the previous signed checkpoint and clean owned paths.
The interrupted provisioning turn had made no source changes. The original
Agent/Turn journal paths and `src/resources_cli.rs` remain concurrently owned;
this cut does not modify them or enable source-bearing Agent admission.

- `sessions::open_sqlite_owner` registers the real built-in Git driver in the
  existing SourceDriver leaf before the exclusive Store's compatibility pass.
  Workspace-enabled builds use the trusted `AW_GIT` / build-time
  `AW_DEFAULT_GIT` executable selection, never ambient PATH lookup. Missing
  selection means an empty registry and ordinary degraded diagnostics; an
  explicitly selected invalid executable errors before opening the Store.
  No Git invocation, source discovery, layout approval, grant or activation
  occurs at startup. No new registry, configuration schema or execution path.
- Eager/lazy main product owner open, OAuth, scheduled execution and settlement,
  and the existing realm-checked team owner open share this composition.
  `SessionStore::open_with_sources` remains the original reusable Store entry.
  Durable-only and minimal/stateless feature boundaries stay independent of
  Git source effects. Trusted-local direct mode remains unchanged.
- `SourceDriverRegistryReader::handle<T>` and `SessionStore::source_driver_handle`
  resolve a current native definition from the actual installed leaf by stable
  key and concrete type. They reuse existing schema/registration identity and
  `get`, not a parallel catalog or a source authorization token.
- One real Git + SQLite restart regression exercises invalid configured path
  refusal, source-free creation, live Sandbox source metadata, unavailable
  driver degradation, compatible reinstallation even while the checkout is
  absent, type mismatch refusal, held source-bearing construction and ordinary
  source-free activation. Startup schema compatibility remains distinct from
  physical identity, live policy and external-effect authority.

Validation on L5 (installed Rust 1.95.0, not the unavailable pinned Nix
1.98.1 environment): product startup regression **1/1**, typed registry **1/1**,
existing durable SourceBinding migration/restart **1/1**, strict AgentCore/Store
all-target/all-feature Clippy, full product all-target/all-feature check,
durable-only library and minimal all-target checks, scoped fmt/diff all passed.
Durable-only has one existing dead-code warning; minimal has two. Builds include
concurrently owned dependencies in the shared checkout; the signed tree contains
only exact owned changes. Broad unchanged suites and platform-native
qualification not rerun. Store v60, Git recovery v4; no publication.

Next: coordinate the resource CLI owner to adopt the same startup composition;
original live source-aware Actor/Turn admission remains the priority when the
journal owners become available. Otherwise select an independent actual physical
authority/provisioning consumer. Installed Git is not authority to inspect an
arbitrary persisted source or automatically recover an external effect.


### `80f1ca0` — Load persistent signing Vault provider configuration

Commit: `80f1ca09ae6129266410c099d103be94794c54f1`
Parent: `e2f3e667fd7438bb317f0fccb19e8e0dfcf48288`
Paths in the signed cut:

- `.agents/docs/CURRENT_HANDOFF.md`
- `.agents/plans/dl200-unified-jobs-agent-events-2026-11-20/TODO.md`
- `crates/aw-store/src/secret_store.rs`
- `crates/aw-store/src/vault_signing.rs`

**Original incremental record (verbatim; its next-action statements are historical):**

## Previous local implementation delta — 2026-11-25: persistent signing Vault provisioning

Parent: `e2f3e667fd7438bb317f0fccb19e8e0dfcf48288` (production Git SourceDriver
owner-open registration). Parent signature and clean owned paths verified.
The original Agent/Turn journal owners and resource CLI remain occupied; this
cut consumes the existing VaultProvider, VaultGrant and Process projection
primitives independently without promoting source-bearing admission.

- `LocalSecretStore::open_existing` is a reusable no-initialization open of an
  existing private encrypted backend. Missing directories/master never cause
  creation or replacement. Normal `open` retains its existing initialization
  contract; both paths share the same cipher construction.
- `SigningVaultProvider::open_configured(store, root)` explicitly loads an
  existing owner-private `root/signing.json` and dedicated encrypted backend.
  Requires an exclusive durable Store owner, canonical private provider root
  separate from the Store's canonical directory, bounded v1 config (1 MiB,
  1024 entries), distinct entry IDs/key refs, and exact registered subjects,
  scopes, supported projections and valid signing keys. No partial provider is
  returned on failure. The host registers the result in the existing
  `VaultProviderRegistry`; no implicit discovery, Agent grant, secret copy or
  new database. No provider config or raw key bytes belong in Agent state.
- Host configuration shape: `version: 1`, `provider: DriverKey`, `entries`;
  each entry contains `entry`, `key_ref` (existing opaque SecretStore version),
  `agent_ref`, `name`, `projection` (broker/env), `scope`, `actor`, `manager`.
  `provider` uses the existing DriverKey JSON representation. The config owner
  provisions the dedicated key via the existing SecretStore before activation.
  The provider root and its ancestors must be independently protected from
  Agent access and other writers; the lexical Store-root check is not physical
  mount/alias containment. No automatic product/CLI activation or file watcher.
- Configured mode retains external key-version custody; dynamic `provision`
  is refused, live `revoke` removes the decision without deleting configured
  key material. Withdraw live authority before changing persistent config;
  durable withdrawal requires the host to remove the entry from config as
  well. Explicit reactivation mints fresh provider authority; old Agent grants
  remain stale until current manager explicitly attaches again. There is no
  automatic config reload or regrant. This is not retroactive erasure of
  already materialized Process proofs.
- Both managed and configured signing use the same entry policy construction,
  provider-held live guard and key retrieval. In-memory key digest rejects
  delete/reuse of a key ref with changed bytes at attachment and actual
  broker/Process proof generation. No digest persisted or publicly projected.
  Rotation/revocation stays with the original provider owner.

Validation on L5, installed Rust 1.95.0: signing Vault **2/2** (new real
configured backend/restart plus existing managed-provider regression),
SecretStore **6/6**, original source Process host **2/2**, strict Store/Host
all-target/all-feature Clippy, full product all-target/all-feature check,
scoped fmt/diff passed. No pinned Nix 1.98.1 or Windows/Bubblewrap qualification
claimed; unchanged broad suites not rerun. Shared checkout builds include
concurrent dependency changes; commit tree includes exact owned paths only.
Store v60, Git recovery v4; no publication.

Next: exact live source-aware Actor/Turn admission when original journal
ownership is available. Resource CLI still needs startup composition with its
owner. Otherwise choose one actual independent physical-authority/provisioning
or containment consumer; do not treat configured provider or installed driver
as source execution authority. Remaining Vault projections/host integration
and public surface remain held pending actual authority.


### `9566d10` — Bind SourceDriver handles and preflight complete Git artifact state

Commit: `9566d10ef3578b0834d30d74dfc8a944fe9f60b3`
Parent: `80f1ca09ae6129266410c099d103be94794c54f1`
Paths in the signed cut:

- `.agents/docs/CURRENT_HANDOFF.md`
- `.agents/plans/dl200-unified-jobs-agent-events-2026-11-20/TODO.md`
- `crates/aw-agent-core/src/source_driver.rs`
- `crates/aw-host/src/source_git.rs`
- `crates/aw-host/src/source_process.rs`
- `crates/aw-tools-adapter/src/native_filesystem.rs`
- `crates/aw-tools-adapter/src/private_artifacts.rs`
- `src/sessions.rs`

**Original incremental record (verbatim; its next-action statements are historical):**

## Previous local implementation delta — 2026-11-25: exact SourceDriver ownership and complete artifact-state preflight

Parent: `80f1ca09ae6129266410c099d103be94794c54f1` (persistent signing Vault
provisioning). Parent signature and clean owned paths verified. The original
Agent/Turn journal owners and resource CLI remain concurrently occupied;
source-bearing admission remains held.

- `SourceDriverHandle<T>` now binds the exact live registry owner, matching
  the existing SandboxDriver and VaultProvider handle semantics. A single
  process-local Arc identity is shared across registry clones/readers/handles;
  equality and typed retrieval reject a foreign registry even when stable
  key, schemas, concrete type and registration revision all match. Durable
  `DriverKey`/schema pins and restart compatibility are unchanged. Consumers
  resolve a fresh typed handle from the current Store after registry restart.
  No persisted registry identity, additional lookup owner or authority grant.
- `validate_source_artifact_state` is the shared read-only preflight for
  existing owner-private canonical state, disjoint protected directories and
  observed exact directory aliases. Existing single-root namespace open/reopen
  uses it; Git provision/recovery validates the complete approved checkout,
  Git directory and common-directory set before opening any namespace.
  The existing Git layout exclusions also reject duplicate physical checkout
  identities. Verify each actual Git materialization against its independently
  supplied location before preflight; reuse the verified repositories in
  recovery's actual layout pin rather than repeating Git discovery. The
  original recovery authorization/receipt and artifact owners remain intact.
- Real grouped native regression rejects state under the later selected source
  and its Git admin before creating any namespace. Registry regression and
  product startup restart regression distinguish durable compatibility from
  a foreign/previous runtime handle. No new artificial evidence fixtures.
- Scope: validation of exact observed directories and lexical separation is
  not physical mount/ancestor-alias containment, nor a lock excluding external
  writers. The independent host still owns that guarantee. Provisioning is
  not transactional across namespace I/O failures; this change prevents known
  complete-set layout conflicts before namespace mutation. No automatic source
  activation, recovery by persisted locator, or grant widening.

Validation on L5, installed Rust 1.95.0: original source Process/native route
**2/2**, SourceDriver registry **1/1**, private artifact owner **8/8**, grouped
Git checkpoint/restore/construction recovery **1/1** (159.49 s), full product
startup/restart **1/1**; strict AgentCore/adapter/Host all-target/all-feature
Clippy, full product all-target/all-feature check, scoped fmt/diff passed.
Shared checkout builds include concurrently owned dependencies; only exact
owned paths enter the signed commit. Pinned Nix 1.98.1, Windows/Bubblewrap,
and unchanged broad suites were not rerun. Store v60, Git recovery v4; no
publication.

Next: coordinate original live source-aware Actor/Turn admission and resource
CLI composition when their owners become available. Otherwise choose the next
independent production host physical authority/containment consumer, without
repeating completed provisioning/structural work or claiming that directory
observations establish live external authority.


### `9121572` — Configure trusted native shell containment at startup

Commit: `9121572780b24e3c4fd382016e6914d818b5d183`
Parent: `9566d10ef3578b0834d30d74dfc8a944fe9f60b3`
Paths in the signed cut:

- `.agents/docs/CURRENT_HANDOFF.md`
- `.agents/plans/dl200-unified-jobs-agent-events-2026-11-20/TODO.md`
- `README.md`
- `src/context.rs`
- `src/main_full.rs`
- `src/main_minimal.rs`

**Original incremental record (verbatim; its next-action statements are historical):**

## Previous local implementation delta — 2026-11-25: trusted native-shell startup containment

Parent: `9566d10ef3578b0834d30d74dfc8a944fe9f60b3` (exact SourceDriver
ownership and complete artifact-state preflight). Parent signature verified.
Original Agent/Turn journal owners and resource CLI remain occupied.

- Explicit host startup environment `AW_LOCAL_SHELL_CONTAINMENT` selects the
  existing typed `ContainmentRequirement`: unset or `best-available` preserves
  legacy behavior; `closed-descendants` requires the stronger guarantee.
  Invalid/empty/non-Unicode values reject startup, never fall back. Shared
  `aw::context::local_shell_containment_from_env` captures it once before
  normal Agent state/executor setup in full/minimal/stateless entry points.
  The scheduled owner validates before claiming work and passes the captured
  minimum into its ordinary Agent execution. Web-owner construction and
  existing runtime/session rebuilds carry the same cloned `LocalToolOptions`.
- The existing native shell Process/finite Job/Graph owner enforces the
  minimum and runtime binding. No new model/profile/session selector or
  additional executor. No tool authority conferred, no filesystem containment
  claim. Current Unix DirectScope refuses strict shell launches before spawn;
  native Windows Job support remains unqualified on L5. This applies only
  to the configured local native shell, not independent source routes, MCP,
  external tools/extensions, remote execution or human terminal sessions.
  README documents the operator setting and boundaries.
- SDK defaults stay unchanged; embedders can still supply typed minima
  explicitly. No frozen Sandbox/backend, schema or admission changes.

Validation on L5 (Rust 1.95.0): shared config regression **1/1** with full
features and **1/1** stateless; original direct/finite/Graph strict shell
runtime **1/1**; full and minimal all-target checks, strict full-product
all-target/all-feature Clippy, full binary build and actual CLI smoke (invalid
setting exit 2; valid strict setting accepted for metadata-only profile
listing), scoped fmt/diff passed. Minimal/stateless retain existing dead-code
warnings; existing minimal formatting preserved. The CLI smoke did not invoke
a provider or execute a shell; actual refusal covered by the existing runtime
regression. Shared builds include concurrent dependencies, signed tree contains
only owned paths. Pinned Nix 1.98.1 and platform-native qualification not
rerun. Store v60, Git recovery v4; no publication.

Next: exact live source-aware Actor/Turn admission remains the priority once
original journal owners become available; resource CLI still needs its owner
to adopt driver startup composition. Otherwise select an independent real
physical-authority/containment consumer. Do not infer global containment or
source authority from the local native shell setting.


### `3d2fd31` — Enforce single-link file policy for source-native capabilities

Commit: `3d2fd314cbaf8cccb6bdd0c69ab7d39cd6c9b559`
Parent: `9121572780b24e3c4fd382016e6914d818b5d183`
Paths in the signed cut:

- `.agents/docs/CURRENT_HANDOFF.md`
- `.agents/plans/dl200-unified-jobs-agent-events-2026-11-20/TODO.md`
- `crates/aw-host/src/source_approval.rs`
- `crates/aw-host/src/source_filesystem.rs`
- `crates/aw-host/src/source_process.rs`
- `crates/aw-tools-fs-unix/src/scoped_fs.rs`
- `crates/aw-tools-fs-unix/src/scoped_fs/capability.rs`
- `crates/aw-tools-fs-unix/src/scoped_fs/port.rs`
- `crates/aw-tools-fs-unix/src/scoped_fs/port/lifecycle.rs`
- `crates/aw-tools-fs-win/src/scoped_fs/capability.rs`

**Original incremental record (verbatim; its next-action statements are historical):**

## Previous local implementation delta — 2026-11-25: source-aware single-link native capabilities

Parent: `9121572780b24e3c4fd382016e6914d818b5d183` (trusted native-shell
startup containment). Parent signature verified. Original Agent/Turn journal
owners and resource CLI remain concurrently occupied; admission remains held.

- Existing Unix `CapabilitySet` supplies `open_prepared_single_link_with_exclusions`:
  opt-in single-link requirement for nondirectory objects on the original
  descriptor-backed Root, using a shared check over existing link metadata.
  Ordinary capability and Root constructors retain their existing hardlink
  semantics. No new backend, recursive startup scan or separate effect owner.
- Explicit final-component resolution, regular-file reads/streamed updates,
  metadata and staged publication use the same policy. Aliased entries are
  unaddressable/unsupported in listing; no payload or size/time metadata is
  returned for them. Bounded recursive lifecycle preflight rejects aliases
  before publication; direct transfer/rename/removal and staged target checks
  use current link evidence. Internal artifact cleanup retains its original
  exact custody contract, not an external capability.
- Native source approval and the actual approved native layout (including Git
  and non-Git execution and recovery) opt into the policy. Real host regression
  refuses hardlinks to unapproved files and protected Git administration.
  Grouped lower regression covers read/metadata, indirect symlink resolution,
  staged write, recursive copy/move/remove, late target link before commit,
  ordinary hardlink compatibility and normal single-link publication.
- This is conservative: even multiple links entirely within one source are
  denied. Observed link counts do not exclude racing outside writers, mount
  aliases or arbitrary Process access. The host's independent physical
  authority remains required. Windows source single-link constructor refuses
  unsupported use rather than downgrading; Windows and other Unix runtime
  qualification remain pending. Physical mount/config-v13 unchanged.

Validation on L5, installed Rust 1.95.0: full Unix filesystem **42/42**,
source Process/Git native route **2/2**, non-Git native route **1/1**, strict
Unix filesystem/adapter/Host all-target/all-feature Clippy, full product
all-target/all-feature check and scoped fmt/diff passed. Initial compile
helper qualification and redundant platform casts corrected before final
all-green rerun. Shared builds include concurrent dependencies; commit tree
contains only owned changes. Pinned Nix 1.98.1, Windows/macOS/Bubblewrap and
unchanged broad suites not rerun. Store v60, Git recovery v4; no publication.

Next: original source-aware Actor/Turn admission when its journal owners are
available, otherwise the next independent actual production authority consumer.
Resource CLI startup composition remains occupied. Do not treat single-link
checks, directory pins or installed definitions as independent physical authority.


### `44d92bc` — Provision Git native source approval from trusted host configuration

Commit: `44d92bc0cfe0eff269942e49c8b9832dbb76aa62`
Parent: `3d2fd314cbaf8cccb6bdd0c69ab7d39cd6c9b559`
Paths in the signed cut:

- `.agents/docs/CURRENT_HANDOFF.md`
- `.agents/plans/dl200-unified-jobs-agent-events-2026-11-20/TODO.md`
- `Cargo.lock`
- `crates/aw-host/Cargo.toml`
- `crates/aw-host/src/source_approval.rs`
- `crates/aw-host/src/source_git.rs`
- `crates/aw-host/src/source_process.rs`

**Original incremental record (verbatim; its next-action statements are historical):**

## Previous local implementation delta — 2026-11-25: configured Git native source authority

Parent: `3d2fd314cbaf8cccb6bdd0c69ab7d39cd6c9b559` (source-aware single-link
native capabilities). Parent signature verified. The original Agent/Turn
journal owners and resource CLI remain concurrently occupied; source-bearing
admission remains held.

- `GitNativeSourceResolver::provision_configured_approval(manager, root)`
  consumes explicit trusted-host configuration from `root/git-native.json`.
  The canonical existing owner-private root also owns the original durable
  artifact namespaces; the existing platform private-file open rejects aliases
  and unsafe file permissions. Bounded v1 JSON (1 MiB; existing source-set
  limit; unknown fields denied). The configuration is never an Agent input,
  automatically discovered file, or serialization of a durable grant.
- Config fields: `version` (1), `store_directory` (canonical),
  `store_generation` (current `local_process_info().store_generation`),
  `manager`, `actor`, `agent_ref`, `sandbox_ref`, `sandbox_rev`, `policy_ref`,
  `base`, `directories`. Each directory specifies `name`, `repository`
  (canonical), `repository_identity` (volume/object pair), `binding_rev`,
  `access` (existing SourceAccess encoding). These are independently selected
  host facts; no ambient repository discovery. Requires the actual active
  exclusive Store owner and exact manager. The original Store authorization
  and exact Sandbox selection occur before Git probes. Config and artifact
  state must lie outside the entire layout, including unselected siblings.
  Existing complete-set materialization and artifact-state checks still apply.
- Reuses the original approval provisioning, typed registered Git driver,
  private artifact owner, and `NativeSourceApprovalSpec` validation. A fresh
  random authority ref with generation 1 on each activation prevents reuse of
  previous persisted grant evidence; publication is the existing explicit
  revision CAS. The returned approval composes directly with
  `GitNativeSourceHost::new` and its original native route. No second registry,
  Store schema, recovery route or model-facing policy knob. Revoke the old
  owner before changing policy/reactivating; editing the file is not a live
  revocation. The caller must independently exclude external writers and
  mount/ancestor aliases and protect the config/state root. File permissions,
  observed identities and configured policy are not tenant isolation.
- The existing grouped real Git native-route regression now uses configured
  approval for actual effects. Rejects missing/aliased/unknown-field config,
  wrong manager, Store generation or Sandbox before namespace provisioning;
  confirms explicit grant publication, fresh authority on reactivation and
  unchanged original receipt, read/write/alias/recovery/revocation semantics.
  No automatic product startup selection or source-aware admission promotion.

Validation on L5, installed Rust 1.95.0: focused configured native regression
**1/1**, source Process/Git native **2/2**, non-Git native **1/1**, strict Host
all-target/all-feature Clippy, full product all-target/all-feature check,
durable-only lib check (existing dead-code warning), scoped fmt/diff passed.
Feature-scoped direct dependencies reuse the existing locked platform,
serde and getrandom versions. Shared builds include concurrently owned
changes; the signed commit contains only owned paths. Pinned Nix 1.98.1,
Windows/macOS/Bubblewrap and unchanged broad suites not rerun. Store v60,
Git recovery v4; no publication.

Next: exact live source-aware Actor/Turn admission when original journal
owners are available; resource CLI composition remains occupied. Otherwise
choose a substantial independent production authority consumer, not another
configuration wrapper or repeated provisioning check. Physical containment
and remaining source Process/Job/Vault/public surface remain held pending
actual authority and original owner participation.


### `1518684` — Expose redacted source and checkpoint metadata through authenticated stdio

Commit: `1518684de8c74fe9c5df1f65765b9bbc71a921ec`
Parent: `44d92bc0cfe0eff269942e49c8b9832dbb76aa62`
Paths in the signed cut:

- `.agents/docs/CURRENT_HANDOFF.md`
- `.agents/plans/dl200-unified-jobs-agent-events-2026-11-20/TODO.md`
- `src/headless.rs`
- `src/main_full.rs`

**Original incremental record (verbatim; its next-action statements are historical):**

## Previous local implementation delta — 2026-11-25: protected source metadata and checkpoint reads

Parent: `44d92bc0cfe0eff269942e49c8b9832dbb76aa62` (configured Git native
source authority). Parent signature verified. Original Agent/Turn journal
owners and resource CLI remain concurrently occupied; source admission held.

- Existing `StdioSandboxPort` now projects the actual named source summaries
  instead of the previous empty placeholder. `sandbox_get` includes them by
  default; the existing `include:["sources"]` remains supported. `sandbox_list`
  returns source counts; `sandbox_sources_list(ref)` returns exact ref, rev
  and the redacted summaries. Existing current Project checks remain in force.
- Optional authenticated `CheckpointReadPort` uses the original stdio reader
  and live-result transport. The product implements it on the same bound
  `StdioAgentStatePort` (no extra Store or host state). `checkpoint_list` takes
  current/canonical same-Project Agent `ref` (default `.`), `limit` 1..64
  (default 16) and the original opaque checkpoint-ID cursor. Returns `ref`,
  `items`, `next_cursor`. `checkpoint_get` takes `id` and optional empty
  `include`; no extension views available. Both use original Store metadata
  reads with current Agent view authorization, same-Project host scope, no
  driver probes or materialization. List includes live checkpoints only; get
  can show a retired replay tombstone. No construction/restore/retire RPC.
- Explicit allowlists project history base/head, coverage, lifecycle, note,
  created time and source names, public driver kinds, access (`ro`/`rw`),
  checkpoint policy and compatibility; Sandbox bindings also report binding
  rev. Extension kinds are generic `extension`, not provider/extension IDs.
  Raw paths, source/retention/anchor payloads and layout digest withheld;
  no independent metadata-read disclosure route yet. Oversized metadata
  responses fail before emission, preserving the connection for smaller pages.
- Existing capability handshake advertises checkpoint reads only for a
  supplied optional port and keeps unsupported mutation operations false.
  No new model tool, schema, source authority, recovery route or actor gate.
  Reuses the original request validation and current Project/ACL owners.

Validation on L5 (Rust 1.95.0): real Store-backed grouped metadata port
regression **1/1** (actual source-bearing Sandbox, history-only checkpoints,
redaction, ACL/Project scoping, cursor pagination and retirement read), full
headless protocol **8/8** (bound/unbound negotiation and strict parameters),
full product all-target/all-feature check, strict full-product Clippy,
minimal all-target check and scoped fmt/diff passed. Initial JSON capability
macro recursion limit fixed by factoring the handshake object; no crate-wide
recursion-limit increase. Minimal existing dead-code warnings remain. The
new test does not capture a source-bearing checkpoint end-to-end; its lower
capture/metadata owner remains unchanged. Shared builds include concurrently
owned dependencies; signed tree contains only owned paths. Pinned Nix 1.98.1
and platform-specific qualification not rerun. Store v60, Git recovery v4;
no publication.

Next: exact live source-aware Actor/Turn admission when original journal
owners become available. Resource CLI remains occupied. Otherwise take a
substantive independent host authority/containment consumer or the remaining
sealed host resource surface, preserving replay-first publication and real
independent disclosure. No automatic grant/admission from metadata.


### `077ac07` — Expose replay-safe history checkpoint creation through trusted stdio

Commit: `077ac07803d9fa19db9743393cc4e68f2a6f4676`
Parent: `1518684de8c74fe9c5df1f65765b9bbc71a921ec`
Paths in the signed cut:

- `.agents/docs/CURRENT_HANDOFF.md`
- `.agents/plans/dl200-unified-jobs-agent-events-2026-11-20/TODO.md`
- `crates/aw-store/src/checkpoint_owner.rs`
- `crates/aw-store/src/lib.rs`
- `src/headless.rs`
- `src/main_full.rs`

**Original incremental record (verbatim; its next-action statements are historical):**

## Previous local implementation delta — 2026-11-25: replay-safe history checkpoint construction

Parent: `1518684de8c74fe9c5df1f65765b9bbc71a921ec` (protected source metadata
and checkpoint reads). Parent signature verified. Original Agent/Turn journal
owners and resource CLI remain concurrently occupied; source admission held.

- Explicit local stdio `--agent-checkpoint-create` (requires the existing
  `--agent-actor-owner` and `--agent-stdio` exact durable Session binding;
  tools off and original Actor-owner restrictions unchanged) enables the
  optional `CheckpointCreatePort`. Default off, read capability independent.
  Reuses the authenticated `StdioAgentStatePort`; no new runtime owner.
  The sealed RPC accepts `ref` (default `.`), `sources` (`none` or `auto`,
  default `auto`) and optional `note`. `none` captures settled immutable
  history; Auto succeeds only when the effective Sandbox has no required
  SourceBindings (ephemeral bindings omitted). Required or explicitly
  selected source capture remains held; no fallback to `none`.
- `CheckpointCreateScope` and `checkpoint_create_history_host` compose the
  existing history/empty-Auto Store publication and original replay owner.
  The literal ref and complete semantics are fingerprinted before replay;
  resolve `.` only on fresh admission, require same Project and current view.
  A matching replay returns the original checkpoint identity, with current
  disclosure/Project checks, even after current Agent rebinding or retirement.
  Existing lower constructors continue to use their original fingerprints.
  Authenticated stdio request IDs use `rpc:stdio:checkpoint:{id}` in the
  existing caller-scoped receipt; no new ledger, synthetic evidence, or
  schema. Agent rev remains unchanged. No driver probes or physical effects.
- The new constructor executes on the ordinary RPC request path after the
  connection's duplicate-ID/budget/parameter validation, rather than in the
  speculative live input reader. It therefore queues behind an active RPC
  operation. The lower owner still supports settled-history capture during
  a live Turn; no new concurrency guarantee claimed. The previous read port
  and existing live routes are unchanged. `checkpoint_restore` and
  `checkpoint_delete` remain unavailable as host RPCs; no physical retention
  cleanup or source-bearing admission promotion.

Validation on L5 (Rust 1.95.0): original checkpoint owner **1/1**, grouped
Store-backed real metadata/construction port **1/1** (history/empty-Auto,
current ACL and Project scope, literal-ref and coverage mismatch, changed
current Agent on durable reopen, retired replay tombstone, unchanged Agent
rev), headless **8/8** (optional capability, strict params, duplicate-ID
constructor rejection), full product all-target/all-feature check, strict
Store/full-product Clippy, minimal all-target check, actual full binary build
and CLI opt-in dependency smoke, scoped fmt/diff passed. Existing minimal
dead-code warnings remain. CLI smoke checked parsing/opt-in, not a live
provider session; actual Store-backed effects covered by the port regression.
The original required-source Auto guard remains in the Store; full physical
capture qualification was not rerun. Shared builds include concurrently
owned dependencies; signed tree contains only owned paths. Pinned Nix
1.98.1 and native cross-platform qualification not rerun. Store v60, Git
recovery v4; no publication.

Next: exact live source-aware Actor/Turn admission when original journal
owners become available. Resource CLI startup composition remains occupied.
Otherwise take the next independent actual host authority consumer or sealed
resource surface. For checkpoint restore/retirement preserve replay-first
publication, existing constructor and physical retention owners; do not
infer capture or disclosure authority from history checkpoint capability.


### `ffa8fc9` — Expose replay-safe empty-baseline checkpoint restore through trusted stdio

Commit: `ffa8fc940fd82468925be3505adf7aa6082399b4`
Parent: `077ac07803d9fa19db9743393cc4e68f2a6f4676`
Paths in the signed cut:

- `.agents/docs/CURRENT_HANDOFF.md`
- `.agents/plans/dl200-unified-jobs-agent-events-2026-11-20/TODO.md`
- `crates/aw-host/Cargo.toml`
- `crates/aw-host/src/checkpoint_baseline.rs`
- `crates/aw-host/src/lib.rs`
- `src/headless.rs`
- `src/main_full.rs`

**Original incremental record (verbatim; its next-action statements are historical):**

## Latest local implementation delta — 2026-11-25: replay-safe empty-baseline checkpoint restore

Parent: `077ac07803d9fa19db9743393cc4e68f2a6f4676` (replay-safe history
checkpoint construction). Parent signature verified. Original Agent/Turn
journal owners and resource CLI remain concurrently occupied; source-bearing
admission remains held.

- Reusable `aw_host::checkpoint_baseline::EmptyCheckpointRestore` composes
  the original `checkpoint_replay_restore` / `checkpoint_restore_baseline`
  owners. Explicit trusted Project, caller, current host execution-binding
  template and independently selected destination root; not another history
  constructor, layout registry, grant or recovery ledger. The helper uses
  the existing platform dependency in the `source-effects` feature, with
  no new locked dependency versions. No Git driver needed for this slice.
- Fresh restore requires current checkpoint view, same source/destination
  Project, a live checkpoint with no captured anchors (history-only or
  empty Auto), and a canonical existing private empty directory. Refuses
  task-bearing or captured-source restore; never substitutes empty history
  for captured sources. Uses original Store history derive/share, Project
  create/writer, fresh layout and atomic Agent/Sandbox publication checks.
  Explicit `private` (default), `inherit`, custom ACLs use original parser
  and lower authority. Returns redacted Agent snapshot, Sandbox ref and
  source coverage. No activation, queue, provider invocation, directory
  creation, deletion or materialization on this host path.
- `checkpoint_restore` optional stdio port enabled only by explicit
  `--agent-checkpoint-restore-root <absolute-canonical-private-directory>`
  with the existing `--agent-actor-owner` / `--agent-stdio` local tool-free
  exact durable Session mode. No model/client root, provider, authority or
  layout selector. Request fields `id`, `project?`, `title?`, `task?`,
  `access?`; task is unsupported on fresh restore. Namespace the original
  authenticated request as `rpc:stdio:checkpoint-restore:{id}`. Execute
  after the ordinary connection duplicate-ID/budget/parameter gate, not
  on the speculative live reader. Creation capability stays independent.
- Exact replay precedes any destination inspection and fresh admission;
  original semantic mismatch denied and result Project/disclosure rechecked.
  Original receipt remains replayable even after checkpoint retirement,
  Store reopen or missing/consumed destination. On fresh admission retain
  the original platform directory identity through publication; reject
  lexical overlap and exact identity alias with Store state/current host
  execution layout. Store checks exact known occupied layout. The trusted
  host MUST independently protect the selected baseline and ancestors
  from other layouts, physical aliases, mounts and external writers; path
  checks, permissions and pins are observations, not tenant isolation.
  No global physical containment or complete all-layout ancestor proof.
  No new persistence schema, source authority or frozen Sandbox changes.

Validation on L5 (Rust 1.95.0): full headless **8/8** (restore dispatch,
duplicate IDs, no client root); grouped actual Store-backed metadata/
construction/restore **1/1** (missing/nonempty/protected baseline refusal,
no implicit creation, task/Project refusal, fresh Agent/Sandbox publication,
occupied root rejection, mismatch denial and replay on durable reopen after
retirement/missing layout); original restore-owner exact history/captured
sources/recovery **1/1**. Strict Host/full-product all-target/all-feature
Clippy, durable-only lib and minimal all-target checks, actual full binary
build and CLI opt-in dependency smoke, scoped fmt/diff passed. Initial
ACL-parser argument mismatch and test assumption that restored local head
must equal retained source head corrected; the original restore owner
creates a new local root over the exact immutable history base. Existing
minimal/durable warnings remain. CLI smoke only validated opt-in parsing;
actual publication covered by the real Store port regression. Shared builds
include concurrent dependencies; signed tree contains only owned paths.
Pinned Nix 1.98.1, Windows/macOS/Bubblewrap and unchanged broad suites not
rerun. Store v60, Git recovery v4; no publication.

Next: exact live source-aware Actor/Turn admission when original journal
owners are available; resource CLI startup composition remains occupied.
Otherwise choose a substantive independent actual host authority consumer
or remaining sealed resource surface. Task-bearing/captured-source restore,
checkpoint retirement RPC, independent physical retention cleanup and
protected metadata disclosure remain held; do not infer their authority
from this empty baseline restore.


## 9. Copy-ready continuation prompt

Use [AW-DL200-PHASE3-NEXT-AGENT-2026-11-25-LATE.md](AW-DL200-PHASE3-NEXT-AGENT-2026-11-25-LATE.md).

---

# Appendix A — complete historical November 25 comprehensive handoff

The following original file is reproduced verbatim (including its nested
historical appendix). Its earlier status, schema/version phrasing, validation
and next steps describe the time of that handoff. §§1–8 above and the live
TODO/CURRENT_HANDOFF supersede older status. Retain every original design
choice, historical implementation record and reference.

# AW + dotlink / DL-200 R6 — comprehensive Phase-3 continuation handoff

**2026-11-25 · L5 · Store v60 · Git recovery schema v4**

This is the current onboarding document after `AGENTS.md`. It consolidates
the initial design, signed history, owner boundaries, actual validation,
unfinished work and continuation instructions. It supersedes the *current
status and next actions* in earlier handoffs, not their historical provenance.
The sealed SPEC remains normative. Live source and executed tests outrank prose.

The new detailed chronological record below preserves every post-November-24
late-handoff implementation cut. Appendix A reproduces the complete previous
comprehensive handoff, including the original architectural decisions, R1–R6
lineage, Phase 0/1/2 foundations and earlier Phase 3 ledger. The historical
references in that appendix are still the original design records. Nothing in
the appendix changes the current continuation state at the top of this file.

## 1. Exact continuation state

Latest verified signed **implementation** checkpoint:

```text
2b4fac33d8345f284ecfd3e0585f332c72037dc6
Enforce trusted minimum Process containment before launch
parent: f3a7535262d588e08a8d058201467fcd3decf0e7
Reconcile exact partial Sandbox replacements through original custody
```

At handoff, HEAD and main agreed at 2b4fac3; the interrupted previous turn
completed the commit while the continuation was inspecting its durable
validation job. Signature independently verified, the six checkpoint paths
clean, and parent exact. Do not duplicate this implementation or re-run its
entire validation merely because the previous chat appeared stuck. A signed
documentation-only checkpoint may sit above it; revalidate HEAD/main before
every subsequent write. All pending implementation is below; no background
implementation is promised or authorized by this document.

Live schema: `crates/aw-store/src/lib.rs`, LATEST_SCHEMA_VERSION = 60.
Git SourceDriver supports recovery schema 4 (derive), retaining compatible
schemas 1–3. No schema bump in the containment checkpoint. AGENTS.md's older
v33 statement is historical; follow its operating rules and the actual schema.

| Phase | Current state |
|---|---|
| 0 / 0B | Complete and published; shared Process and release corrections; real Bubblewrap worker-retirement and Windows-native runtime qualification still explicitly deferred |
| 1 | Complete and published through 7f4724f: Agent identity, principal/group ACL, immutable history, disclosure, logical Sandbox, input plan, provenance and state RPC foundation |
| 2 | Complete and published through e0c6bb3 / v54: one Event owner, typed Events and Handlers, durable delivery, same-store universe and v36 cutover; provider audience expansion remains Unknown absent its actual fence |
| 3 | Advanced but **not complete**: source/checkpoint/Vault resource owners and Git construction, structural mutations, native/Process/Vault effect custody and minimum containment implemented at trusted lower boundaries; source-aware production admission, independent provisioning/containment, remaining projections and public surface still held |
| 4 | Formal unified Jobs/Agent lifecycle and input/control cutover pending; considerable underlying Agent/Jobs runtime already exists |
| 5 | Final native ExtensionRegistry composition pending; typed registry leaves and staged registration already available |
| 6 | Dynamic Process Extensions and TypeScript/JavaScript SDK integration pending |
| 7 | Compatibility contraction, drain/restart, final Rust/Nix and AW/dotlink qualification pending |

Phases 0–7 are the sealed DL-200 implementation sequence, not new numbered AW
product phases. Do not invent Phase 69, an eighth DL-200 phase, or a second runtime.
The earlier status estimate (roughly 85% foundations / 60–70% overall) was
qualitative, before the subsequent construction and containment work. Do not
treat it as measured task-count progress or equate foundation coverage with
production readiness. Phase 3 remains unchecked.

## 2. Operating constraints and continuation procedure

- Source authoring: **dotlink---l5 only**.
- AW: `/home/pvl/spaces/abird/src/aw`.
- dotlink: `/home/pvl/spaces/abird/src/dotlink`.
- Read-only frozen release reference: `/home/pvl/spaces/abird/src/dotlink-017-mounts`.
- Do not use A1 or another worktree. Never reset, stash, overwrite or incorporate
  another owner's changes or staging. Never list/read/inspect/write/stage/reset/
  stash/commit `AW/.agents/plans/ux/**` or its staging. UX is separately owned.
  Shared plan queue is coordinator-owned. The active DL-200 plan is the relevant
  plan; do not rewrite other owners' plans.
- Physical Sandbox mount/config-v13 and release/0.17 Sandbox implementation
  remain frozen unless explicitly promoted. No thaw by implication from R6 or
  from a new strict containment requirement.
- No push, tag, release, publish, deploy or destructive history operation without
  separate user authorization. Prior push authorization was for the earlier
  committed AW line, not subsequent checkpoints.
- One implementation turn approximately 30 minutes, checkpoint at the next
  coherent tested point and pause. Choose useful end-to-end owner/consumer
  cuts rather than endless marginal refinements.
- Elegant, simple, clear, intuitive Rust library design. Reuse composable
  primitives across libraries, hosts and future models. Prefer static and
  zero-cost abstractions when practical. Take simple performance wins;
  otherwise keep clarity and target actual hot paths. No speculative
  micro-layer, broad evidence pinning, repeated fixtures or test-only ledgers.
  Prefer one grouped real failure-boundary regression per owner.
- Preserve no_std/alloc, minimal/stateless, full and durable feature boundaries.
  XDG project paths per AGENTS.md. No secrets, real grants, provider tokens,
  runtime databases/transcripts, caches or build outputs in Git.

**Checkpoint discipline:** read exact live owner source/tests before editing.
Check exact parent and owned paths including real-index staging. Execute focused
real tests and relevant strict Clippy, workspace checks, scoped formatting and
diff validation. Record actual successes, failures, unexecuted gates and
limitations in CURRENT_HANDOFF and active plan TODO. Use a private
`GIT_INDEX_FILE` to validate the exact expected-parent tree. Create one terse
signed commit of only the owned paths, verify parent, tree, signature and owned
cleanliness. Do not disturb the real index outside owned paths.

Signing identity:

```text
Good "git" signature for pvl@prasannavl.com with ED25519 key
SHA256:4aB+NvRb1shCx4xjtZDr2Y7FzfHGph80eFtpF+pHuCI
```

**Git workflow note from November 25:** the earlier combined low-level
reference-update call received a tool safety refusal, with no specific Git
error. The attachment candidate 5764644 was valid but not yet on main. A later
ordinary signed path-scoped Git commit (04d058d) had the identical validated
tree and parent; independent verification confirmed it. Subsequent checkpoints
used normal `git commit --only -S` for the exact owned paths after private-index
validation and expected-parent check, with intent-to-add only for a newly
created owned file if necessary. Verify actual result rather than trusting
the tool's process-cleanup report: the connector sometimes reported leftovers
despite exit 0 and a valid signed commit. Do not retry blindly; do not evade
a safety refusal. If an operation is denied or another owner moves HEAD,
stop, revalidate and coordinate. No direct ref mutation is necessary.
The original procedure and exact earlier history remain in Appendix A.

If a response is interrupted, first inspect HEAD, owned diffs, staging and
the relevant original durable job (job_list/job_get/job_output). Jobs can
belong to other clients; don't cancel, acknowledge or alter unrelated jobs.
Read results before repeating a command. Acknowledge only your own completed
job after retaining its factual result. Do not overwrite active source or
claim a failed/zero-test filter as passing.

## 3. Git and publication truth

| Ref / role | Exact observed or previously verified commit |
|---|---|
| AW signed implementation HEAD/main at handoff | `2b4fac33d8345f284ecfd3e0585f332c72037dc6` |
| AW last independently verified remote main (November 25 push) | `4ddeed8d0023cd0222633fc496f0d252e3dda54c` — Share finite source Process settlement with Vault projection |
| AW local origin/main at handoff | `4ddeed8d0023cd0222633fc496f0d252e3dda54c` |
| AW shared Process/R6 corrective publication | `20a63a4d4547cc20b2a154787823125b82f5e385` |
| dotlink main/HEAD; carried verified publication | `85ceccc1088e201c98c994a46a68834440eeab32` |
| dotlink AW dependency pin (carried verified baseline) | `20a63a4d4547cc20b2a154787823125b82f5e385` |
| Frozen release/0.17 checkout | `576d0a1a3fe0a5522a02d51f1d0598c3ddc160c2` — v0.17.9 |

75 outstanding AW commits were pushed and remote independently verified at
4ddeed8 in the earlier separately authorized action. Phase 1/2 and the Phase 3
line through that tip are therefore published. Eight later implementation
commits through 2b4fac3 are local (plus this handoff's documentation checkpoint
if committed). Both dotlink checkouts were clean at the read-only observation;
do not repin or publish. Local tracking ref is not current remote truth;
a new remote query is needed before making a new publication claim.

At observation the original journal owners remain dirty under concurrent work:
`crates/aw-agent-core/src/agent.rs`, `crates/aw-agent-core/src/journal.rs`,
`crates/aw-store/src/journal.rs`. Other concurrent work includes networking,
remote workspaces, child actors, minimal sessions, resource CLI, routing,
skill package, TUI and Workspace code. Recheck exact scope; no permission to
touch those paths. No new worktree, A1 or UX-plan inspection was used here.

## 4. Read order and source-of-truth hierarchy

1. AW/AGENTS.md, .agents/plans/README.md, then the active DL-200 queue line.
2. This handoff, current §§1–7 first, then the detailed ledger and historical
   appendix as needed. The full history is included to avoid dependence on
   unavailable conversations; use section-level reads for long files.
3. `.agents/plans/dl200-unified-jobs-agent-events-2026-11-20/README.md`.
4. Same plan `SPEC.md`: normative R6, particularly §0.1–0.3 (shared roles),
   §18/19 (checkpoint/construction), §25 (Agent/Sandbox/Vault authority),
   §26 (Events), §27–29 (public surfaces and examples), §30–32 (invariants/seal).
   Do not silently modify sealed requirements to fit a partial implementation.
5. Same plan `IMPLEMENTATION.md` and `TODO.md` in that order (phase boundaries,
   live acceptance queue).
6. `.agents/docs/CURRENT_HANDOFF.md` (incremental factual owner/evidence record).
7. Historical provenance in Appendix A §4/5/8/10, including the original
   DL-150, R1–R5 resolved checklist, Nov 14 unified runtime, Nov 21/22 R6,
   Nov 23 Phase 1 and Nov 24 Phase 3 documents. Original plans and decisions
   remain at their indexed .agents/docs / .agents/plans paths.
8. Cross-repo only: dotlink/AGENTS.md, dotlink CURRENT_HANDOFF and actual pin/
   consumer source; frozen release reference read-only.
9. Actual owner source and tests for the precise chosen cut. Do not infer
   current signatures or authority from old prose.

The current plan index and AGENTS.md contain historical status/version wording;
the explicit live state above supersedes that wording for this effort.
The documentation is not a new normative protocol or a new persistence owner.

## 5. Current architecture and owner map

Core decisions remain the sealed R6 ones: one original Agent/Actor/Envelope/
TurnMachine/TurnJournal, one shared Process lifetime owner, one authoritative
resource owner per truth, six descriptive shared internal roles (not base
classes), typed registry leaves and scoped authority. Agents and finite Jobs
share exposure/namespace but not execution semantics. StorePos is local to the
StoreScope/restore generation, not a global clock. History is immutable and
disclosure manifests/ACL are not execution grants. Events are generic, with
distinct original Input/Handler completion. Preserve accepted attribution,
writer epochs and exact Actor/site/effect/ToolBinding permissions. The original
full design, including rejected alternatives and R1–R6 resolution, is in
Appendix A and the normative SPEC.

| Owner / paths (Store paths under crates/aw-store/src unless qualified) | What is implemented and what remains |
|---|---|
| `crates/aw-agent-core/src/{source_driver,sandbox_driver,registry,vault_provider}.rs` | Stable DriverKey, independent schema pins, typed native staged registry leaves, Prepared and evidence contracts. Derive uses original descriptor, not a new runtime. Leaves add-only until exact live/retained/unresolved dependency proof permits removal/replacement. |
| `agent_owner.rs`, `agent_host.rs`, `history_owner.rs`, `actor_queue.rs`, principal/group and Event owners | Authoritative Agent envelope and allow-only ACL, staged encrypted initial tasks, immutable history/attribution and disclosure, generic EventScan and Events/Handler/typed delivery. No new admission abstraction. Original journal/context/queue integration of live source authority is pending. |
| `sandbox_owner.rs`, `sandbox_owner/source_bindings.rs`, `source_compatibility.rs`, `sandbox_owner/grants.rs` | Logical Sandbox, named versioned bindings, exact layout and compatibility, independent SandboxGrant current policy/evidence. Metadata mutation and layout reservation prevent custody loss; Agent↔Sandbox association immutable. No ambient fallback from a source-bearing or unresolved layout. |
| `construction_receipt.rs`, `source_barrier.rs`, `coordination.rs` | Original immutable indexed Prepared/Unknown/Applied/Rejected owner, full source identity barrier, exact layout scopes for first-source attachment, Project origin in v60 (Session XOR Project). Claim before effect, original recovery only. |
| `sandbox_owner/construction.rs`, `sandbox_owner/source_bindings/{attachment,release}.rs` | Standalone retained baseline, required-source parent derivation, versioned attach (including empty), release and replacement in unused isolated named layouts. Per-binding original Prepared provenance. Replacement one atomic binding publication. Exact partial continuation supported; ambiguous/surviving effects fenced. Bound-Agent/whole-root and unversioned/mixed policy cases remain. |
| `checkpoint_owner.rs`, `checkpoint_owner/{capture,restore,retirement}.rs` | Immutable Checkpoint/SourceSet, exact capture/restore and retained anchor cleanup. History-only, empty Auto, versioned baseline restore, encrypted initial task + custom initial ACL. Replay before new selection/approval; no inherited mutable state. Public host RPC coverage still pending. |
| `crates/aw-git/src/source_driver.rs`, `source_driver/{tree,restore}.rs`, `source_driver/restore/replacement.rs` | Real exact clean/dirty Git capture, private synthetic commit/index, isolated marked restore, composite Derive (recovery v4), exact retention, partial cleanup/continuation, predecessor-release proof. Changed, foreign, unmarked or ambiguous data stays protected. No automatic destructive repair. |
| `crates/aw-host/src/source_checkpoint.rs` | GitCheckpointRestoreHost actual registered-driver capture/restore/retirement and standalone construction/derive/attach/replacement/release composition; GitSourceFence and GitRestoreFence provided independently, no ambient discovery. No production authority inferred from descriptors. |
| `sandbox_owner/effects.rs`, `sandbox_owner/effects/journal.rs` | One original journal-linked direct ToolStarted claim, independent grant and exact ToolBinding/actor/writer/site, physical proof before release with ToolFinished. Deferred worker settlement and interrupted original Turn recovery; no second execution ledger or guessed termination. Broader Run hazards and graph/job/control routes still held. |
| `crates/aw-host/src/source_{approval,git,filesystem,authority,process}.rs` | Registered Git resolver, bounded disjoint named roots, per-root RO/RW and private artifacts, durable native registry/recovery, independent live revocable approval and exact Store-backed provisioning. Worker custody survives awaiter loss; root-free native registration. Ordinary and Vault finite/interactive Process launch share the one fence, static projection, terminal and source custody. Source-bearing production Actor admission still held. |
| `crates/aw-tools-adapter/src/{native_filesystem,private_artifacts,process}.rs` and platform filesystem crates | Same capability/registry backend; source-owned marker excludes ambient automatic cleanup; original exact private-record reconciliation; prepared command/pins preserve monotonic containment requirement through custody. No raw physical paths granted by a model. |
| `crates/aw-process/src/lib.rs`, existing platform backends | One async Process, actual spawn lane, cancellation/deadline, factual Occupancy/stop/output. ContainmentRequirement BestAvailable/ClosedDescendants; unsupported strict Unix refuses before fence/lane/spawn, Windows suspended Job is the existing closed backend (runtime qualification deferred). No promotion of frozen Linux mount backend. |
| `vault_grants.rs`, `vault_signing.rs`, migration 059, core VaultProvider leaf | Agent-owned grant references/evidence; concrete local signing provider with broker and reserved derived proof env projection through actual launch; future-only rotation/revocation. Generic/persistent provider configuration and other broker/socket/file/env integrations pending. |
| `src/agent_lifecycle.rs`, original Agent/Actor/journal/context/queue owners | Explicit native host selection exists; current production source-bearing admission remains HELD. Coordinate concurrent owners. Do not enable general source-bearing Graph, Job, Process or control routes without actual full runtime participation. |

Schema lineage (read old historical schema details in Appendix A): v38 Agent/ACL,
v39 principal/groups, v40 History/Disclosure, v41 Sandbox, v42–43 input/replay,
v44–54 generic Events/Handlers/cutover, v55 bindings, v56 Checkpoint/SourceSet,
v57 construction custody, v58 independent SandboxGrant, v59 VaultGrant,
v60 Project construction origin in the original immutable audit owner. No
parallel migration/ledger for structural source changes. Keep v36 Event
compatibility provenance until Phase 7 drain/restart evidence.

### Non-negotiable cross-cut invariants

- Stable source identities and independent Binding/Anchor/Recovery schemas;
  typed handles are not durable authority. Effective source limit defaults
  128; host may lower it, defensive absolute 1024. Recovery cannot be stranded
  by a lower admission limit. Claim complete sets; replacement uses old+new
  backing identities but resulting named-slot count.
- Original Prepared before external effects; no blind retry, no invented
  completion or new planner during inspection. Unknown retains exact custody.
  Explicit continuation only after original cleanup and positive absence of
  surviving effects. Completed incoming materialization retained.
- Immutable evidence or actual provider-held fence through the final
  transaction; a persisted fence/descriptor is identity, never authority.
  Exact actor, writer epoch, policy, ToolBinding, source binding generation,
  layout and live physical identity all participate. Authority and custody
  independent of factual tool result. No Agent-to-Sandbox rebinding.
- Final atomic transaction alone publishes logical resource/binding/result.
  Original receipt/result preserved across errors and restart; wakes are
  reconstructible. No duplicate execution or recovery ledger. Same name after
  release/attachment gets a fresh binding revision; provenance per binding.
- No stale or ambient grants, source-free fallback, provider-secret logging,
  arbitrary model-controlled env/mount/socket/file injection, or implied
  retroactive erasure of already materialized Process proof.
- Git retains exact snapshot without changing parent HEAD/index/content;
  published cleanup never discards unaccounted edits. Parent physical backing
  remains protected while retained children need it. Structural mutation
  holds complete old bindings until publication. Empty layout reservations
  protect exact Store-known root/cwd; physical aliases/ancestry/mounts/
  cross-Store exclusion still independent.
- Finite worker owns actual wait/stop/reap/settlement on dropped awaiter;
  interactive custody explicit. Source ToolFinished alone cannot prove
  physical quiescence. Occupancy/stop evidence is factual, never inferred
  from an exit/error or policy requirement. Required containment fails closed;
  no weaker fallback or arbitrary shell/Graph dispatch.

## 6. Remaining work — priority and practical next cut

**Highest priority is exact live source-aware Actor/Turn admission.** Revalidate
current journal ownership before choosing this path. If available, follow the
original Agent/Actor/TurnJournal/context/queue gates through actual live host
approval and immutable source/ToolBinding/actor/site/writer participation.
Qualify the real approved native Actor end-to-end and across restart before
promoting only its supported route. Do not introduce speculative wrappers to
avoid a conflicting owner or open admission from persisted SandboxGrant,
cached preflight, registered driver or configured router alone.

If these owners are still occupied, select one independent actual production
consumer of the existing primitives. The structural-mutation foundation is now
substantial; avoid redoing it or inventing increasingly narrow tests for it.

| Remaining boundary | Closure required |
|---|---|
| Independent production physical authority / host provisioning | Configure the actual trusted source/provider/layout authority and revocation; use registered driver and approved exact roots with guards held through effect/publication. Existing provision_approval is trusted composition, not automatic policy. Do not infer physical authority from paths, ACL, pin, stored grant or empty artifact registry. |
| Actual Process containment/dispatch | Strong minimum is enforceable and refuses unsupported Linux Direct; do not claim real strong Linux scope or Windows runtime evidence. Production trusted command/descendant containment and complete multi-source physical policy through original aw-process and Job owners, without thawing mount/config-v13/release work. Unsupported routes stay held. |
| Bound-Agent structural mutation, other baseline/layout cases | Keep current unused named-child support. Exact quiescent Actor integration required for bound-Agent changes; whole-root, unversioned assets, mixed/ephemeral derivation, alternate backing identities require explicit destination/provider policy and original custody. No Agent rebind or implicit source omission. |
| Broader interrupted effects and recovery | Reconcile original journal/Run hazards and actual physical/provider proof. Marked exact Git partial/scratch recovery and native artifact recovery exist; ambiguous/unmarked/modified effects remain Unknown. Do not fabricate terminal evidence or prune foreign artifacts. |
| Remaining Vault / provider authority | Persistent provider configuration, actual scoped broker/socket/ephemeral-file/other env integration; provider-held revocable proof through use. Existing signing and finite/interactive projection already implemented. |
| Protected metadata and host RPC exposure | Implement sealed §18/§25/§28–29 using original host Port/constructor/ACL/task, checkpoint/Sandbox/Vault owners; replay first, bounded metadata, current independent disclosure; no extra restore constructor or raw public source locators. |
| Registry dependency closure | Only remove/replace SourceDriver/Vault/Sandbox definitions after owner enumeration and complete durable compatibility/recovery dependencies. Compose final registry in Phase 5, not a parallel catalog. |
| Phase 3 acceptance | Actual grouped production admission/provisioning/containment/recovery and public surface qualification; keep phase unchecked until these pass. |
| Phase 4 | Unified Agent lifecycle, staged inputs, Jobs cursor/high-water/tree/ancestor fencing, exact control/wait/revision semantics using existing primitives. |
| Phase 5 | Compose typed leaf registries and scoped context/state/views/hooks into final atomic ExtensionRegistry. |
| Phase 6 | Dynamic Process Extensions, scoped callbacks, reload/failure, TS/JS SDK over the same original Process owner. |
| Phase 7 | Contract compatibility only after drain/restart and real cross-repo Rust/Nix qualification; repin/publish separately only if authorized. |

The detailed new and historical ledgers below explicitly retain limitations at
each checkpoint; later entries supersede earlier "pending" statements about
the same implemented cut. Do not use an old checkpoint's limitation as a reason
to reimplement completed work.

## 7. Validation and blockers at this handoff

Latest original durable validation job completed (exit 0), recovered after the
interrupted turn. Independently verified the resulting signed implementation
commit 2b4fac3, expected parent and clean owned paths.

| Gate | Actual result and scope |
|---|---|
| Shared Process | 8/8 unit tests, doc target passed, minimum-containment refusal |
| Adapter | 258/258 library tests, prepared fenced/unfenced containment/custody |
| Host | 16/16 all-feature library; real original source Process refusal and full Git/native lifecycle |
| Source-effects-only Host | 2/2 focused source-effect tests (not whole native-only library) |
| Strict affected Clippy | Passed, including workspace compilation gates as recorded in current handoff |
| Workspace | All targets/all features check passed |
| Formatting / diff | Scoped checks passed |
| Git | 33/33 repository tests at immediately prior affected checkpoint f3a7535; no rerun in minimum containment cut |
| Store | Earlier combined 239/244, five recorded legacy failures; not rerun in latest cut |

Seven ENOENT child-spawn failures in the first-source attachment broad run
were due to an overlapping focused rebuild replacing the test executable;
stable-executable coordination 24/24 passed. The stronger alias gate required
one checkpoint and two Host fixture updates; those retests passed. Report
combined coverage as combined, not one all-green run. The five remaining Store
legacy failures: retired Job subscription in Agent shell, v38 principal
downgrade, v35 remote-start downgrade, remote-view reconnect and v34
remote-view downgrade. Do not weaken intended cutover to appease old tests.
Prior adapter ACK suffix assertion fixed with actual finite Job provenance;
full adapter suite now green. Real Bubblewrap worker-retirement and
Windows-native Process runtime qualification remain deferred. No claim of
strong Linux containment, production source-aware Actor dispatch or full
Phase-3 completion. Existing test coverage uses real Git operations and grouped
fault boundaries; fixture-only journal setup is not production admission.

The original user preference is to keep evidence practical: run relevant
strict gates and focused real regressions, don't repeat unrelated suites merely
for another pin. Record meaningful failures rather than hide or over-engineer.

## 8. Exact subsequent signed implementation chronology

The following 24 entries cover every first-parent commit between the previous
comprehensive documentation checkpoint `c5104dbb0fbffb3a24ccf0d0a11d454e05eac47e`
and the verified implementation checkpoint `2b4fac33d8345f284ecfd3e0585f332c72037dc6`.
Their detailed notes are taken from the actual committed CURRENT_HANDOFF record,
grouped by commit, with exact owned changed paths from Git. Read an entry's
actual diff and tests for implementation detail. The preceding complete history
and original designs are preserved in Appendix A, with the historical source
references. For any commit use `git show --stat <sha>`, `git show <sha> -- <path>`
and `git show <sha>:.agents/docs/CURRENT_HANDOFF.md`. No synthetic evidence
ledger is required.

### 123d1e7 — Compose fenced Git checkpoint restore

Commit: `123d1e7843aba0bbd8642be161837fcb44e41140`. Changed paths: `.agents/docs/CURRENT_HANDOFF.md`, `.agents/plans/dl200-unified-jobs-agent-events-2026-11-20/TODO.md`, `crates/aw-git/src/source_driver.rs`, `crates/aw-git/src/source_driver/restore.rs`, `crates/aw-host/src/lib.rs`, `crates/aw-host/src/source_checkpoint.rs`.

Concrete captured-source Git checkpoint restore now composes the registered
`GitSourceDriver` with the existing Store owners in
`aw-host::source_checkpoint::GitCheckpointRestoreHost` (git-source-effects).
Fresh restore replays Applied before selecting layout or asking for authority;
otherwise the trusted host supplies an inert layout and one live, independent
whole-set `GitRestoreFence` covering current disclosure, repository
administration/retention, destination isolation and physical/provider authority.
The driver checks approved canonical checkout and parent identities, exact
anchor/descriptor locations, and refuses ambient ancestor discovery. All named
locations must match the captured SourceSet, without overlapping destinations
or origins. Plan read-only, then use the original durable Prepared receipt
and source barrier before worktree effects. The actual host fence remains
held through driver revalidation, fresh Agent/Sandbox/history/optional initial
task/Applied publication and cleanup settlement. A saved fence handle, directory
pin or Git worktree lock is not authority. Explicit resume freshly authorizes
and inspects the original descriptors only; no blind retry, replan or new
candidate. Explicit abandon invokes exact Git candidate release under current
cleanup authority through Rejected, with Applied protected. No new schema,
registry, execution ledger or Agent-to-Sandbox rebinding.

One grouped disk regression captures two dirty Git sources via the ordinary
Store owners, rejects incomplete approval before effects, aborts final
publication, reopens the Store, refuses a different destination, resumes the
original materializations with a live guard held through publication, replays
Applied and abandons a second unpublished candidate. Both original HEADs
and indexes remain unchanged. Host **16/16**, Git **32/32**, Store checkpoint
owner **4/4**; strict Host/Git all-target/all-feature Clippy, workspace all-target/all-feature
check, scoped rustfmt and diff-check green. This is a trusted blocking host composition seam, not production
authority provisioning or RPC admission; the embedding authority owner must
supply the real physical/provider fence and ensure cross-Store/alias exclusion.
Only captured Git SourceSets are supported here; effectful baseline, mixed
driver coordination and arbitrary partial/scratch cleanup remain separate.
Source-bearing Agent/Turn admission stays held.

### 188fb94 — Compose fenced Git Sandbox retirement

Commit: `188fb9410dc761a72e3c9268d009854f824d24ba`. Changed paths: `.agents/docs/CURRENT_HANDOFF.md`, `.agents/plans/dl200-unified-jobs-agent-events-2026-11-20/TODO.md`, `crates/aw-git/src/source_driver/restore.rs`, `crates/aw-host/src/source_checkpoint.rs`.

Managed closed-Sandbox Git retirement now composes the original Store
`sandbox_reconcile_closed_sources` and Applied restore-provenance lookup with
`GitCheckpointRestoreHost::reconcile_closed_sandbox`. The independent whole-layout
`GitRestoreFence` covers exact original source/parent identities and physical
cleanup authority through the existing settlement transaction. Shared driver
checks bind the approved origin/target and retained binding to the original
descriptor even after checkpoint-anchor release. Only the complete unchanged
initial Git binding set is supported; changed generations, mismatched locations
and overlapping destinations refuse. Support one managed checkout root or a
private directory whose direct children are exactly the managed checkout
locations, with cwd contained in the root. Foreign entries refuse before any
removal. Exact driver release proves each worktree/registration absent, then
the entire root must be absent or empty under the live fence. No parent removal,
unrelated-file deletion, broad prune, shared backing GC or new cleanup ledger.
Partial cleanup keeps the original full binding set and layout reservation;
reconcile only that custody, including after restart and a lower admission
limit. Already released Sandboxes replay without another authorization or probe.
The extended grouped Host regression uses two real dirty Git restores, actual
checkpoint retention release, normal Agent/queue/Sandbox close, wrong location
and foreign file refusal, real partial cleanup with later user work preserved,
and exact recovery/replay. Host **16/16**, Git **32/32**, strict affected
all-target/all-feature Clippy, workspace all-target/all-feature check and scoped
fmt/diff passed. Production physical/provider fences remain supplied
by the embedding authority owner; arbitrary layouts, changed bindings, mixed
drivers and general partial/scratch cleanup are not promoted.

### e1fb670 — Restore versioned baselines through Prepared custody

Commit: `e1fb6709f7dd9bd9a7aa75a65a6c49b8945468d5`. Changed paths: `.agents/docs/CURRENT_HANDOFF.md`, `.agents/plans/dl200-unified-jobs-agent-events-2026-11-20/TODO.md`, `crates/aw-host/src/source_checkpoint.rs`, `crates/aw-store/src/checkpoint_owner.rs`, `crates/aw-store/src/checkpoint_owner/restore.rs`, `crates/aw-store/src/construction_receipt.rs`, `crates/aw-store/src/lib.rs`.

Effectful versioned baseline restoration now uses the original Prepared restore
constructor, source barrier, encrypted initial-task custody and atomic publication.
`CheckpointRestoreLayout` distinguishes independently selected retained destination
versions from the historical checkpoint SourceSet. The original receipt stores the
exact baseline anchors once as operation inputs, not checkpoint history or a second
source owner. Explicit None accepts required or ephemeral versions; empty Auto
accepts only ephemeral versions. Neither can substitute captured sources. Bounds,
canonical names and registered schemas are checked before driver preparation;
startup compatibility and recovery use the original materialization inputs.
`GitCheckpointRestoreHost::restore_versioned_baseline` shares the existing replay-first,
fenced execution/inspection/publication path; resume and abandon need no new route.
The public result preserves original history coverage, the checkpoint remains empty,
and source-bearing admission stays held. A new claim must fit the existing receipt
encoding bound with room for its terminal outcome. No migration or new ledger.
The grouped Host regression uses independently selected already-retained dirty Git
versions; checks captured-source/empty-Auto refusal, failed publication with task,
history retention, missing-driver restart, exact resume and replay, and task-free
ephemeral Auto abandonment. Host **16/16**, checkpoint owner **4/4**, construction
receipt **1/1**, strict affected all-target/all-feature Clippy, workspace
all-target/all-feature check and scoped fmt/diff passed.
Production baseline selection and retention authority
remain the embedding host's responsibility; creating a new version/snapshot or
unversioned baseline assets is not implemented by this slice.

### ec3a45b — Compose fenced Git checkpoint capture and retirement

Commit: `ec3a45b16a4fb9025f0ef733fe87f808bc5e21ac`. Changed paths: `.agents/docs/CURRENT_HANDOFF.md`, `.agents/plans/dl200-unified-jobs-agent-events-2026-11-20/TODO.md`, `crates/aw-git/src/source_driver.rs`, `crates/aw-git/src/source_driver/restore.rs`, `crates/aw-host/src/source_checkpoint.rs`, `crates/aw-host/src/source_checkpoint/capture.rs`.

Concrete fenced Git checkpoint capture and retention reconciliation now compose
`GitCheckpointCaptureHost` with the same registered driver and original Store
Prepared/replay/inspection/publication/abandonment owners. `GitSourceLocation`
records exact named independently approved checkout identity. Shared checkout pin
verification refuses noncanonical paths, changed directory identity and ambient
ancestor discovery before Git probes; approved capture planning reuses the same
read-only driver planner. The whole selected set and original descriptor/binding/
checkpoint identities are checked before first effects and on recovery. New capture
replays before approval and runs only after Prepared; resume inspects only, while
abandon conditionally releases exact unpublished retention. Immutable Git commit
content does not imply immutable authority or retention: the actual independent
`GitSourceFence` remains held through the Store commit. Logical retirement remains
`checkpoint_delete`; `reconcile_retired` checks the exact full retained anchor set
against approved Git repositories and holds that same authority through existing
Store settlement, including failure. Already absent refs may reconcile; no broad
prune, backing GC or worktree removal. No new Store owner, schema or ledger.
The existing grouped two-source Host lifecycle regression now uses this host
instead of hand-composing capture callbacks: incomplete approval, failed capture
publication, restart, wrong location, exact resume/replay, separate abandoned
capture, retention deletion followed by failed Store settlement, and exact retry
of reconciliation with absent refs. Restore, baseline and closed-Sandbox recovery
remain in that same fixture; original HEAD/index unchanged. Host **16/16**,
Git repository **32/32**, strict affected all-target/all-feature Clippy, workspace
all-target/all-feature check and scoped fmt/diff passed. Production authority
provisioning and arbitrary scratch cleanup remain explicitly open.

### eaf4b47 — Own Agent Vault grants and fenced signing broker

Commit: `eaf4b47d5578cb764cd66c4bd38edadaa3c6f2ef`. Changed paths: `.agents/docs/CURRENT_HANDOFF.md`, `.agents/plans/dl200-unified-jobs-agent-events-2026-11-20/TODO.md`, `crates/aw-agent-core/src/lib.rs`, `crates/aw-agent-core/src/vault_provider.rs`, `crates/aw-store/migrations/059_vault_grants.sql`, `crates/aw-store/src/checkpoint_owner.rs`, `crates/aw-store/src/construction_receipt.rs`, `crates/aw-store/src/lib.rs`, `crates/aw-store/src/sandbox_owner.rs`, `crates/aw-store/src/sandbox_owner/grants.rs`, `crates/aw-store/src/vault_grants.rs`, `crates/aw-store/src/vault_signing.rs`.

v59 owns named Agent VaultGrant references only in `agent_vault_grants_current`.
Final `VaultProviderRegistry` uses the existing staged publication and typed native
implementation custody; registration advertises projection kinds, not authority.
Agent Manage + current independent provider attach guard + exact Agent rev govern
attach/replace. One Agent rev advance mints a unique grant generation; no-op is
idempotent, null removes even after close. Actor stable identity, existing access
generation, exact entry/projection/scope, provider authority generation and original
Store restore scope are checked; no secret bytes or key locator in Agent metadata.
Metadata lists are bounded and redacted, require independent binding-metadata authority,
and do not assert provider availability from saved evidence. No implicit Vault grant
copy on shared Sandbox, history/ACL inheritance or checkpoint restore.
Concrete `SigningVaultProvider` uses the existing SecretStore implementation under a
provider-owned private root, registered Broker projection and explicitly provisioned
dedicated signing keys. `with_vault_broker` is a trusted local synchronous consumer
boundary, not model dispatch: the real provider read guard and original Store writer
transaction span exact grant/actor/entry/scope/admission validation and the bounded
domain-separated HMAC operation. No raw secret read API, arbitrary target or Process
projection. Rotation/revocation govern future use without Agent fanout; provider
restart requires new independent authorization (fresh authority identity). Provider
configuration/key lifecycle and root maintenance remain host-owned, not backed up or
restored with Agent grants; failed key deletion does not undo factual withdrawal.
Grouped real SecretStore regression covers populated v58->59 migration, signing,
registered definition/subject checks, independent attach authority, ACL broadening,
Store reopen, provider rotation/restart, non-inheritance, held admission and closed
cleanup. Four existing source-owner migration fixtures now simulate v59 downgrade
correctly and check the current schema constant. Final focused Vault **1/1**,
checkpoint **4/4**, construction receipt **1/1**, Sandbox **4/4**, Host **16/16**,
strict affected all-target/all-feature Clippy, workspace all-target/all-feature
check and scoped fmt/diff passed. The one broad default-feature Store lib run
was **235/244** before the
four v58 assertion corrections; all four now pass in the focused rerun. Five
unchanged legacy fixture failures remain: Agent shell invokes the disabled legacy
Job Event subscription; v38 principal downgrade drops referenced tables; v35
remote-start downgrade leaves agent_state_current; v34 remote-view downgrade
leaves policy_admission_current; remote-view reconnect asserts obsolete v35.
The new migration adds no domain-principal dependency and changes none of those
owners. Full suite not claimed green or rerun on the corrected tree; parent build
was not rerun. Do not repair unrelated owners as part of this checkpoint.

### cdb197a — Fence Process launch and project scoped Vault proof

Commit: `cdb197a0f6f3ef7c7f84d61ea734209e774d3c11`. Changed paths: `.agents/docs/CURRENT_HANDOFF.md`, `.agents/plans/dl200-unified-jobs-agent-events-2026-11-20/TODO.md`, `crates/aw-host/src/source_process.rs`, `crates/aw-process/src/lib.rs`, `crates/aw-process/src/linux_spawn.rs`, `crates/aw-store/src/lib.rs`, `crates/aw-store/src/sandbox_owner.rs`, `crates/aw-store/src/sandbox_owner/effects.rs`, `crates/aw-store/src/sandbox_owner/effects/journal.rs`, `crates/aw-store/src/source_barrier.rs`, `crates/aw-store/src/vault_grants.rs`, `crates/aw-store/src/vault_signing.rs`, `crates/aw-tools-adapter/src/process.rs`.

Process-level derived Vault proof projection now composes the original
`PreparedSandboxEffect`/ToolStarted claim, exact source lease set, current Sandbox
and ToolBinding authority, registered SigningVaultProvider and current named Env
VaultGrant. `SandboxEffectLaunch` is an owned one-shot revalidation boundary, not
new admission or settlement ownership. The lane rechecks the original intent,
source bindings, writer and complete held leases; the common Vault check verifies
exact grant/actor/access/Store/provider generations. Its synchronous read-only
IMMEDIATE transaction and live provider/tool guards cover OS spawn and scope
attachment. `SpawnControl::new_fenced` and `SpawnOnce` are Agent-neutral,
opt-in; the original Process retains all factual launch results. Cancellation and
absolute deadline are checked again before OS spawn. Driver pins stay held through
launch/attachment; a refused unused token is definite no-spawn. No second Process,
ledger, durable proof or schema change. Ordinary launch uses the same spawn/attach
helper without allocating a launch fence. `start_source_process_with_vault` selects
one explicitly authorized provider-defined integration, `AW_VAULT_SIGNING_PROOF`:
a domain-separated HMAC over length-framed Store ID/generation, exact Agent/actor,
binding/entry/scope, original effect ID, grant revision and bounded challenge.
The key remains encrypted in the provider backend; only the derived proof reaches
the approved child environment. Explicit or ambient reserved-name collisions refuse;
no arbitrary model target, generic credential/env read or retroactive revocation.
The consuming trusted driver must actually support the reserved integration and
isolate its child; this is not general Bubblewrap realization or a relying-service
freshness/expiry protocol. The original grouped source Process fixture validates
stale rotated grant refusal, collision refusal and real proof-bearing child with
ordinary ToolFinished/source settlement (held source association remains fixture-only).
Process regression exercises cancellation during the final fence. Final Process
**7/7**, adapter Process **27/27**, Vault **1/1**, Sandbox **4/4**, Host **16/16**,
strict affected all-target/all-feature Clippy, workspace all-target/all-feature
check and scoped fmt/diff passed. Linux runtime qualified; no Windows-native
runtime or production containment claim. The earlier broad Store failures remain
recorded above, not rerun here. No new production source admission, raw key
projection, socket/file delivery or public RPC.

### 63417f3 — Recover interrupted source custody through original Turn

Commit: `63417f31614b622c880270a155c18af134d782c3`. Changed paths: `.agents/docs/CURRENT_HANDOFF.md`, `.agents/plans/dl200-unified-jobs-agent-events-2026-11-20/TODO.md`, `crates/aw-host/src/source_process.rs`, `crates/aw-store/src/lib.rs`, `crates/aw-store/src/sandbox_owner.rs`, `crates/aw-store/src/sandbox_owner/effects.rs`, `crates/aw-store/src/sandbox_owner/effects/journal.rs`, `crates/aw-store/src/sandbox_owner/source_bindings.rs`, `crates/aw-store/src/source_compatibility.rs`.

Interrupted source-effect custody recovery now reuses the original settled Run's
immutable Turn projection when ToolFinished is absent. `SandboxToolTerminalRef`
distinguishes the actual numeric ToolFinished sequence from the original interrupted
Turn node; release facts retain only that closure identity and the factual physical
outcome, with existing numeric receipt encoding unchanged. The exact original call,
effect, execution site, Interrupted status, absent output and unique membership are
verified against the settled non-completed Run result. Running or pending-attachment
state is not closure; exact settled attachment conflict is supported. No new ToolFinished, inferred Process exit,
second journal or Run-hazard acknowledgement. Current external disclosure and
permanent physical quiescence/no-start proof are still independently required;
Unknown retains the original complete source claims. The existing release transaction
advances Sandbox rev once for settled write-capable effects, with lookup-only replay.
Exclusive owner startup compatibility permits held source-bearing unresolved Runs
only when each such Run has original journal-linked source custody for its exact
Agent/Sandbox and Store scope. Original Store recovery settles the Run; compatibility
never authorizes a new effect. Direct/staged backup validation remains quiescent-only,
open admission/unowned associations remain denied, and missing SourceDriver stays
recovery-required before physical inspection. Extended existing grouped Process
regression exercises loss before ToolFinished, exclusive Store reopen, Unknown,
missing-driver refusal and exact interrupted custody release without changing original
journal/Turn or broader inspection hazard. Terminal-linked recovery and lookup-only
replay across degraded reopen remain supported. Final Sandbox **4/4**, checkpoint
**4/4**, source barrier **1/1**, Host **16/16**, strict affected all-target/all-feature
Clippy, workspace all-target/all-feature check and scoped fmt/diff passed. Earlier
broad Store failures remain recorded, not rerun. Production physical proof acquisition
and whole-Run hazard reconciliation are distinct.

### bf8a536 — Retain source custody through native worker settlement

Commit: `bf8a536b6e738ee26d4f42130217b1966991a173`. Changed paths: `.agents/docs/CURRENT_HANDOFF.md`, `.agents/plans/dl200-unified-jobs-agent-events-2026-11-20/TODO.md`, `crates/aw-host/src/source_filesystem.rs`, `crates/aw-host/src/source_process.rs`, `crates/aw-store/src/checkpoint_owner/capture.rs`, `crates/aw-store/src/checkpoint_owner/restore.rs`, `crates/aw-store/src/construction_receipt.rs`, `crates/aw-store/src/sandbox_owner/effects.rs`, `crates/aw-store/src/sandbox_owner/effects/journal.rs`, `crates/aw-store/src/source_barrier.rs`.

Native filesystem physical completion now belongs to the actual blocking worker,
not the async result awaiter. The existing non-cloneable `SourceMutationBarrier`
owns one cheap SessionStore reference; `SandboxEffectLease` uses that same Store
owner rather than a second reference. No new lease type, registry, journal or schema.
`PreparedSandboxEffect::admit_with_authority` uses the original admission/claim
transaction and transfers capability, live policy and owned lease together; existing
async Process handoffs and checkpoint custody reuse that owner. The concrete native
worker records its original positive quiescence or Unknown before it releases the
live authority and returns. Dropping the awaiter no longer drops worker settlement
custody or the Store owner. Caught executor panic is Unknown, never inferred success;
actual process loss or failed physical proof commit still leaves unresolved custody.
The grouped native Host regression pauses an actual staged write through the existing
artifact reservation seam, drops its awaiter and verifies live source exclusion and
withdrawal waiting on the real worker. The worker completes, records its proof and
releases authority; the original journal recovers an Interrupted Turn after reopen
and consumes that proof without external reinspection or rewriting the tool receipt.
Ordinary ToolFinished/missed-hook recovery and Git exclusions remain exercised.
Final source barrier **1/1**, construction receipt **1/1**, checkpoint **4/4**,
Sandbox **4/4**, Host **16/16**, strict affected all-target/all-feature Clippy,
workspace all-target/all-feature check and scoped fmt/diff passed. Earlier broad
Store failures remain recorded, not rerun. This is native-worker completion,
not arbitrary Process containment, crash-time
private artifact cleanup or automatic whole-Run hazard acknowledgement. The source
bearing association remains fixture-only. Shared barrier/result API no longer needs
borrow lifetimes, allowing other trusted workers to retain the real owner.

### a9b0eaf — Fence ordinary Process launch and retain finite worker settlement

Commit: `a9b0eaf8c4540fb8490bde5f7e47bdc1c9039891`. Changed paths: `.agents/docs/CURRENT_HANDOFF.md`, `.agents/plans/dl200-unified-jobs-agent-events-2026-11-20/TODO.md`, `crates/aw-host/src/source_process.rs`, `crates/aw-store/src/sandbox_owner/effects.rs`.

Ordinary source Process launch now uses the same actual OS spawn/attachment
fence as the Vault projection. `SandboxEffectLaunch::with_source_authority`
reuses the exact original intent, binding/grant/writer observations, complete lease
pin and live ToolBinding/source authority transaction; Vault adds its independent
projection check inside that same boundary. Revoke/regrant after initial claim
cannot authorize the old launch. `admit_with_launch_authority` transfers the
original launch and settlement custody to the real worker. `run_source_process`
is a trusted finite noninteractive consumer of the same PipeProcess owner:
its local result-await cancellation token does not cancel the parent Turn, and
loss of the awaiter cannot abort the original wait/stop/reap and proof settlement.
Return the factual Process receipt (or definite/uncertain launch refusal) separately
from the source proof result. Positive proof is recorded before ordinary ToolFinished
release; no receipt is fabricated if the result is lost. Proof refusal/panic leaves
Unknown custody. A known exit/group scan alone is not proof; the reviewed driver
must independently establish permanent source quiescence. Existing interactive and
Vault start APIs still return explicit custody, not automatic terminal settlement.
Grouped Process regression exercises grant revoke/regrant between claim and spawn,
no-start proof settlement, actual successful terminal with refused source proof,
and dropped awaiter after a real fixed single-child workload enters; it observes
cancellation and durable quiescence, reopens the interrupted Run and reuses the
proof without rewriting history or acknowledging broader hazards. Sandbox **4/4**,
Vault **1/1**, Host **16/16**, strict affected all-target/all-feature Clippy,
workspace all-target/all-feature check and scoped fmt/diff passed. Earlier broad
Store failures remain recorded, not rerun. No schema, second Process/Job owner
or source-bearing admission change. Runtime loss and failed
proof commit still require reconciliation; production containment remains separate.

### faa6436 — Recover marked Git private-index scratch custody

Commit: `faa64366d6c60c7ad46042b276d488332a6040ac`. Changed paths: `.agents/docs/CURRENT_HANDOFF.md`, `.agents/plans/dl200-unified-jobs-agent-events-2026-11-20/TODO.md`, `crates/aw-git/src/source_driver.rs`, `crates/aw-git/src/source_driver/restore.rs`, `crates/aw-git/src/source_driver/tree.rs`, `crates/aw-git/tests/repository.rs`, `crates/aw-host/src/source_checkpoint.rs`, `crates/aw-host/src/source_checkpoint/capture.rs`.

Git capture and dirty restore now share explicit private-index scratch custody.
The original Prepared descriptor still owns the operation. `PrivateIndexes` creates
its private directory once and, on platforms with verified private files, syncs a
small sibling ownership marker containing the prepared identity and exact parent/
directory physical identities before Git writes any index. This is external artifact
ownership evidence only, not a new operation ledger, grant or completion record.
Successful execution explicitly removes the known scratch files and directory before
publication/retention; failed subprocesses leave custody for authorized recovery, not
recursive Drop cleanup. Read-only inspection and final revalidation require both
scratch and marker absent. Abandonment of unpublished capture/restore verifies the
original descriptor and exact repository, reconciles only the protected namespace's
known regular single-link index/lock files, syncs removal before retiring the marker,
and reuses the existing conditional ref or exact worktree cleanup. Replaced directory,
foreign content, malformed/missing marker, unaccounted alias or still-live Git writer
is not deletion authority. The independent host must guarantee the original namespace
remained protected and exclude surviving writers; this is not cryptographic protection
against hostile same-UID code. The pre-marker creation gap, legacy unmarked scratch,
partial/changed checkout and unsupported private-file platforms remain conservative
Unknown. No descriptor/schema or dependency change. Existing grouped real Git
capture/restore regressions inject failure after an actual private-index write or
checkout, verify refusal of same-mode replacement and foreign entries, preserve the
real HEAD/index/files, and settle the exact marked scratch through original abandonment.
Final Git repository **32/32**, Git library and doc tests, Host **16/16**, strict
Git/Host all-target/all-feature Clippy, workspace all-target/all-feature check and
scoped fmt/diff passed. Earlier broad Store failures remain recorded, not rerun.

### 11ad45f — Recover exact-subset unpublished Git materializations

Commit: `11ad45f9df64bcb3d4d4f50dc657058eee5fbaf0`. Changed paths: `.agents/docs/CURRENT_HANDOFF.md`, `.agents/plans/dl200-unified-jobs-agent-events-2026-11-20/TODO.md`, `crates/aw-git/src/lib.rs`, `crates/aw-git/src/source_driver/restore.rs`, `crates/aw-git/src/source_driver/tree.rs`, `crates/aw-git/tests/repository.rs`, `crates/aw-host/src/source_checkpoint.rs`.

Unpublished partial Git restore abandonment now uses the shared physical tree
verifier. Original locked detached registration, exact parent/repository and base
index, absent unresolved index lock and independent protected private-destination
custody remain prerequisites. Enumerate bounded actual namespace without following
links or depending on Git's untracked enumeration: every directory is an expected
ancestor or empty unchanged gitlink, every leaf belongs to the captured tree, and
missing leaves are permitted only for unpublished abandonment. Partial files must
match raw captured blob bytes; complete trees retain existing Git normalization and
mode semantics. Complete publication/revalidation and published retirement still
require the entire captured tree. Unexpected empty directories, ignored content,
changed bytes/types, nonempty gitlinks, invalid index and uncertain registration
remain fenced. Reuse existing exact worktree removal, scratch reconciliation and
Prepared release; no new descriptor, schema, effect or replay. Host must guarantee
the private candidate stayed unpublished/protected and exclude surviving writers
and unaccounted aliases. Legacy unmarked scratch, truncated/converted partial file
content without exact byte proof and ambiguous registration remain Unknown.
Grouped real Git regression checks actual partial checkout from captured index,
changed leaf/foreign empty directory refusal, exact abandonment/replay (including
after anchor retirement), and refusal of missing leaf on published retirement.
Final Git repository **32/32**, Git library/doc tests, Host **16/16**, strict
Git/Host all-target/all-feature Clippy, workspace all-target/all-feature check and
scoped fmt/diff passed. The initial focused run reached an obsolete fixture assertion
expecting the partial candidate to remain; updated the assertion and retained replay
after anchor retirement. Earlier broad Store failures remain recorded, not rerun.

### 8e3688c — Verify source-free layout before final source detachment

Commit: `8e3688c1346c1d318ae88c304136f73d2225046f`. Changed paths: `.agents/docs/CURRENT_HANDOFF.md`, `.agents/plans/dl200-unified-jobs-agent-events-2026-11-20/TODO.md`, `crates/aw-git/src/source_driver.rs`, `crates/aw-host/src/source_checkpoint.rs`, `crates/aw-host/src/source_git.rs`, `crates/aw-store/src/sandbox_owner/grants.rs`, `crates/aw-store/src/sandbox_owner/source_bindings.rs`.

Metadata-only final source detachment now uses the original `sandbox.sources.set`
mutation owner. Trusted `sandbox_sources_detach_final` is its final-null specialization,
not another RPC or durable operation. Exact sole binding, Project writer, open Sandbox,
CAS, no retained Agent binding or known shared open layout, complete source-set
exclusion and legacy run/hazard quiescence precede physical verification. The original
immediate transaction holds the independently approved verifier guard through commit.
`source_git::detach_final_source` uses the actual registered Git driver, an independent
whole-source fence and approved `GitSourceFreeLayout`. Existing cwd/root must be the
same canonical private empty directory, disjoint from the exact old checkout and Git
administration/backing directories by path and identity. Host must exclude aliases,
mounts, other writers and ambient source mappings; pins are not authority. No delete,
remount, changed layout, Agent admission/rebind or additional receipt. Normal unverified
final removal still refuses. Exact current-rev empty no-op skips verification, stale
rev conflicts, reattach mints a fresh binding generation. First-source attachment also
checks exact shared cwd/root reservations. Existing grouped Store/Host regressions
cover refusal for retained Agent, live source custody, shared layout, stale rev,
wrong physical identity and nonempty root; real detach and reattach leave Git HEAD,
index and files unchanged. Final Sandbox **4/4**, Git repository **32/32**, Git
library/doc tests, Host **16/16**, strict affected all-target/all-feature Clippy,
workspace all-target/all-feature check and scoped fmt/diff passed. Earlier broad
Store failures remain recorded, not rerun. This is only the already-source-free
layout case; actual materialization removal/replacement still requires Prepared physical effects. Lower
017 mount/Bubblewrap convergence remains frozen and untouched.

### 35d1d3f — Compose named multi-source native realization

Commit: `35d1d3f5059e9a23d7eecceecdb195d7a926be3a`. Changed paths: `.agents/docs/CURRENT_HANDOFF.md`, `.agents/plans/dl200-unified-jobs-agent-events-2026-11-20/TODO.md`, `crates/aw-host/src/source_approval.rs`, `crates/aw-host/src/source_filesystem.rs`, `crates/aw-host/src/source_git.rs`, `crates/aw-host/src/source_process.rs`.

Multi-source native filesystem realization extends the original live approval,
registered NativeFilesystemDriver and SourceFilesystemRoute rather than creating
another policy/execution owner. NativeSourceApprovalSpec now carries the exact
relative-path base and bounded named NativeSourceDirectorySpec set (including each
root's original private-artifact registry). One read guard owns the full canonical
approval and actual pins; revoke waits for the admitted worker. Original whole-root
single-source physical/policy encoding is retained; disjoint named direct children
use a framed whole-set digest. No parent/ambient capability for child layouts.
NativeSourceRoot is a reusable physical observation plus effective binding, not
an authority. ApprovedSourceLayout pins the exact narrowed set through the original
CapabilitySet backend, checks canonical root and object identity, rejects duplicates,
and is compared against the complete actual effect grant and Sandbox layout before
admission. Whole-root grants remain forbidden on a multi-binding Sandbox. Git resolver
checks current Store policy and exact named binding set before inspecting each approved
checkout, retains all repository pins until capability construction, and excludes Git
administration across the selected roots (rejects roots overlapping administration).
Read effects narrow all roots to RO; mutating effects expose only the permitted modes,
require at least one writable source, and claim every exposed source including RO roots.
No arbitrary nested/root mapping, implicit ambient parent access, lower mount changes,
new source-bearing admission or new persistence. Physical alias/mount/external writer
exclusion remains independent host authority. Updated the unreleased host approval
constructor and resolver to the common set form; no parallel single-root executor.
Grouped existing native regression uses actual sibling Git checkouts (generic native
variant without Git), verifies mixed RO/RW ceilings, denial of parent/unapproved sibling,
Git administration and escaped path, per-root source barriers and dropped-await worker
settlement/recovery through original Turn. Final non-Git native **1/1**, Host
**16/16**, strict Host all-target Clippy with all features and source-effects-only,
workspace all-target/all-feature check and scoped fmt/diff passed. Earlier broad
Store failures remain recorded, not rerun. Existing single-root physical encoding
remains compatible; general multi-source Process containment and host provisioning
still open.

### 9ce306e — Recover durable native artifacts through original source custody

Commit: `9ce306ed9f8ed740dc84f5fcc35487255f4b9656`. Changed paths: `.agents/docs/CURRENT_HANDOFF.md`, `.agents/plans/dl200-unified-jobs-agent-events-2026-11-20/TODO.md`, `crates/aw-host/src/source_approval.rs`, `crates/aw-host/src/source_filesystem.rs`, `crates/aw-host/src/source_git.rs`, `crates/aw-host/src/source_process.rs`, `crates/aw-tools-adapter/src/native_filesystem.rs`, `crates/aw-tools-adapter/src/private_artifacts.rs`.

Durable native artifact custody composes the existing adapter FileStore, registry
cache and lower exact private-artifact owner, not another ledger. A bounded private
`.source-owned-v1` namespace discriminator selects deferred source-owner recovery;
legacy ambient open refuses that same persistent namespace (including after cache
loss), and a source opener cannot adopt nonempty unmarked ambient records. Original
FileStore root digest/record format remains unchanged. `open_source_artifacts`
provisions in separately protected, canonical disjoint private state; recovery-only
`reopen_source_artifacts` requires the existing marked namespace. Missing or unsupported
state cannot become empty/volatile custody. Opening never reconciles source files.
`NativeSourceDirectorySpec::durable` composes the actual artifact registry with trusted
approval; custom providers can still supply the original Registry contract. Native
worker keeps the narrowed ApprovedSourceLayout through completion and checks that
writable private-artifact records are retired before recording positive source proof.
A factual successful ToolOutput survives unresolved artifact custody (Unknown).
`GitNativeSourceResolver::recover` uses the original journal-linked recovery owner,
typed registered native driver, original trusted-host filesystem intent, exact
claimed named roots, independent quiescence/namespace guard and the actual registered
Git driver/pins. Normal preparation and recovery share Git administration exclusions;
recovery refuses unexpected RO records or records overlapping excluded administration.
No arbitrary source file deletion, replay, replacement effect, new journal receipt or
Run-hazard acknowledgement. The original lower artifact reconciler uses exact durable
records; all writable records must retire before source release. Independent physical
and provider authority stays held through settlement, including failure. The host
must know the actual original durable artifact state namespace and exclude all surviving
workers, aliases and external writers; marker/empty registry alone is never quiescence,
no automatic policy reconstruction or proof from a wrong pre-provisioned namespace.
Unsupported private-file platforms remain denied; lower mount convergence unchanged.
Grouped adapter regression drops/reopens the actual durable registry, refuses legacy
automatic cleanup and reconciles an exact stage record. Existing native regression
now uses real durable namespaces and actual mutation lock instead of test-only
pausing Store. Under original source custody it simulates an interrupted Stage
finalization, verifies successful ToolFinished with Unknown custody, missing namespace
refusal, exact cleanup preserving unowned lookalikes and target contents, and terminal
replay. Existing detached worker/reopen settlement remains exercised. Final artifact
owner **8/8** (also green within adapter library run), non-Git native **1/1**, Host
**16/16**, strict Adapter/Host all-target/all-feature Clippy, source-effects-only Host
Clippy, workspace all-target/all-feature check and scoped fmt/diff passed. Broad
adapter library **254/255**: unchanged `job_tools::tests::skipped_node_read_does_not_wait_for_sibling`
fails the `finished.content.ends_with(" unchanged ack=all released=true")` assertion
both in the full run and isolated rerun. Parent baseline not rerun; do not claim this
failure pre-existing or the adapter suite fully green. Previously recorded Store
failures not rerun. This does not claim a real process crash at every boundary or
production Bubblewrap containment.

### 8efc5dc — Provision native approvals from exact Store source bindings

Commit: `8efc5dc95827423f862b9f3f6a379a7c55d2585e`. Changed paths: `.agents/docs/CURRENT_HANDOFF.md`, `.agents/plans/dl200-unified-jobs-agent-events-2026-11-20/TODO.md`, `crates/aw-host/src/source_approval.rs`, `crates/aw-host/src/source_git.rs`, `crates/aw-host/src/source_process.rs`, `crates/aw-store/src/sandbox_owner/grants.rs`, `crates/aw-tools-adapter/src/job_tools.rs`.

Trusted Git native approval provisioning now resolves the original current Store
bindings rather than requiring a copied complete binding payload or a prior grant.
`sandbox_grant_sources` checks Project writer, exact canonical open Agent/Sandbox,
actor Submit, exact expected Sandbox rev, bounded nonempty unique named selection
and live SourceDriver compatibility in one read transaction. This is trusted host
input only; caller must already independently authorize source metadata. No raw
locators added to ordinary metadata responses and no grant written. The generic
`NativeSourceApprovalSpec<D>` reuses the original subject/generation/base fields;
`GitSourceApprovalDirectory` carries independently approved exact location,
binding revision and access. `GitNativeSourceResolver::provision_approval` verifies
complete selected bindings, exact named layout, modes, registered Git implementation
and physical identities before provisioning durable artifact namespaces. It retains
Git pins through original NativeSourceApproval construction, checks the actual pins
and rereads the exact current Store observation before returning the live revocable
approval. The caller transfers independent host authority into that approval, not a
copy of persisted grant evidence. Existing explicit grant CAS remains the only
publication owner and revalidates actor and binding generations. No auto-activation,
new registry, persistence, or physical source mutation. Host must still independently
exclude mounts/aliases/external writers and own the decision; no automatic discovery
of authority or public protected metadata endpoint. Grouped existing Store/Host
regressions cover denied manager, stale revision, duplicate selection, wrong physical
pin, no artifact state on these refusals, actual two-source approval and subsequent
ordinary grant/route/recovery. Generic non-Git approval API remains usable.
Final Sandbox **4/4**, non-Git native **1/1**, Host **16/16**, strict Store/Adapter/Host
all-target/all-feature Clippy and Host source-effects-only Clippy, workspace
all-target/all-feature check and scoped fmt/diff passed.

The prior adapter failure was a stale test assertion: finite-Job ACK receipts append
the canonical provenance suffix. The grouped skipped-node test now checks the exact
ACK portion and parses/verifies the existing provenance fields; idempotent ACK and
nonexistent explicit stream refusal remain unchanged. No Job runtime change.
Isolated ACK regression and complete adapter library **255/255** passed. Previous
Store-wide legacy failures were not rerun.

### 4ddeed8 — Share finite source Process settlement with Vault projection

Commit: `4ddeed8d0023cd0222633fc496f0d252e3dda54c`. Changed paths: `.agents/docs/CURRENT_HANDOFF.md`, `.agents/plans/dl200-unified-jobs-agent-events-2026-11-20/TODO.md`, `crates/aw-host/src/source_process.rs`.

Finite Vault proof-bearing Processes now reuse the exact ordinary Process
launch and worker settlement owners. A statically selected private projection
callback composes the one-shot spawn token, original source/tool/Store fence
and actual signing-provider guard. Both interactive start APIs and both finite
run APIs share the same spawn preparation and cancellation logic; no extra
runtime policy dispatch, separate task owner, dependency or durable schema.
`run_source_process_with_vault` retains the original source lease through
wait/stop/reap and deferred physical settlement, including lost awaiters. The
existing `SourceProcessCompletion` keeps factual Process receipts and source
quiescence results separate. The finite path refuses stale Vault grant and
reserved-env collision without spawning or inspecting a nonexistent terminal.
Existing interactive Vault success path remains exercised. Grouped real Process
regression now loses the finite Vault awaiter after a fixed child verifies the
proof and signals entry. Provider withdrawal remains future-only and cannot
release that child's source claim; awaiter loss cancels only the execution,
not parent Turn. Original worker records quiescence and interrupted Turn
recovery uses it without reinspection, rewriting receipt or acknowledging
broader Run hazards. Driver proof is still independently required; the fixed
single-child fixture is not general containment. Interactive settlement stays
explicit, runtime loss/failed proof commits remain recovery cases. Socket/file
and other provider integrations remain distinct; no lower mount convergence
change. Standalone effectful Sandbox construction still requires a genuine
Project-owned receipt scope, not a synthetic Agent audit origin.
Final Host **16/16**, strict Host all-target Clippy with all features and
source-effects-only, workspace all-target/all-feature check and scoped fmt/diff
passed. Unchanged Store/adapter suites were not repeated.

### a446b86 — Own standalone Sandbox construction in Project-scoped receipts

Commit: `a446b8632487620e8291db64f115c12fa10c40ba`. Changed paths: `.agents/docs/CURRENT_HANDOFF.md`, `.agents/plans/dl200-unified-jobs-agent-events-2026-11-20/TODO.md`, `crates/aw-host/src/source_checkpoint.rs`, `crates/aw-store/migrations/060_project_construction_origin.sql`, `crates/aw-store/src/agent_host.rs`, `crates/aw-store/src/checkpoint_owner/capture.rs`, `crates/aw-store/src/checkpoint_owner/restore.rs`, `crates/aw-store/src/construction_receipt.rs`, `crates/aw-store/src/lib.rs`, `crates/aw-store/src/sandbox_owner.rs`, `crates/aw-store/src/sandbox_owner/construction.rs`.

Standalone versioned Sandbox creation now consumes the actual shared construction
owner. Schema v60 widens the original immutable audit/receipt table to accept either
its existing Session foreign key or a canonical Project origin for construction;
the migration preserves legacy audit sequence/data and recreates the same replay and
unique Prepared identity indexes. No additional operation ledger or fake Session.
Project receipts omit Agent origin fields, carry the exact candidate Sandbox,
authenticated creator/request/fingerprint, writer epoch, layout digest and independently
retained baseline SourceSet + original Restore descriptors. The common claim,
complete-set source barrier, inspection validation, fenced publication and reconciled
abandonment primitives are reused. Existing Agent/checkpoint receipt encodings and
legacy security audit mapping are retained; Project security audit contains only
redacted operation/state. One atomic publication inserts just the fresh Sandbox and
its source bindings and transitions the original receipt Applied. The exact current
Project authority, writer epoch, fresh layout, source/schema compatibility and
candidate identity are rechecked at publication. Replay uses the original result;
resume inspects the original descriptor without reselecting versions or executing
again. Abandon uses the original Rejected receipt; no physical retry or Applied
cleanup. Git host shares materialization planning, execution, proof and cleanup with
checkpoint restore; independently authorized live whole-set fence still spans commit.
Original Applied standalone provenance now participates in closed-Sandbox retirement.
Grouped real Git lifecycle tests force failed publication after both materializations,
prove no Agent/Session/visible Sandbox was created, recover across restart (missing
driver refuses), replay, close and reconcile the original retained layout, and
abandon a no-effect unresolved candidate. Existing receipt regression checks exact
legacy audit fact preservation through migration. Broad Store library **239/244**:
the exact same five earlier failures (legacy Agent shell disabled Job subscription,
v38 principal downgrade, v35 remote-start downgrade, remote-view reconnect and v34
remote-view downgrade); all other Store tests passed, including construction,
migration, source custody and backup/restore qualification. Final Host **16/16**,
strict Store/Host all-target/all-feature Clippy (after redundant-borrow cleanup),
workspace all-target/all-feature check and scoped fmt/diff passed. This is the retained-version
fresh Project baseline case, not mutable parent derivation, unversioned baseline
capture, effectful replace/remove, public RPC or source-bearing execution admission.

### 950965b — Derive isolated Sandboxes through original source custody

Commit: `950965b98b9f24b0c9f5f7af078f507f62c5d1d0`. Changed paths: `.agents/docs/CURRENT_HANDOFF.md`, `.agents/plans/dl200-unified-jobs-agent-events-2026-11-20/TODO.md`, `crates/aw-agent-core/src/source_driver.rs`, `crates/aw-git/src/source_driver.rs`, `crates/aw-git/src/source_driver/restore.rs`, `crates/aw-git/tests/repository.rs`, `crates/aw-host/src/source_checkpoint.rs`, `crates/aw-store/src/construction_receipt.rs`, `crates/aw-store/src/lib.rs`, `crates/aw-store/src/sandbox_owner.rs`, `crates/aw-store/src/sandbox_owner/construction.rs`, `crates/aw-store/src/sandbox_owner/source_bindings.rs`.

Same-Project mutable parent Sandbox derivation now uses the same v60 Project
construction receipt, source barrier, inspection validation, publish and abandon
owners. `SandboxCreateFrom::{Baseline,Parent}` and borrowed `SandboxCreateSources`
select the exact retained anchors or original versioned parent bindings; existing
baseline JSON/fingerprint remains compatible. Parent lineage and exact open parent
revision, complete nonempty required binding set, Project writer, legacy layout
quiescence, fresh destination and compatibility are checked before planning, at
claim and publication. Derive requests include the exact parent in their replay
fingerprint. No public checkpoint, Agent, Session, extra receipt stage or ledger.
Core `SourceOperationKind::Derive` and Git recovery schema 4 preserve old schemas
1–3. One Git descriptor fixes the original capture observation/identity and exact
reserved destination before either effect. Driver reuses private-index capture,
verifies retained deterministic snapshot, and composes existing RestorePlan
materialization using the outer descriptor's stable worktree marker. No new plan
or capture on inspection/recovery; capture-only or partial child is Unknown.
Abandon/retire removes only the original child first, then its exact private
capture retention. When retention is already absent, require target and original
marked registration absent before release; no prune or guessed cleanup. Parent
HEAD/index/content remain unchanged; live independent whole-set physical and
provider authority remains mandatory, including backing custody. Parent logical
close is allowed once quiescent, but retained children (including closed awaiting
cleanup) block physical parent retirement and structural binding edits. Derived
binding edits are held until effectful structural custody exists. Publication
retains exact parent lineage and original Applied provenance; retirement uses
same registered driver and existing closed-Sandbox owner. First realization
supports nonempty all-required same-SourceRef isolated Git parent sources; mixed
or ephemeral/source-free parents and alternative new-backing source identities
remain held rather than guessing a baseline policy. Native COW drivers may reuse
the core operation and Store contract with explicit compatible semantics. No DB
schema change. Focused real Git capture-only failure regression refuses retry,
protects foreign target and releases exact original retention after proven absence.
Expanded existing Host lifecycle derives from dirty linked parent, tests partial-set
abandonment, failed publication/restart/resume/replay, no public checkpoint or
Session, unchanged parent HEAD/index, independently changing parent contents and
retained child/parent retirement ordering. Final validation: core source contracts
1/1, Git 33/33 (library and doc targets also passed), construction receipts 1/1,
Sandbox owners 4/4, Checkpoint owners 4/4, Host 16/16; strict affected-crate
Clippy, workspace all-target/all-feature check, scoped fmt and diff checks passed.
The earlier broad Store result (239/244, five recorded legacy failures) was not
rerun.

### 17fdc07 — Release managed Sandbox sources through original materialization custody

Commit: `17fdc07e16efc65040a219b00245e06a9f793646`. Changed paths: `.agents/docs/CURRENT_HANDOFF.md`, `.agents/plans/dl200-unified-jobs-agent-events-2026-11-20/TODO.md`, `crates/aw-host/src/source_checkpoint.rs`, `crates/aw-store/src/construction_receipt.rs`, `crates/aw-store/src/lib.rs`, `crates/aw-store/src/sandbox_owner.rs`, `crates/aw-store/src/sandbox_owner/source_bindings.rs`, `crates/aw-store/src/sandbox_owner/source_bindings/release.rs`, `crates/aw-store/src/source_barrier.rs`.

Effectful removal of one originally constructed source is now a trusted realization
of sources.set(name,null). Uses the original immutable Applied restore/derive
descriptor, not a fresh delete/materialization plan, and the existing source
coordination owner. A reserved release claim identifies the exact Sandbox CAS
revision and original selected descriptor; the whole old source set stays
retained/fenced until settlement. No new schema, receipt ledger or driver operation
kind. Read-only authorization/physical preflight before claim; recheck exact
Project writer, open Sandbox, complete original bindings, quiescence, layout and
dependencies before release and before publication. A failed effect/commit retains
original rows and hazard; explicit same-revision recovery verifies the original
release, including proven absence, without re-materializing. One shared binding
mutation publication helper advances Sandbox rev once and emits sources.changed;
the release uses a stable original-descriptor fact identity and released=true.
Later closed retirement selects the remaining original descriptors only after
verifying exact release facts for absent names. Legacy metadata-only deletions are
not physical release proof. Ordinary metadata mutation refuses managed
construction changes that would lose original custody. Parent retained children
and shared open materializations remain fenced. First concrete Git realization
requires an unused Sandbox, disjoint private named children, unchanged cwd=root,
independently held complete physical/provider fence, exact original selected
checkout (or proven absence); verifies retained siblings by identity, not content,
and releases only selected worktree plus its own derived retention if applicable.
Final removal keeps the empty original parent directory; no root deletion or Agent
admission. Prior CAS revision conflicts; ordinary current-rev absent-name null
remains a no-op. New materialization attachment/replacement, bound-Agent removal,
whole-root removal and legacy ambiguous custody still need explicit handling.
Grouped existing Host lifecycle exercises a real derived source release, failed
publication after physical removal, restart/wrong claim refusal, successful
reconciliation preserving independently edited sibling, remaining subset
retirement and final-source empty parent. Final construction receipts 1/1,
Sandbox owners 4/4, Checkpoint owners 4/4, source barrier 1/1, Host 16/16;
strict Store/Host all-target/all-feature Clippy, workspace all-target/all-feature
check and scoped fmt/diff passed. Earlier broad Store 239/244 not rerun.

### 04d058d — Attach versioned Sandbox sources with exact materialization provenance

Commit: `04d058de343f96e12e79a543195ddbb35d245215`. Changed paths: `.agents/docs/CURRENT_HANDOFF.md`, `.agents/plans/dl200-unified-jobs-agent-events-2026-11-20/TODO.md`, `crates/aw-host/src/source_checkpoint.rs`, `crates/aw-store/src/construction_receipt.rs`, `crates/aw-store/src/lib.rs`, `crates/aw-store/src/sandbox_owner.rs`, `crates/aw-store/src/sandbox_owner/source_bindings.rs`, `crates/aw-store/src/sandbox_owner/source_bindings/attachment.rs`, `crates/aw-store/src/sandbox_owner/source_bindings/release.rs`, `crates/aw-store/src/source_barrier.rs`.

Effectful attachment of an independently retained version uses the original v60
Project-scoped construction owner with a private SandboxAttachment candidate
and exact old Sandbox CAS, writer, layout, full original bindings and incoming
anchor. One new Restore descriptor is claimed in the existing Prepared receipt
before effects; same old+incoming SourceMutationSet excludes participating writers.
Explicit resume inspects, never replans; abandon reconciles the exact private
unpublished candidate. Applied replay matches the original authenticated request,
Sandbox revision and anchor. No schema, new driver operation or parallel ledger.
Publication atomically inserts the new binding at the next Sandbox rev, advances
the existing source CAS and emits sources.changed with opaque Prepared provenance;
same transaction marks original receipt Applied and releases the barrier.
Managed mutation/retirement now resolves exact Prepared descriptors per current
binding. Rev-1 bindings retain initial construction identity; later attachment
bindings resolve the original immutable claim by their exact changed fact and
unique Prepared index, not by name or path. A reattached old name must have the
prior original descriptor's release fact. Managed release and closed retirement
support heterogeneous retained descriptors; the older homogeneous
sandbox_restore_preparation view still validates one PreparedSourceSet.
Shared read-only managed layout observation and original claim lookup reused.
Concrete Git attachment requires nonempty already-managed unused open Sandbox,
private named-child layout, cwd=root, complete independently approved old+incoming
locations, absent target on first planning, sibling identity (not unchanged
content) and held physical/provider authority through settlement. Existing
restore, inspect, publish and private cleanup primitives reused. No implicit
materialization of ephemeral or unversioned inputs, bound-Agent mutation,
first-source attachment on an empty layout or replacement of an occupied name.
Those require their own exact reservation/publication semantics, not a fake
fresh Sandbox or a destructive remove+attach presented as atomic replace.
Existing grouped real Host lifecycle exercises same-name reattachment after
proven release, abandoned private candidate, failed publication/restart,
no new execution on replay, missing-driver refusal, edited sibling preserved,
new binding revision and mixed Restore/Derive closed retirement. Final construction
receipts 1/1, Sandbox owners 4/4, Checkpoint owners 4/4, source barrier 1/1,
Host 16/16; strict Store/Host all-target/all-feature Clippy, workspace
all-target/all-feature check and scoped fmt/diff passed. Earlier broad Store
239/244 not rerun.

### 3181bd0 — Replace managed Sandbox sources through one Prepared materialization

Commit: `3181bd01163f0b2be4da7bbdc15bf6e77449c242`. Changed paths: `.agents/docs/CURRENT_HANDOFF.md`, `.agents/plans/dl200-unified-jobs-agent-events-2026-11-20/TODO.md`, `crates/aw-git/src/source_driver/restore.rs`, `crates/aw-git/src/source_driver/restore/replacement.rs`, `crates/aw-host/src/source_checkpoint.rs`, `crates/aw-store/src/sandbox_owner/source_bindings.rs`, `crates/aw-store/src/sandbox_owner/source_bindings/attachment.rs`, `crates/aw-store/src/sandbox_owner/source_bindings/release.rs`, `crates/aw-store/src/source_barrier.rs`.

Versioned replacement of an occupied managed source reuses the SandboxAttachment
receipt with an explicit replace selection (old attach encoding/fingerprint
unchanged). Original old binding set and provenance plus incoming Restore
descriptor are claimed before any effect. Complete old+incoming identities share
one barrier; admission count is the resulting named count, not the temporary
union of backing identities. No new schema, ledger or driver descriptor kind.
One publication removes the exact old binding generation, inserts the new at
next Sandbox rev, records incoming Prepared provenance and old release identity
in the same sources.changed fact, marks Applied and settles the barrier.
Existing per-binding lookup and later retirement require exact prior release;
no intermediate visible remove/attach. Git read-only planning admits an occupied
destination only after verifying the exact releasable original checkout; verifies
incoming independently retained version and both independently approved origins.
First effect releases original with existing restore/derive cleanup, then
materializes the exact new Restore descriptor. Old private derived retention
cannot serve as the incoming anchor. Publication checks exact incoming checkout,
absence of old registration/marker and old derived retention/scratch (same
common repo allows only the verified new registration). Normal resume is
inspection-only; untouched original with no incoming registration can be
abandoned. Explicit post-release continuation requires target and incoming
registration/marker absent, reconciles exact old release, verifies positive
incoming absence again, then executes the original descriptor under a newly
authorized complete-set fence. No automatic retry or rejection after release;
ambiguous or partial incoming effects stay held. No post-publication old-tree
edits discarded. First concrete path remains unused private named-child layout,
cwd=root, same destination, no unaccounted aliases/dependencies or external
writers; independent old disposal + incoming metadata/materialize authority
mandatory. Grouped real Host lifecycle covers distinct third backing at
two-name limit, changed old refusal, untouched abandonment, actual gap,
inspect-only/unsafe-abandon refusal, explicit continuation, failed publication,
restart/resume/replay, prior derive retention released, sibling edits preserved,
mixed-origin retirement, same-common-repository replacement and final release.
Final Git 33/33, construction 1/1, Sandbox 4/4, Checkpoint 4/4, source barrier
1/1, Host 16/16; strict Git/Store/Host all-target/all-feature Clippy, workspace
all-target/all-feature check and scoped fmt/diff passed. Earlier broad Store
239/244 not rerun.

### 2541805 — Reserve empty Sandbox layouts through first-source attachment

Commit: `2541805a68b1e9e87340da1713f7f461b912a7cf`. Changed paths: `.agents/docs/CURRENT_HANDOFF.md`, `.agents/plans/dl200-unified-jobs-agent-events-2026-11-20/TODO.md`, `crates/aw-host/src/source_checkpoint.rs`, `crates/aw-host/src/source_process.rs`, `crates/aw-store/src/checkpoint_owner/restore.rs`, `crates/aw-store/src/construction_receipt.rs`, `crates/aw-store/src/coordination.rs`, `crates/aw-store/src/sandbox_owner.rs`, `crates/aw-store/src/sandbox_owner/source_bindings.rs`, `crates/aw-store/src/sandbox_owner/source_bindings/attachment.rs`, `crates/aw-store/src/sandbox_owner/source_bindings/release.rs`, `crates/aw-store/src/source_barrier.rs`.

First-source attachment into an empty Sandbox reuses the existing Project
Prepared attachment receipt and original Restore descriptor. Empty old sets
add exact tool-root/cwd layout scopes to the same durable source coordinator
claim, independent of incoming backing identity and without consuming named
source slots. Scope keys are separately namespaced hashes of the Store-known
paths; physical aliases, ancestry, mounts and cross-Store writers still require
the independent host fence. Nonempty old receipts retain their existing scope
encoding. Empty layout observation requires unused open Sandbox, no retained
Agent or Session at either exact path, no open alias/dependency or closed
retained layout, current writer and legacy run/hazard quiescence. Shared
layout admission checks reject reservations in normal Sandbox creation,
structural metadata mutation, closure, ambient Agent binding and execution.
Legacy ambient selection also refuses exact source-bearing layout aliases
across Projects after successful first publication. Recheck the original
layout/revision and complete claim through the same final transaction; no
new reservation table, migration, operation kind or ledger. Recovery derives
exact layout scopes from the immutable original empty layout and reclaims
the original source hazard, never a new plan. Abandon settles that same
reservation only after exact unpublished candidate reconciliation. Managed
materialization provenance now permits absence of an initial restore/derive
receipt, requiring exact attachment provenance for each later binding; rev-1
legacy bindings without original receipt remain unsupported. Managed
attachment history prevents metadata-only custody loss even after final
release. Git reuses existing named-child layout and restore checks: private
canonical root, cwd=root, no foreign entries and absent target on initial
planning, independently authorized whole-layout physical fence mandatory.
Existing grouped real Host lifecycle now covers pristine empty Sandbox,
foreign entry refusal, competing first attachment from another backing,
blocked closure/alias/legacy Agent creation, untouched abandonment, failed
publication and restart/missing-driver recovery, exact replay, subsequent
replacement/removal, reattachment and closed retirement without an initial
construction receipt. The stronger open-layout alias gate intentionally
changes old fixture assumptions: checkpoint regression now asserts early
ambient rejection; Process/native fixtures publish their fixture-only source
layout after ordinary source-free journal admission. Broad Store 231/244
initially: the five unchanged legacy failures, one old alias expectation and
seven ENOENT child spawns after a concurrent focused rebuild replaced the
test binary. Corrected alias regression 1/1, stable-executable coordination
24/24 resolve all eight new failures; combined coverage 239/244, not a
single all-green run. Host 14/16 initial (two old fixture-order assumptions),
corrected Process/native tests 2/2; grouped Git lifecycle passed. Strict
Store/Host all-target/all-feature Clippy, workspace all-target/all-feature
check and scoped fmt/diff passed.

### f3a7535 — Reconcile exact partial Sandbox replacements through original custody

Commit: `f3a7535262d588e08a8d058201467fcd3decf0e7`. Changed paths: `.agents/docs/CURRENT_HANDOFF.md`, `.agents/plans/dl200-unified-jobs-agent-events-2026-11-20/TODO.md`, `crates/aw-git/src/source_driver/restore/replacement.rs`, `crates/aw-host/src/source_checkpoint.rs`.

Explicit replacement continuation now also reconciles an exact unpublished partial
incoming checkout. Reuses the original Prepared receipt and whole-set fence,
existing exact restore inspection/partial cleanup and the predecessor-release
proof shared with final publication. First verify incoming registration and
prove original old registration and private derived retention/scratch absent.
An exact completed incoming checkout is retained, not destroyed/recreated.
Otherwise existing private cleanup accepts only proven original contents,
registration and scratch; retry the original descriptor only after positive
absence of target and registration. Foreign entries, modified/truncated leaves,
ambiguous registration/scratch and retained predecessor remain held. Normal
resume remains inspect-only; unsafe post-release rejection remains denied.
No new schema, operation or recovery state machine. Existing real grouped Host
lifecycle exercises the post-release gap, an exact partial candidate (fixture
omits an expected leaf), foreign entry refusal/preservation, explicit cleanup
and continuation, failed publication, completed candidate retention and restart
inspection/publication. Host 16/16, Git 33/33, strict Git/Host all-target/all-feature
Clippy, workspace all-target/all-feature check and scoped fmt/diff passed. Broad
Store not rerun; previous combined 239/244 remains the recorded result.

### 2b4fac3 — Enforce trusted minimum Process containment before launch

Commit: `2b4fac33d8345f284ecfd3e0585f332c72037dc6`. Changed paths: `.agents/docs/CURRENT_HANDOFF.md`, `.agents/plans/dl200-unified-jobs-agent-events-2026-11-20/TODO.md`, `crates/aw-host/src/source_authority.rs`, `crates/aw-host/src/source_process.rs`, `crates/aw-process/src/lib.rs`, `crates/aw-tools-adapter/src/process.rs`.

Trusted minimum Process containment now has one Agent-neutral owner:
aw_process::ContainmentRequirement::{BestAvailable,ClosedDescendants}.
Process::spawn_with_containment refuses an unsupported minimum before entering
the launch fence/lane or invoking OS spawn, with factual ContainmentUnavailable;
existing spawn defaults to BestAvailable. The current Windows suspended Job
backend is the only existing closed-descendant backend; Direct Unix group
containment (including Linux) cannot satisfy the strict requirement. No fallback,
no stronger backend promotion and no changes to Occupancy or stop evidence.
PreparedPipeLaunch carries the minimum by value through both fenced/unfenced
adapter paths and additional custody. Independent SourceToolAuthority minimum
combines monotonically with the driver's prepared requirement at the single
shared source Process handoff, covering finite, interactive and Vault projection.
Unsupported minimum becomes PipeLaunchFailure::NotStarted and settles the
original Tool effect through its existing journal; no fabricated terminal or
quiescence proof. Ordinary weaker execution remains available only under its
existing trusted host policy and independent physical quiescence requirement.
No mount/pinning/Bubblewrap changes, schema, dependency or new Process owner.
Focused runtime/adapter checks plus grouped Host source-effect regression prove
no downgrade, no launch fence/OS execution on unsupported Unix and original
NotStarted settlement. Windows runtime qualification and strong Linux backend
remain deferred; this is an enforceable policy minimum, not a physical authority
provider or production source-aware dispatch. Shared Process 8/8, adapter
258/258, Host 16/16, source-effects-only Host 2/2; strict affected-crate
all-target/all-feature Clippy, workspace all-target/all-feature check and scoped
fmt/diff passed. Broad Store not rerun; previous combined 239/244 remains.

## 9. Copy-ready prompt

See [AW-DL200-PHASE3-NEXT-AGENT-2026-11-25.md](AW-DL200-PHASE3-NEXT-AGENT-2026-11-25.md). This prompt is the current handoff; the historical prompt below is not current.

---

# Appendix A — complete historical November 24 late handoff

**Historical snapshot only.** The following is preserved verbatim from the signed documentation checkpoint c5104db. All old current-state, publication, pending-work and continuation instructions are superseded by §§1–9 above and the live plan. Retained here to preserve original decisions, rejected designs, exact prior chronology, validation and historical source index, not to require repeating old work. The original file remains independently available at [AW-DL200-PHASE3-FULL-COMPREHENSIVE-HANDOFF-2026-11-24-LATE.md](AW-DL200-PHASE3-FULL-COMPREHENSIVE-HANDOFF-2026-11-24-LATE.md).

# AW + dotlink / DL-200 R6 — comprehensive Phase-3 continuation handoff

**2026-11-24 late checkpoint · L5 · Store schema v58**

Canonical onboarding document after `AW/AGENTS.md`. This replaces the earlier
November 24 Phase-3 handoff as current guidance, not as historical provenance.
It records the sealed design lineage, the complete implementation chronology,
owner boundaries, qualification, remaining work and the exact next-agent
procedure. It is an orientation document, not a competing normative SPEC.

## 1. Read this first: exact continuation state

Last signed **implementation** checkpoint (beneath this documentation update):

```text
0bf9bf6cbdce3d0929885198f93528572b85cf2b
Restore baseline initial tasks through existing encrypted custody
parent: 85028a4ed680760c9dbf3e198a1ec18d1c006421
Share initial task custody with captured-source checkpoint restore
```

At handoff creation, HEAD and refs/heads/main both resolved to the implementation
checkpoint. Its signature was verified with the expected ED25519 signing key
(see §2). A signed documentation-only commit may sit above it; do not mistake
that for new implementation. Revalidate the live parent before every write.

**Important correction to the last chat and older prompt:** task-only baseline
restore/recovery is already implemented at 0bf9bf6. Do not redo it. The older
184ea6b handoff is the first SourceDriver prerequisite, not current HEAD.
Current schema is confirmed by `crates/aw-store/src/lib.rs`:
`LATEST_SCHEMA_VERSION = 58`. AGENTS.md's older v33 text is historical; obey its
operating/ownership rules and use live code for schema. No new schema migration
was needed for the later Phase-3 checkpoints.

| DL-200 phase | Status at this handoff |
|---|---|
| 0 / 0B | Sealed and published; shared Process/release correction and replay/disclosure hardening complete; real Bubblewrap and Windows-native runtime evidence deferred |
| 1 | Complete locally through 7f4724f (Agent, ACL, history, Sandbox, staged inputs, provenance, state RPCs) |
| 2 | Complete locally through e0c6bb3 / schema v54 (Event owner/cutover) |
| 3 | Underway at v58; foundations, capture/restore, native host composition, retention, baseline, initial ACL/tasks live at trusted lower boundaries; production admission and provisioning still held/pending |
| 4 | Pending formal Jobs high-water, own cursor/tree traversal, ancestor fencing |
| 5–6 | Pending final typed registry composition and dynamic Process Extensions/SDK |
| 7 | Pending compatibility contraction, drain/restart evidence, final cross-repo qualification |

The TODO's combined “Phase 1/4” item is not evidence that Phase 1 is undone;
the local Phase-1 close and later Phase-4 work are distinct. README's older seal
heading mentions a pending Phase-0 corrective gate; its publication was completed
at the recorded signed baseline. Do not rewrite the sealed design to update status.

### Priority next implementation boundary

**Exact live source-aware Actor / Turn admission**, only when its original
journal/context/queue owners are available. Do not open the held gate based on
a persisted SandboxGrant, registered driver, cached preflight or configured router
alone. Use the actual current independent host approval plus original Agent,
ToolBinding, writer epoch, Actor Envelope, source-effect and journal owners.
Inspect the exact source files and the concurrent ownership before choosing the cut.

At the handoff observation, these paths remain under unrelated concurrent work:

- `crates/aw-agent-core/src/agent.rs`
- `crates/aw-agent-core/src/journal.rs`
- `crates/aw-store/src/journal.rs`

There is also unrelated uncommitted AW networking, remote workspace, child-actor,
minimal-session, resource CLI, routing, skill-package, TUI and Workspace work.
Do not infer authorization to inspect or edit those diffs from this handoff.
Do not touch reserved UX plan files or staging. Coordinate through the user/owner
if required; do not invent a mechanism for inter-agent communication.

If the journal owner is still busy, choose **one independent real consumer cut**:
production host/restore composition with explicit independently supplied physical
authority, or effectful fresh-baseline Prepared custody if the sealed contract and
live owner support it without overlapping work. VaultProvider/VaultGrant is also
a sealed Phase-3 requirement: take only a coherent actual owner/consumer slice
when prerequisites are satisfied. Do not create speculative admission abstractions
or open unsupported Graph/Job/Process/control paths to make progress look complete.
Keep Phase 3 unchecked until the actual grouped qualification succeeds.

## 2. Non-negotiable operating constraints

- Source authoring: **dotlink---l5 only**.
- AW: `/home/pvl/spaces/abird/src/aw`.
- dotlink: `/home/pvl/spaces/abird/src/dotlink`.
- Read-only release reference: `/home/pvl/spaces/abird/src/dotlink-017-mounts`.
- Do not use A1, create another worktree, reset/stash/revert unrelated work, or
  overwrite another agent's staged/unstaged changes.
- Never list/read/inspect/write/stage/reset/stash/commit the reserved
  `AW/.agents/plans/ux/**` subtree or its staging. UI is separately owned.
- **Frozen:** Sandbox physical mount/config-v13 and release/0.17 physical Sandbox
  work. Phase 3 is the logical owner layer. No thaw without explicit promotion.
- No push, tag, release, publish, deploy or destructive history action without
  separate user authorization.
- Keep each implementation turn around 30 minutes; stop at the next coherent
  tested, signed checkpoint, not an arbitrary percentage or a speculative future cut.
- Elegant, simple, clear, intuitive Rust. Static/zero-cost abstractions when
  practical; take easy performance wins without maintenance debt. Keep reusable
  primitives for other models/hosts. Prefer clean/simple first and targeted
  hot-path optimization. One grouped real failure-boundary regression per
  owner; no fixture/evidence explosion, repeated artificial pinning or unneeded
  test infrastructure. Never count a zero-test filter as a pass.
- Preserve no_std/alloc, minimal/stateless, full and durable feature boundaries.
  XDG project-owned data follows AGENTS.md. No credentials, real grants, runtime
  databases, transcripts, caches or build outputs in Git.

Expected signing identity:

```text
Good "git" signature for pvl@prasannavl.com with ED25519 key
SHA256:4aB+NvRb1shCx4xjtZDr2Y7FzfHGph80eFtpF+pHuCI
```

At each coherent checkpoint: focused real regression(s), relevant strict
check/Clippy/fmt/diff, update CURRENT_HANDOFF + active plan TODO factually, commit
only exact owned paths in a private GIT_INDEX_FILE with an expected-parent CAS on
main, verify signature, normalize only owned paths, pause. Push separately only
if requested. See §9 for a safe practical sequence.

## 3. Git / publication truth

These published refs were verified earlier in the active handoff chain and are
**carried publication baselines**, not newly remote-queried at this docs update:

| Ref / role | Exact commit |
|---|---|
| AW last verified remote main | `78339410710472ec51d5ff46a5c9e586b67ff30d` — Own logical Sandboxes |
| AW published shared Process / R6 base | `20a63a4d4547cc20b2a154787823125b82f5e385` |
| dotlink local/published main baseline | `85ceccc1088e201c98c994a46a68834440eeab32` — Publish DL-200 R6 consumer and repin AW |
| dotlink AW pin | `20a63a4d4547cc20b2a154787823125b82f5e385` |
| frozen release/0.17 | `576d0a1a3fe0a5522a02d51f1d0598c3ddc160c2` — v0.17.9 |

Current local observations (read-only at handoff):
AW HEAD/main `0bf9bf6...`; AW tracking origin/main
`0f3f3ebbfaa12e66c1aeb0f5c2a27faf53e84e2e` is stale relative to the carried
remote baseline. dotlink main/HEAD `85ceccc...`, tracking origin/main
`fb1b7b97891d45e84d2a729f3eeb1a7cfe0eaa94`; release checkout HEAD at
`576d0a1...`, both dotlink checkouts clean. Committed dotlink Cargo.toml and
Cargo.lock pin the published AW 20a63a4 source. No fetch, remote publication,
repin or release performed. **A local tracking ref is not remote truth.**
Phase-1/2/3 as a whole remain unpublished. Separate verified remote query is
required before making new publication claims.

## 4. Mandatory reading and historical design lineage

Read in order (paths relative to AW unless indicated):

1. `AGENTS.md` and the plan index `.agents/plans/README.md`; inspect the
   active plan/ownership line in `.agents/plans/TODO.md` without entering reserved
   UX paths.
2. This comprehensive handoff (the §10 chronological record is available for
   exact per-cut details; its interim pending statements are historical).
3. `.agents/plans/dl200-unified-jobs-agent-events-2026-11-20/README.md`
4. Same plan: `SPEC.md` (normative; especially §0.1–0.3, §18, §21.5, §25.4–25.6,
   §28/29 and relevant admission/Process sections).
5. Same plan: `IMPLEMENTATION.md` and `TODO.md`.
6. `.agents/docs/CURRENT_HANDOFF.md` (live incremental owner record).
7. `.agents/archive/2026-q4/notes/DL200-R1-R5-RESOLVED-DESIGN-CHECKLIST-2026-11-21.md`.
8. `.agents/archive/2026-q4/notes/UNIFIED-JOBS-AGENT-FINAL-HANDOFF-2026-11-14.md`.
9. `.agents/archive/2026-q4/notes/AW-DL200-R6-FULL-COMPREHENSIVE-HANDOFF-2026-11-22.md`.
10. `.agents/archive/2026-q4/notes/AW-DL200-PHASE1-FULL-COMPREHENSIVE-HANDOFF-2026-11-23.md`.
11. Relevant earlier handoff/design references below; do not reread large
    historical dumps if the current task does not need them.
12. For cross-repo work: dotlink/AGENTS.md, dotlink/.agents/docs/CURRENT_HANDOFF.md
    and actual consumer/pin source.
13. Live source/tests and owner paths for the precise implementation slice.

Live source and executed tests outrank dated prose. Sealed SPEC governs
unimplemented behavior; IMPLEMENTATION supplies phase boundaries and grouped
acceptance. TODO is the actual queue. CURRENT_HANDOFF is the current incremental
record. This document is a dated orientation and historical record; prior
handoffs are history, not current status. No extra design authority is created.

### Beginning-to-current provenance index

The underlying work did not begin in Phase 3. The original AW foundations and
all prior handoffs remain in Git under the following live paths; these are the
detailed records of designs, rejected options, scope, implementation and tests.

| Era | Authoritative/historical reading |
|---|---|
| Original AW foundations, numbered phases 0–68, Four Primitives, Hooks/Trust, Agent/Turn runtime | [October 19 comprehensive handoff](AW-COMPREHENSIVE-HANDOFF-2026-10-19.md), [runtime primitives](../../../docs/RUNTIME-FOUR-PRIMITIVES-AND-SERVICES-2026-10-11.md), [hooks/trust](../../../docs/RUNTIME-HOOKS-TRUST-AND-POLICY-2026-10-11.md), [architecture](../../../docs/ARCHITECTURE.md), [SDK](../../../docs/SDK.md), [state](../../../docs/STATE.md) |
| DL-150 exact remote/tool authority and replay | [dotlink tool port plan](../../../plans/dotlink-tool-port/), [DL-150 reference](../../../plans/dotlink-tool-port/reference/DL150-LIVE-CA89F959-README.md) |
| Nov 9–14 unified Jobs/Agent (Agents folded into Jobs, provenance, control, wake) | [Unified runtime plan](../../../plans/ai-native-unified-jobs-agent-runtime-2026-11-11/), [Nov 14 comprehensive handoff](UNIFIED-JOBS-AGENT-FINAL-HANDOFF-2026-11-14.md), [operations/transcript plan](../../../plans/ai-native-operations-agents-jobs-transcript-2026-11-10/), [Job control/wake plan](../../../plans/ai-native-job-control-wake-2026-11-10/) |
| Nov 15–17 shared Toolset, job output, stop and ACK/EOF | [Nov 15 AW handoff](AW-FULL-COMPREHENSIVE-HANDOFF-2026-11-15.md), [Nov 17 AW/dotlink tools handoff](../../../docs/AW-DOTLINK-TOOLS-FULL-COMPREHENSIVE-HANDOFF-2026-11-17.md), [Job output plan](../../../plans/ai-native-tool-output-grep-2026-11-15/), [Toolset builder plan](../../../plans/ai-native-toolset-builder-2026-11-15/) |
| Nov 18–20 release/0.17 convergence and shared runtime | [Nov 18 handoff](AW-DOTLINK-017-FULL-COMPREHENSIVE-HANDOFF-2026-11-18.md), [Nov 19 handoff](AW-DOTLINK-017-FULL-COMPREHENSIVE-HANDOFF-2026-11-19.md), [Nov 20 cross-repo handoff](../../../docs/AW-DOTLINK-FULL-COMPREHENSIVE-HANDOFF-2026-11-20.md), [shared runtime](../../../plans/017-shared-runtime-convergence-2026-11-18/), [stop provenance](../plans/017-stop-provenance-2026-11-18/), [pre-017 convergence](../../../plans/pre-017-shared-convergence-2026-11-18/) |
| DL-200 R1–R5 design/reviews and explicit decisions | [Nov 20 full handoff](AW-DL200-FULL-COMPREHENSIVE-HANDOFF-2026-11-20.md), [R1–R5 resolved checklist](DL200-R1-R5-RESOLVED-DESIGN-CHECKLIST-2026-11-21.md) |
| R6 seal, shared Process correction, publication and phase-0B | [Nov 21 R6 handoff](../../../docs/AW-DL200-R6-FULL-COMPREHENSIVE-HANDOFF-2026-11-21.md), [Nov 22 R6 handoff](AW-DL200-R6-FULL-COMPREHENSIVE-HANDOFF-2026-11-22.md), [active normative plan](../../../plans/dl200-unified-jobs-agent-events-2026-11-20/) |
| Phase 1 Agent/state/ACL/history foundation | [Nov 23 Phase-1 handoff](AW-DL200-PHASE1-FULL-COMPREHENSIVE-HANDOFF-2026-11-23.md) |
| Phase 2 Events and first Phase-3 DriverKey prerequisite | [Earlier Nov 24 Phase-3 handoff](AW-DL200-PHASE3-FULL-COMPREHENSIVE-HANDOFF-2026-11-24.md) |
| All later Phase-3 cuts through task-only baseline | This document (§6, §7, §10), active TODO and CURRENT_HANDOFF, signed commits |

The older handoffs are deliberately not rewritten as current status. Original
archived pre-rewrite material and its bundle locator remain described in
AGENTS.md / plan index; do not reconstruct deleted massive evidence trees,
invent Phase 69, or pull frozen or separately owned work into this effort.
Additional relevant live docs: DOMAIN-MODEL, DATABASE-ARCHITECTURE,
LOCAL-OWNER, LOCAL-PROTOCOL, TOOLS, CONTEXT-FLOW, CONTEXT-FLOW-IMPLEMENTATION,
CREDENTIAL-PLACEMENT, GIT-WORKFLOW, RESTORED STATE authority plan, and the
rest of the indexed product plans. Scope is the AW/dotlink DL-200 continuation,
not a claim of completion of every unrelated AW initiative.


## 5. Sealed architecture and initial design decisions

The following design synopsis retains the earlier comprehensive handoff's
architecture and design lineage. The active SPEC remains normative.

### Original architecture north star

#### One truth, one owner

Do not introduce second mutation/authority owners.

Examples:

- Agent envelope/ACL: agent_state_current + agent_acl_current.
- Session is backing storage, not public Agent truth.
- Event history: immutable Event projection/log, not per-consumer payload queues.
- Event subscription: progress only.
- EventHandler: activation/progress + one receipt, not product state.
- EventInput: accepted typed Event input fact.
- ActorQueue: queue custody, not EventInput identity.
- SourceDriverRegistry: driver definition/compatibility identity, not SourceBinding state.
- logical Sandbox: binding membership/lifecycle owner.
- Checkpoint/SourceAnchor tables: immutable checkpoint/source recovery facts, not live binding state.

#### Permanent public concepts

Keep the public mental model small:

Domain -> Workspace -> Agent/Turn/Jobs plus logical Sandbox, Sources, Checkpoints, Vaults and typed
Extensions.

Do not create a public universal resource/service abstraction merely because internal mechanics share code.

#### Canonical identity

Keep canonical slash refs and typed handles distinct from display/presentation identity.

Root/current/stable aliases are resolution conveniences, not competing durable identities.

#### Agent vs Session

Agent is public semantic truth.

Session remains backing storage/runtime history compatibility.

Do not move Agent revision/access/lifecycle truth back into Session title/participation/audit.

#### Jobs vs Events

Jobs are hierarchical and need their own Phase-4 high-water/tree frontier.

Events are one Store-local ordered stream and use EventScan.

Do not reuse EventScan for Jobs.

#### Logical Sandbox vs physical sandbox

Logical Sandbox is the resource/environment envelope.

Physical mount/config-v13 work is separate and frozen.

#### Leaf registries

Final leaves are final from first implementation.

Final leaves already live:

- EventTypeRegistry
- EventHandlerRegistry
- SourceDriverRegistry
- SandboxDriverRegistry

Later ExtensionRegistry composition must compose these exact owners rather than replace/migrate them.

---

### Original historical design lineage

#### AW foundations

AW already had one Agent runtime, TurnMachine/ToolRegistry/ToolPolicy, immutable journal/history,
Domain/Workspace/Session storage, Process/tool execution and explicit actor/source/site/effect grants.

DL-200 is not a second runtime.

#### DL-150 and dotlink

DL-150 established remote execution receipts, exact authority binding, replay/no-rerun behavior and Job
output/control semantics. DL-200 reuses those lower facts.

#### Unified Jobs + Agent — November 9-14

The model surface converged on flat Jobs operations:

- jobs_list
- jobs_get
- jobs_read
- jobs_send
- jobs_cancel
- jobs_ack

Agent was folded into that model rather than becoming a parallel model-plane control family.

The November 14 handoff is the best historical record.

#### November 15-20 cross-repo convergence

AW and dotlink converged on shared Process/Job semantics, actor/site/effect grants, cancellation/timeout/
NoTarget/Unknown distinctions and the shared lower runtime.

#### DL-200 R1

R1 simplified the public architecture around:

- public Agent / internal Session;
- unified Jobs;
- generic Events;
- immutable history/forks;
- logical Sandbox/Source/Checkpoint/Vault;
- typed registries/extensions.

#### R2-R5

R2-R5 hardened access/revisions/history/disclosure/groups, Event ordering and cutover, SourceSet/checkpoint
semantics, Sandbox/Vault boundaries, typed registry identity and dynamic-extension/Process behavior.

The R1-R5 checklist is design provenance, not implementation evidence.

#### R6

R6 simplified private mechanics without creating a framework:

- StoreScope/StorePos;
- EventScan for actual Event consumers only;
- staged immutable registry publication;
- stable DriverKey separate from runtime generation;
- shared Prepared/ExternalEvidence vocabulary;
- shared Process owner.

R6 is sealed and normative.

---

### Explicitly rejected designs

Do not add:

- TransactionManager
- OperationManager
- global replay ledger
- universal revision clock
- generic Jobs+Events traversal engine
- distributed/global Event router
- public spawn-pool framework
- second Process/Event/Project/Session/Source/Agent-ACL owner
- unused registry implementations
- Agent-to-Sandbox rebind
- cross-store Event-to-Agent delivery in v1
- cross-store ordered recursive Jobs traversal in v1
- restore-specific Agent/Sandbox constructor
- runtime registry generation as durable driver identity
- arbitrary Vault env/path/mount target language
- provider fence handle treated as cached permission
- task-local/global Event causal owner
- per-subscriber Event payload queues.

---

### Exact public and internal contracts to preserve

Canonical resource refs: `/d:<domain>/i:<principal>/p:<project>/a:<agent>`
with `/t:<turn>/j:<job>/n:<node>` where meaningful; `/s:<sandbox>` is a
Project resource, not an ExecutionRef. Public Agent owns security/history/work;
Project is a Workspace-backed view; Session is backing storage. Original
Runtime/Actor/Message/Envelope, Hook Next/Defer, ToolPolicy/ToolRegistry and
immutable TurnJournal remain. Jobs model API is list/get/read/send/ack/cancel;
no restart/background modes or Jobs-only subscription. Agent input/staged
inputs, Process stdin/EOF and finite Graph semantics remain distinct.
Events use one ordered Store-local stream, source-first authorization, source
revisions, immutable typed EventInput and original delivery owners. V1 has no
cross-store Event→Agent delivery or ordered recursive cross-store Jobs.

Owner / Fact / Operation / Projection / Cursor / Scope are roles, not base
classes or generic frameworks. StoreScope uses existing store_id +
restore_generation; StorePos is commit-log seq in that Store. No global clock.
Agent rev, ACL/security generation, input rev, Job owner rev, Event source rev
and byte offsets remain distinct. The Process Scope is one dispatch lifetime;
Sandbox governs physical/logical environment, not Process ownership.

One `aw-process` owns child/scope/pipe/stop/terminal; async bounded admission,
private logical Linux launch facility, O(1) process-lifetime lanes (N=1), no
retirement/shrink or thread-per-Process. Launch checks cancellation and the
canonical absolute Running deadline before fork; no-start is not a ProcessTerminal.
Launched Process uses factual stop/exit/output semantics; Unknown/NoTarget/Stopped
stay distinct. Stop reaching a target does not prove descendants quiescent.
Windows uses suspended/no-window launch and exact occupancy settlement; real
native qualification remains deferred. Preserve original tool and Actor grants,
participant provider/payer identity, payload disclosure on replay, and compact
payload-free tombstones for original effect identity. See R6 amendment for
exact gates and no duplicate Process owner on dotlink.

### Phase-1 owner summary

#### Agent owner

agent_state_current owns frozen canonical Agent handles/backing Session+branch, owner, title, Agent rev,
ACL rev, lifecycle/admission, immutable parent lineage and history/Sandbox pointers.

Agent rev advances only on factual Agent mutation.

Reads, cursor reads, Process output and group membership churn do not manufacture Agent rev.

#### Agent ACL

Seven allow-only permissions:

- view
- contribute
- submit
- control
- derive
- share
- manage

Effective permissions are owner UNION direct user grant UNION matching active group grants.

access_generation is an opaque security/observation fence, not Agent rev.

#### Principals/groups

One Domain principal namespace, no nested groups, immutable group handles, complete-set membership
replacement, group rev separate from Agent rev.

#### Immutable history/disclosure

v40 owns HistorySpan/Base/Grant and a persistent content-addressed DisclosureManifest DAG.

History sealing does not advance Agent rev.

Forks share immutable history exactly but create fresh mutable/security state.

#### Logical Sandbox

v41 owns logical Sandbox identity and immutable Agent->Sandbox binding.

Physical mount/config-v13 remains separate/frozen.

#### Staged input plan

v42/v43 own staged intent and mutation replay.

Send is permission-checked, replay-safe and atomic.

#### Provenance/exposure

Turn/model/tool and finite Job/Process provenance are immutable facts.

Agent exposure is a rebuildable projection from authoritative owner state.

#### Native Agent state RPCs

Phase 1 closes with one AgentStatePort over existing Store methods for:

- agent.list
- agent.get
- agent.edit
- agent.admission
- agent.access.list
- agent.access.set

No second state/ACL owner.

---

### Phase-2 Event owner summary

#### Event projection / EventScan

Store-local immutable Event ordering over StorePos.

One private EventScan serves read, subscription and Handler.

Source visibility precedes deeper disclosure.

Unknown holds progress.

#### Durable subscriptions

Identity is recipient Agent + normalized subject.

Only progress/generation/authority state is persisted; no payload queue.

#### EventInput

Immutable Agent input fact, not Event backlog.

Admission rechecks recipient/source/disclosure/placement and dedupes before causal budget charge.

#### Causal scope

Fresh Event ID is the root when none exists.

Accepted EventInput can bind to one factual Turn.

Descendant Events inherit root and increment hop.

No global/task-local causal owner.

#### EventType / custom Events

Typed schema identity rides the ordinary Event envelope.

Same-subject raw Event remains generic without matching schema tag.

#### EventHandler

Definition registration is inert.

Store activation owns one cursor and at most one deterministic in-flight receipt.

No Handler product-state queue.

#### Same-store broad universes

Only currently-authorized matching Domains participate in completeness.

Hidden remote Domains do not perturb affinity.

Authorized remote placement stales/lags rather than returning a partial world.

#### v54 cutover

Whole source revisions belong to exactly one delivery owner.

Compatibility sidecars are retained until Phase 7.

Do not remove them in Phase 3.

---

### Schema evolution

| Schema | Existing owner |
|---|---|
| 38 | authoritative Agent envelope + ACL |
| 39 | Domain principal/group owner |
| 40 | HistorySpan/Base/Grant + DisclosureManifest DAG |
| 41 | logical Sandbox owner |
| 42–43 | staged input plan and mutation replay |
| 44–46 | Event projection, source revs, durable read cursors |
| 47–50 | exact Project placement, subscriptions, typed EventInput, disclosure/causality |
| 51–54 | typed custom Events, Handler receipts, same-store universes, v36 delivery cutover |
| 55 | named SourceBindings and durable compatibility |
| 56 | immutable Checkpoint / SourceSet / anchor retention |
| 57 | indexed construction receipt with Prepared source custody |
| 58 | independent SandboxGrant evidence |

Compatibility contraction belongs to Phase 7 after drain/restart evidence.
Do not delete the v36 provenance sidecars or old state/Job compatibility during
Phase 3. The previous accepted checkpoint 47ee8a03abecbb3aee84a49c0a590096d76ed1a7
remains historical validation provenance, not proof of unchecked gates.


## 6. Phase 3: current implementation and precise owner map

Use these paths as a map, not a mandate to edit all of them. The detailed
chronological checkpoint notes are preserved in §10; the table below gives
the **latest** meaning after all those cuts.

| Boundary | Actual owner / reusable primitives | Status and limits |
|---|---|---|
| Typed driver definitions | `crates/aw-agent-core/src/source_driver.rs`, `registry.rs`, `sandbox_driver.rs` | final add-only leaves; DriverKey + independent artifact schema; no replacement/removal yet |
| Live logical source state | `crates/aw-store/src/sandbox_owner.rs`, `sandbox_owner/source_bindings.rs`, `source_compatibility.rs`, migration 055 | names, access, checkpoint policy, binding generation, startup degraded diagnostics, metadata-only mutation, closed retained release |
| Git physical source implementation | `crates/aw-git/src/source_driver.rs`, `source_driver/tree.rs`, `source_driver/restore.rs`, `tests/repository.rs` | exact clean/dirty capture, Gitlink semantics, isolated restore, materialization identity, conservative exact cleanup |
| Immutable checkpoints | `crates/aw-store/src/checkpoint_owner.rs`, `checkpoint_owner/retirement.rs`, migration 056 | metadata list/get, history-only/empty Auto, live history GC roots, tombstones, shared retention |
| Durable construction custody | `construction_receipt.rs`, `source_barrier.rs`, `coordination.rs`, migration 057 | original indexed Prepared/Unknown/Applied/Rejected receipts, complete source claims, exact recovery/publication/abandonment; no second ledger |
| Capture / restore | `checkpoint_owner/capture.rs`, `capture/recovery.rs`, `restore.rs` | actual capture+restore lower paths; baseline and task-only recovery; same original constructor |
| History/ACL/initial input | `history_owner.rs`, `agent_host.rs`, `agent_owner.rs`, `actor_queue.rs`, `secret_store.rs` | one initial audience and HistoryGrant, task custody and atomic Pending; no checkpoint secrets or inherited mutable inputs |
| Independent source grant | `sandbox_owner/grants.rs`, migration 058 | exact current policy/authority/actor/binding evidence; does not grant from ACL alone |
| Original effect custody | `sandbox_owner/effects.rs`, `sandbox_owner/effects/journal.rs` | typed driver preparation, whole set barrier, exact ToolStarted/ToolFinished, deferred physical settlement, Unknown retained |
| Native and Process integration | `crates/aw-host/src/source_{authority,process,filesystem,git,approval}.rs`, `aw-tools-adapter/src/{process,native_filesystem,operation_router,lib}.rs` | lower trusted explicit route, one source dir, same native engine and Process owner; no production unrestricted shell or graph |
| Actor activation | `src/agent_lifecycle.rs`, original Actor/Store journal/context/queue/admission | explicit Git native host selection checks admission before ambient root; actual source-bearing execution still held; coordinate dirty owners |
| Vault | SPEC §25.5, §28.10 | design sealed; provider/grant owner, safe projection and real Process integration pending |

Store paths in this table after the first fully qualified Store path are relative
to `crates/aw-store/src/`; migration paths are under `crates/aw-store/migrations/`.
Inspect real source/tests for function signatures; prose is not a code interface.

### A. Source identity and effect invariants

- `DriverKey` stable built-in/Extension namespace + local ID; adjacent Binding,
  Anchor, Recovery schema pins independent. Typed handles have registration
  revision/TypeId, not a durable authority. Resolve persisted state by stable key
  plus supported artifact schema. Leaf add-only until the complete durable
  dependency set (live/retained bindings, anchors, unresolved recovery) can be
  proven. Missing/incompatible definitions retain exact data and fail closed;
  compatibility diagnostic is not actual materialization/retention evidence.
- SourceName `[a-z][a-z0-9_-]{0,63}`, ReadOnly/ReadWrite, Required/Ephemeral.
  Effective max default 128, host may only lower, defensive absolute 1024.
  New admission checks full set before external preparation/effects. Existing
  retained recovery remains available when limits lower.
- Store-local complete-set source mutation claims key stable source identity,
  block live and unresolved hazards. Avoid per-source partial acquisition.
  Retained cleanup shares claim-or-recover logic, reserved claim namespaces.
- Prepared capture/restore descriptor before first external effect; non-secret
  bounded identity fields only. Recovery inspects exact original descriptor;
  NotStarted/Completed/Unknown, no blind retry; NotStarted is not inferred from
  lost retention/materialization. ExternalEvidence Immutable may support final
  commit under current local authority; revocable HeldFence needs actual live
  provider fence valid through whole final transaction. Persisted handle is not
  permission. No provider-wide generic secret/evidence manager.
- Final AW transaction alone exposes the checkpoint or fresh Agent/Sandbox.
  Postcommit scheduler wakes/cache refreshes reconstructible; no wake-gated
  discoverability. Original receipt identity and caller disclosure/replay remain
  independent of subsequent ambient target context.

### B. Git and checkpoint semantics

- Built-in Git key `builtin/git`, binding schema 1, anchors 1–2, recovery 1–3.
  Absolute trusted executable, explicit registry registration. No implicit
  ambient Git config, credentials, hooks, filters, network/fetch or alternate
  backing. Local checkout/common-dir identity pin. Exact tracked plus nonignored
  untracked regular files; tracked symlinks retained, untracked link traversal
  refused; clean initialized gitlinks exact HEAD, uninitialized empty preserves
  index link; no implicit nested fetch. Unsupported changes fail closed.
- Dirty capture uses private indexes, deterministic synthetic commit, exact
  `refs/aw/checkpoints/<checkpoint>/<source>` absent-old CAS. Never mutate
  user HEAD/index or expose synthetic commit as restored HEAD.
- Restore to isolated fresh worktree at original detached base, base real index,
  captured dirty tree materialized via private index. Verify exact parent, origin,
  target/registration/operation lock, contents and index. Missing/changed/partial
  candidates are Unknown unless exact reconciliation proves release.
- Checkpoint captures exact committed HistoryBase + immutable SourceSet.
  Explicit None = current independently authorized destination baseline.
  Empty Auto = no required anchors, optional current ephemeral baseline only.
  Nonempty Auto = exact captured required sources; Selected = exact named captured
  sources, no silent fallback. No implicit task/ACL/credential inheritance.
  Every restore creates a new Agent + new Sandbox, shares immutable history only.
  No inherited Vault secrets, credentials, live leases, network/device authority,
  active Processes, staged inputs or mutable security state.
- Public metadata is redacted; source locator/disclosure independently authorized.
  Logical retirement blocks new restores, retains original replay tombstone, and
  refuses unresolved restore dependencies (including task-only). Cleanup of
  retained anchors is separate, exact, fenced and idempotent. Live shared anchors
  prevent release. Rejected unpublished candidate never replans; Applied cannot
  be abandoned.
- Quiescent binding mutation is metadata-only, old full set plus incoming
  fenced, original Sandbox rev used for monotonic changed binding generation.
  Removing/reinserting identical source cannot revive old grants. Initial attach
  only unused isolated layout, existing source-bearing Agents held. Final-source
  removal blocked until safe source-free layout proof. Effectful mutation needs
  original Prepared custody.
- Closed Sandbox retains original bindings and known root/cwd reservation
  until independently authorized, proven entire-layout release. No live bound
  Agents or source hazards. Closure works without drivers; diagnostics revalidate
  retained rows on restart. Cleanup exact old bindings and shared dependencies,
  live external guard through commit. Historical source-bearing Session remains
  effect-inert after release; fresh authorized clean baseline may use released
  root. Exact Store path fencing is not physical alias/ancestor/cross-Store
  containment; trusted host must supply that.
- Managed Git cleanup only exact unchanged original restore (clean or captured
  dirty) with original Applied/Prepared descriptor and independent physical
  fences. Refuse later user edits, ignored extras, changed index/HEAD, moved/
  changed registration, missing original objects or uncertain scratch. Conditional
  private ref deletion only expected OID, no broad prune, shared object deletion
  or generic recursive deletion. Git's exact removal of locked worktree needs
  two force flags, gated on proven original content and external authority.
  Unpublished untouched registered no-checkout and exact completed candidates
  can release; arbitrary partial/scratch ownership remains unresolved.
  Production automated cleanup not claimed. Real deletion tests only in fixtures.

### C. Source-effect / runtime authority

SandboxGrant is independent of Agent ACL and ToolBinding. Live exact actor,
Sandbox, complete effective binding set + version, current host policy evidence,
physical pin and existing tool authority must intersect. Agent→Sandbox immutable.
Driver preparation is inert until final admission with complete claims. Shared
`SourceToolAuthority` uses original ToolBinding and Actor Envelope publication
fence. No model-selected ambient path or duplicate Process owner. Launch pins
and host guard travel into actual async Linux launch lane; cancellation and
revocation use original lifecycle. Pre-spawn refusal neutral; uncertain setup/
unproven descendant quiescence stays Unknown. Native blocking worker owns pinned
capability and live host guard even if awaiter drops. Real physical quiescence
record precedes logical ToolFinished; original receipt hook or restart uses
same atomic source release, no pending completion map.

Direct journal-linked claims derive reserved effect identity from exact original
ToolStarted (active Turn, actor, effect/source/site, original arguments and
writer epoch). No relaunch for same intent, even after release. Original
ToolFinished logical receipt plus separate factual physical settlement required.
Missing terminal belongs to original reconciliation owner, never fabricate.
Deferred positive proof can settle after restart; Unknown preserves barriers.
One direct journaled tool effect supported, not multiple Graph/Job nodes.

Native route: canonical parser/limits/executor/result projection via pinned
platform CapabilitySet, exact single directory, effective read/write mode,
Git admin/.git/common dir exclusions. No ambient fallback, legacy native
argument shapes, shell, Job/control/wake/Graph/remove in root-free registration
(remove requires separate durable artifact admission). Real Git resolver uses
actual Store registry, independently approved root and verified materialization
identity, blocking work off async scheduler. Weak registration-side tool
authority breaks router cycle. Each builder gets a fresh slot and exact limits.
No second policy registry. NativeSourceApproval independently pins directory,
Agent/session/branch/Store/actor; explicit grant CAS; live withdrawal waits
for admitted guards, denies new; persisted grant alone insufficient. Trusted
host owns physical resolver and provisioning. HostAgentActivation explicitly
selects route and checks original Store activation first. Held gate stays shut
across activation/Turn/context/queue until original owner integration is complete.

### D. Initial ACL and task — most recent implementation

Custom history access uses `AgentHistoryForkAccess::Custom(Vec<AgentCreateAccessGrant>)`
(Clone, no longer Copy; Private/Inherit encoding unchanged). Current destination
owner resolves exact principals in destination Domain, rejects invalid/duplicate/
owner grants, and validates explicit disclosure expansion before planning and
again at publication. Ordinary agent.create(from=...) and both restore modes
publish one initial ACL + HistoryGrant in shared constructor. No source grant
from history ACL.

InitialTask mints candidate-local queue identity, encrypted payload ref/digest,
pinned trusted execution site; old receipts decode omitted site, no-task request
fingerprint unchanged. Captured-source restore: original Prepared receipt and
complete source barrier commit before encrypted write, verify custody before
atomic publication of new Agent/Sandbox/history/ACL/Pending/Applied. Queue
remains held for source-bearing Agent. Abandonment proves source cleanup first
then discards only exact private unpublished task; no deletion of Applied input.
Normal queue owner handles published cancellation/deletion.

**Latest (0bf9bf6): task-only baseline initial input is implemented too.**
`checkpoint_restore_baseline(..., request_id, execution_site)` supports optional
task, `checkpoint_resume_baseline(..., request_id, binding, baseline_sources)`
and `checkpoint_abandon_baseline(..., request_id)` recover exact receipt.
Source-free or empty-Auto already-materialized independently authorized baseline:
no fictitious source barrier. Source-set digest pins exact canonical baseline
selection and original history/layout. Existing exclusive Store connection
guard serializes bounded local encrypted write and final publication/explicit
recovery. Vault initialized/opened before claim; Prepared before ciphertext;
reuse existing PreparedQueueCustody and AEAD checks, refuse master regeneration
while original custody exists. Resume inspects original encrypted input and
current independent authorization; never rewrites missing ciphertext or
rematerializes/replans. Applied replay before current context; Rejected terminal,
Unknown retains original custody and history dependency. No-task remains one
atomic Applied transaction. Abandon deletes private task only, never baseline
files or Applied queue item. Source-free ordinary admission, any sources held.
Do not redo this cut.

### E. Lower trusted APIs vs promoted public host surface

Current trusted Rust lower owner entry points include checkpoint list/get metadata,
history-only/empty Auto create, prepare/inspect/replay/abandon capture,
prepare/inspect/replay/abandon captured restore, baseline restore/resume/abandon,
checkpoint delete and retired-source reconciliation; Sandbox create/fresh sources,
grant set/status/preflight, named source mutation, close, restore preparation
lookup, closed-source reconciliation, typed source-effect prepare and journal-linked
settlement/recovery. These do not by themselves implement normative checkpoint/
Sandbox/Vault RPCs or production runtime provisioning. Verify replay/preflight
ordering at the actual public host boundary; do not expose locators or credentials.
Actual method names and signatures in live source are authoritative.

## 7. Remaining work and suggested next cuts

The following queue is a dependency/ownership map, not permission to promote a
new phase or to bypass concurrently owned files.

| Remaining boundary | Required closure |
|---|---|
| Source-aware Actor/Turn admission | Original Agent/Actor/TurnJournal/context/queue gates participate with live exact approval, same writer/authority and immutable binding; preserve source-free route and all current denial/recovery paths. Qualify end-to-end real approved native Actor and restart before opening only that route. Coordinate journal owner first. |
| Production independent approval | Trusted host/config/RPC supplies actual physical approval + source/provider fences; never infer from stored grant, paths or ACL. Register actual driver in owner open. Wire exact builder/activation, startup/revocation, replay-first current disclosure. No global policy registry. |
| Public checkpoint/Sandbox host RPCs | Implement normative §18/§25.4/§28–29, original Port/constructor/ACL/task owners, request replay before target/expensive preflight, bounded metadata, actual approved baseline and SourceDriver effects; no restore-specific constructor. Public list/get/create/restore/delete and associated host selection/grant/lifecycle surfaces remain unpromoted. |
| Effectful baseline materialization | Already-materialized baseline is green; actual external effects must use original Prepared descriptors and complete-set recovery before write, proper custody/fences and atomic publication. Task-only path is not a shortcut. |
| Multi-source policy and source-bearing Job/Process | Complete logical layout/physical authorization including overlapping roots, aliases, artifacts and descendants. Actual contained command integrated with original aw-process and Job dispatch/receipt owners. No frozen Bubblewrap change without promotion. |
| Incomplete original effects | Original journal/reconciliation recovers missing terminal and factual Process/native custody; never infer physical completion from ToolFinished or generic error; no second ledger. |
| Cleanup composition | Trusted host composes exact original descriptors and independently authorized source/destination/provider fences, safe whole-layout release; conservative partial/scratch reconciliation, no automatic deletion of changed user work. Verify current live dependencies. |
| Final-source removal/effectful structural mutation | Prove new safe baseline/physical isolation and exact source mutation custody; no Agent rebind or ambient fallback. |
| Concrete provider fences | For revocable proof, actual provider-held lease valid through commit. Retained identity handles alone insufficient. Materialized audience expansion remains Unknown until provider-held principal fence. |
| VaultProvider/VaultGrant | Follow sealed §25.5 and §28.10: separate Agent-owned grant refs/evidence, provider owns secret value/rotation, actor/principal + access-generation ceiling and per-use current provider authority. Safe provider-defined broker/socket/ephemeral-file/env projections into original Process; no arbitrary targets or wholesale mount. Rotation/revocation governs future projections, never claim retroactive erasure of Process material. No secrets in checkpoint, journal/receipt, logs or public metadata. |
| SourceDriver replacement/removal | Only after owner enumeration and proof of every live/retained binding, anchor and unresolved recovery schema dependency; same final registry, no new catalog. |
| Phase-3 grouped qualification | Real end-to-end physical/admission/failure-boundary tests plus strict affected checks; no false parity or publication claim. Remain Phase 3 underway. |
| Phase 4–7 | Follow active plan: Jobs own tree/cursor; final registry composition/dynamic Extensions; compatibility contraction only after drain/restart and final cross-repo qualification. |

Explicitly not green: real Bubblewrap worker-retirement and Windows-native
Process runtime tests; full production source-aware Actor dispatch; generic
provider principal/physical fence; multi-source and graph/process route;
remaining cleanup/physical policy; Vault; complete public RPC surface; full
Phase-3 qualification or publication; Phase 4–7. Broad historical Store/remote
downgrade fixtures are not claimed as new passes. The earlier broad Agent state-shell
regression fails at an unchanged retired legacy Job Event subscription call;
do not weaken intentional cutover to appease it. Fix test/owner only as its own
reviewed slice. Last focused qualification excludes it and zero-test filters.

## 8. Exact implementation chronology and validation

All signed implementation and documentation checkpoints since the published
R6 base are listed below, generated from the actual first-parent Git ancestry
at the signed implementation checkpoint. The subject is not a substitute for
the diff or grouped evidence. For any row:
`git show --stat <sha>`, `git show <sha> -- <owned-path>`, and
`git show <sha>:.agents/docs/CURRENT_HANDOFF.md` recover the exact implementation
and contemporaneous detailed record. No new synthetic tracking ledger is needed.
Historical phase-0 and release chronology remains in §4's prior handoffs.

### Phase 1 (including docs-only refreshes)

```text
97846191f45186977d262e010d540e22283dc916 Start DL-200 Phase 1 store-scope foundation
d9f53db3a96b5c8e7402b8d8b732c06a184b6dec Wire Agent owner seam
77fced26b68924db45d9251111b87725a748f5ed Make Agent recovery exact
b7059fb4c338cf3356bb9cee99f8c0ebcc6ac6ce Mark accepted Agent input
0e82f734919d6de68fa3ddbc1bba7b4d95e1775c Activate Agent owner state
10aa467b9fe73103194640991520a4f1fb8183f1 Add Domain principal groups
bcca6dd9a5aa049b3e1a20d0873ca09e7a70e533 Add group Agent access
706f6f1fd9fc3b9e431ace43014bcf0f09b71c82 Add immutable history owner
a5aa8fdd21d67358da2ab74e6c10ee8a7306a740 Add full Agent access
0db11447cb699fae64d5b1396f11dad353b4a83b Fork Agent history
0f3f3ebbfaa12e66c1aeb0f5c2a27faf53e84e2e Wire Agent from refs
05d8a74d8e22b243ae90082be99157607d9508b0 Refresh DL-200 handoff
15968db7d98cfb16553cc1bb19f48af532bc401b Add host Agent state shell
6bc8f6ffd2d68e71281811fb9825b6ad8e888efa Preempt active Agent close
e0a9562ca3e515cb5c3344e60673131501df464b Retire Agent wake recipients
91e79c44e41aca0001c58b493187fd91d713fc4e Close Agent finite work
c9501e5e42f39545414d14ccc0925040318de42b Compose stable Agent close
6bc8c979bc8a34f55d7229160d9d9bf0a26b4322 Retain root Agent Job runtime
0af6a63aad928e293c9005305eb27162e8746786 Add root Agent close seams
086ed74429073b976ac0fedc4bc61c112939676c Compose root Agent close
ed0332f432b40605b2b1814b2a9ac4c5d7e4ee61 Activate host-created Agents
53f1201e65c6b8bba6c4008af4e525cd8dd8b9f0 Publish initial Agent task
0c695a6f71a5fd0c626c13a804c263682a47bb6d Expose host Agent create
78339410710472ec51d5ff46a5c9e586b67ff30d Own logical Sandboxes
9633dfb2700911a40bc657f3c69980d01381e63e Expose Sandbox reads and close
1d4988bc0726eb9626365c46018253a233b6d332 Route non-current Agent close
426d1f894a097062c48a1b6cf8fb02bc1a31195f Authorize cross-Project Agent create
c6718fc20198550b3065f4544919a4f741ee4b56 Own staged Agent input plans
e546a75016d78b3bff78bb6e7e9833dd8f6410fc Send staged Agent inputs atomically
503706d1d3ffd3bbe5a3d4d87a943d75b567b0f0 Expose staged Agent input host API
838ea82b46417984f7e356a66e8aec1ec6eaf646 Project immutable Turn provenance
90a1b863827b1f631db8aa73fb3c75c0d9b5e889 Project finite Job provenance
03d1224ef7b2054b3856fa559dcc23ac666f341f Rebuild Agent exposure from owner state
53cb41f22c72dc47226a4a186bf627b842a56e7c Refresh Phase 1 comprehensive handoff
22df683a16841cbba6564be3672538bc909c72a5 Clarify handoff implementation boundary
7f4724f942e4d90a6eaaca77af6c528b37a2262d Expose Agent state RPCs
```

### Phase 2

```text
14b53872236d2af262d24a2ad9529c4b652c2756 Start Event projection foundation
7e54a9d248a3b9536e95a62ba1fa1886673fe346 Add private Event scan
9958b7e80b8aca8c25218b1b96893048f51e29b0 Own source Event revisions
57d3940d1c50d912e6a39058faee2fa7022f6485 Add exact Agent Event reads
b2a63f2e99af44509983052658a632ec28ccdd8c Scope Event cursor cleanup
639cebdb86ba729ff992bac4767efab0495f7a54 Wake exact Agent Event reads
1c777dcf95b7269016d77d53ce884eb8ed187911 Broaden Event reads to exact Projects
06a2164551c27531174c0a6fd4be344fb3dcaf66 Own durable Event subscriptions
016b806ff28cb6dba703d7ad30439ba026c791e2 Deliver typed Event inputs
bd18dcd2dbbcd77641d9da8a437710754fbab38a Propagate Event disclosure and causality
5a0473203e21d91915758f8c33613617aa3ed281 Publish typed custom Events
a0549147f2c2bee2791dcca5760b3057deea21d3 Expose model Event tools
53490a6d19d542c98416a6f3a67f085b4ffc73ed Own durable EventHandler receipts
8fc29093037a8e6540cdfd0da4294a4db58512d2 Prove same-store Event universes
e0c6bb3184bf87fc1bb2186ddc7f5ffb97a39c96 Cut over Event delivery ownership
```

### Phase 3 (including earlier docs-only refresh)

```text
184ea6b05643c49d34a7f3bfdbfed86f26753162 Establish SourceDriver recovery contracts
8aa536f5a093f5b49d56c78efc76eeeb928e2f9b Refresh Phase 3 comprehensive handoff
f4e0491602570039f09a2abd331fd38063523c22 Persist Sandbox source bindings
2ef25d38a94281ab86dcc1e67ba271964f0fe35e Add Git SourceDriver clean capture
fa251cca29611bece3669aeaaa2096f25126cb5e Capture exact dirty Git source trees
2f2897179134b14ffdcd10e7c8f49c7bc3307217 Restore exact Git source trees
150734408deed5ad930d43c7be9fd67459a4838d Persist immutable checkpoint source sets
e4052106a66615df01b71713aee8c851c97eb0fe Persist prepared source recovery custody
a720c066c1bd9363c610979837530defe228aac1 Fence complete source mutation sets
82015a447c60959057843db64e69409b56caca19 Bind checkpoint capture to prepared custody
21442aa443fc49d0cabbcf2d28bf10722baa84de Recover exact prepared source captures
b3e689aa06af4464277a4a08a57ef3bbc465dab7 Publish prepared checkpoints under live source fences
c0aa38e7f1c656fb4632e3a32a51eb7b9294f6af Prepare exact non-destructive checkpoint restores
f29fa6ca4ae5ef25daf76e7226767608d0783e54 Publish fresh restored Agents with held source admission
718f7982fcb54447774741ca8917718d78cfb36f Bind independent Sandbox grants to exact source authority
c6d6740e040c988dd9a2b91d321d67992605885b Fence source effects through typed Sandbox realization
81c5256f099bd839540e1d3dab8fcf243b76955f Compose source authority with the original Process launch
ad19dcd9f6db5e580d738b3de0c0e71b7f7744c2 Link source effect custody to original tool journals
eb1e6ffbf1d6c1c86273da037f1ca9ad0784b4f2 Route native source tools through pinned capabilities and original receipts
f9b97619634b1c15932584643cb52877d38e2264 Verify Git materializations and configure root-free native source tools
5fb362702bf93eeccee8308c0e57fdc45960bda4 Compose live native source approval into Actor host activation
6d93329733fa087a25e0e80c671dfed9b233240c Publish quiescent source binding changes under complete layout fences
cfa0517a09f836b309181e9bb1144330a31bbe60 Retire checkpoints and reconcile exact retained anchors
e3a63482607d40f048a1e298746e3970ccd6b289 Close source-bearing Sandboxes without releasing retained layouts
3bbe8c5a59e4dc9a75c04328f287121c400f88c9 Reconcile closed Sandbox materializations and release retained layouts
5f77c6347d4d8d015e8f81b3277d858416abaae3 Release exact managed Git restores using original applied provenance
cce7363f90059c2fa079c4c9301e22c87ad70f52 Restore exact checkpoint history into fresh destination baselines
75bda2087cab5890e90a2a6f527ade01fde36cdc Reconcile unpublished checkpoint capture and restore candidates
0dab4cc914de0374ac83a30e774b367e7854aa87 Share initial history ACL construction with checkpoint restoration
85028a4ed680760c9dbf3e198a1ec18d1c006421 Share initial task custody with captured-source checkpoint restore
0bf9bf6cbdce3d0929885198f93528572b85cf2b Restore baseline initial tasks through existing encrypted custody
```

### Latest recorded test evidence

At 0bf9bf6 (the recorded implementation validation, not a rerun during this
docs-only handoff):

| Gate | Result |
|---|---|
| Checkpoint/capture/restore | 4/4 |
| Construction receipt | 1/1 |
| Task-bearing ordinary Agent create | 1/1 |
| Sandbox owner | 4/4 |
| SecretStore | 6/6 |
| Encrypted queue restart / missing master | 2/2 |
| Strict Store all-target Clippy | green |
| Workspace all-target check | green |
| Formatting / scoped diff-check | green |

18 focused test executions at the latest cut. Prior real Git repository suite
32/32; Host 15/15 with Git and 15/15 without; native adapter 99/99; real
Process source integration and exact journal-linked custody, read/write,
symlink and Git admin exclusion, held gate and restart all qualified in their
original grouped regressions. Minimal and durable-only features were checked
at the relevant prior cuts; minimal dependency tree excluded SQLite/Git, with
two existing CLI dead-code warnings. Phase-0 published baseline: ordinary
all-target/all-feature check, shell 86/86, Graph 13/13, actual queued
Spawn-Lane cancellation/timeout and spawn refusal, strict Clippy/fmt/diff.
For exact historical results and limitations see §10 and prior handoffs.

For the next implementation, run affected real tests rather than repeatedly
requalifying everything. Example existing gates (choose the appropriate ones):

```sh
export AW_GIT="$(command -v git)" AW_BASH="$(command -v bash)"
cargo test -p aw-store --lib checkpoint_owner:: --locked
cargo test -p aw-store --lib sandbox_owner:: --locked
cargo test -p aw-store --lib construction_receipt::tests --locked
cargo test -p aw-store --lib source_barrier::tests --locked
cargo test -p aw-store --lib history_owner:: --locked
cargo test -p aw-store --lib task_bearing_create_publishes_pending_input_atomically_and_replays_exactly --locked
cargo test -p aw-store --test store aw_p6_9b2_queue_encrypted_pending_restarts_with_claim_barrier_and_writer_cas --locked
cargo test -p aw-git --features source-driver --test repository --locked
cargo test -p aw-host --features git-source-effects --lib source_process::tests --locked
cargo clippy -p aw-store --all-targets --locked -- -D warnings
cargo check --workspace --all-targets --locked
cargo fmt --all -- --check
git diff --check -- <exact owned paths>
```

Check actual test count and terminal result; zero-test filters are not evidence.
For changed shared/core/host/adapter feature boundaries run relevant affected
Clippy/all-target checks, feature variants and minimal dependency exclusion.
Workspace gates may compile concurrent work but cannot certify its correctness
or transfer its ownership. Report a blocker precisely, not a guessed green.
Do not run a production cleanup on user data merely to qualify a driver.

## 9. Safe checkpoint workflow and hand-back

1. Revalidate symbolic HEAD/main and exact last signed parent. Verify signature.
2. Inspect status/diff/staged **only** exact intended owner paths. Preserve
   concurrent work; never inspect reserved UX subtree/staging. No extra worktree.
3. Read relevant sealed sections and live owners; select one coherent slice.
4. Implement smallest actual shared primitive with real consumers. Keep
   held admission and unknown/replay semantics; do not promote incomplete routes.
5. Execute focused real regression(s), strict relevant check/Clippy/fmt and scoped
   diff. Capture honest counts and caveats.
6. Update `CURRENT_HANDOFF.md` + active plan TODO factual delta, not the shared
   global queue unless explicitly delegated. Keep earlier records as provenance.
7. Construct private index from expected parent; stage **only exact owned paths**.
   Inspect staged names/stat and diff. Verify normal index has no staged changes
   for those paths relative to parent. Commit tree with signing; check the exact
   key fingerprint. Recheck private index vs live owned files, branch, parent,
   then CAS `git update-ref refs/heads/main "$NEW" "$EXPECTED"`. Normalize only
   exact owned index paths against the new HEAD. Verify signature, HEAD and owned
   cleanliness. Never use an all-tree reset, checkout, stash or add.
8. Stop/pause and hand back commit, parent, actual tests and next boundary.
   Do not push/tag/release/deploy without separate request.

Do not make a new commit just to put that same commit's hash in a document.
The handoff beneath the new docs commit is an exact implementation checkpoint,
not the docs commit itself. If interrupted, first inspect the live repository,
recover prior owned jobs and verify actual outcomes. Do not rerun a durable
job merely because the response window ended. Do not claim completion based
only on a comment or intermediate output.

## 10. Detailed Phase-3 chronological implementation record

The following is the complete Phase-3 per-cut owner/decision/evidence record
from the signed CURRENT_HANDOFF at 0bf9bf6. It is kept as a fixed dated snapshot,
not a new normative spec. **Read in chronological order.** Each cut's “pending”
and “not yet” statements describe its then-current boundary; later entries and
§1/§6/§7 supersede them. This preserves the detailed why/how, regression results
and evolution rather than silently discarding interim decisions. The earlier
Phase-0/1/2 per-owner record remains at the same Git revision of CURRENT_HANDOFF,
and in the earlier comprehensive handoffs in §4. The sealed README/SPEC/
IMPLEMENTATION/TODO remain separate live documents.

**Phase 3 first prerequisite is now implemented locally.** `aw-agent-core::source_driver` owns the
first final SourceDriver registry leaf from day one and reuses the same private staged-registry publication
core as EventType/EventHandler. Durable `DriverKey` is only stable built-in/Extension namespace + local
driver ID; it contains no runtime generation or artifact version. `DriverSchemaPin` stores the artifact
kind (`binding|anchor|recovery`) and that artifact's adjacent schema version separately. Exact native
`SourceDriverHandle<T>` validity pins one registration revision/type/schema snapshot, while durable
`SourceDriverRegistryReader::resolve` looks up only stable DriverKey + artifact schema so unrelated leaf
publications cannot stale persisted source state.

The leaf is intentionally add-only in this first cut. SourceDriver removal/replacement is **not** exposed
until Store owns the complete set of live SourceBindings, live Checkpoint SourceAnchors and unresolved
Prepared/Unknown RecoveryDescriptors. That prevents an API caller from supplying an incomplete dependency
list and bypassing the durable pinning invariant. Later compatible replacement will mutate this exact leaf,
not migrate to another registry.

The shared source/recovery vocabulary also lands here without creating a recovery coordinator:
- `SourceName` enforces v1 `[a-z][a-z0-9_-]{0,63}`;
- `SourceAccess = read_only|read_write` and `CheckpointPolicy = required|ephemeral`;
- `SourceSetLimit` defaults to 128 and host configuration may only lower that effective limit;
- a separate absolute validator enforces the 1024-source corruption/safety ceiling;
- `RecoveryDescriptor` stores stable DriverKey + recovery schema + prepare ID + immutable prepared-source
  identity + at most 32 typed recovery fields (`id|digest|version|reference|opaque_handle`);
- `PreparedSourceOperation` shares that exact descriptor for Capture and Restore;
- `RecoveryInspection<T>` is exactly `NotStarted | Completed { result, evidence } | Unknown`;
- `ExternalEvidence` is either immutable/non-revocable identity evidence or a durable **opaque** provider
  fence handle. A held-fence handle is explicitly documented as not being publication authority by itself;
  the later lower constructor must still hold the live provider fence valid through the complete AW commit.
There is no generic credential/value blob, bearer-token field, driver-key database or second driver catalog.

All serde-backed durable values expose explicit `validate()` paths so Store-open/recovery can fail closed on
decoded state rather than trusting constructors. SourceDriver schema support is declared separately for
binding/anchor/recovery as `compatible_from..=current`; durable resolution rejects missing/incompatible
artifact schemas. The focused SourceDriver regression **1/1** proves staged publication, exact typed
implementation retrieval, stable durable schema resolution across an unrelated leaf publication,
unsupported recovery-schema rejection, the 128 effective / 1024 absolute SourceSet bounds, and the
opaque-fence/Completed recovery vocabulary. Repository fmt, full workspace all-target check, strict `aw-agent-core` Clippy and scoped diff-check are green.

Schema **v55** extends the existing logical Sandbox owner with
`sandbox_source_bindings_current`, keyed by exact Sandbox + validated SourceName. Each row retains
stable DriverKey + binding_schema, non-secret source identity/materialization locator, access,
checkpoint policy and binding revision. Existing Sandboxes migrate with an empty SourceSet, not an
inferred repository. The shared core `SourceBinding` validates names, driver/schema and bounded
opaque identities; checkpoint policy defaults to required. Project-authorized Sandbox snapshots expose
only bounded binding metadata, not protected source identities/locators.

The trusted Rust-only `sandbox_create_fresh_with_sources` uses the existing Sandbox constructor and
one transaction for the complete pre-existing materialized SourceSet. It checks the Store's effective
host bound, duplicate names, full binding shape and exact installed schemas before publication. It
does not call a driver, grant source authority or serve as an effectful capture/restore constructor.
The default bound is 128 and the host may only lower it through Store configuration; existing rows
remain readable if policy is lowered. Decoding rejects an overfilled set above the absolute 1024
ceiling. No general source-set replacement/removal or host RPC is promoted yet.

Exclusive Store open, trusted-local direct startup (currently empty installed registry), and staged
SQLite backup restore revalidate live bindings through the exact SourceDriver registry before
serving. Per-binding `compatible|recovery_required` is a durable diagnostic, not authority.
Missing/incompatible pins retain the exact binding, identity, schema and revisions; reinstalling
compatible definitions revalidates without rewriting binding truth. Only changed diagnostics are
written. No fallback driver, replay, cleanup or registry removal is introduced. Until source
realization and lifecycle support land, both explicit and legacy layout-only Agent selection refuse
source-bearing Sandboxes (no implicit empty replacement); source-bearing close also refuses.
Unexpected persisted Agent/source-bearing Sandbox associations fail closed on open. Existing Agent
Sandbox bindings remain immutable.

The grouped real Sandbox-owner regression **2/2** covers v40 layout/close compatibility and v54→v55
disk migration, atomic named-set admission, protected metadata, missing/incompatible restart,
compatible reinstall with different runtime registration revisions, direct-open degradation, staged
backup restore revalidation, lowered host limit, absolute corruption ceiling and no source-bearing
Agent admission/close. The existing SourceDriver leaf regression **1/1** remains green.
Full workspace all-target check, strict `aw-agent-core + aw-store` all-target Clippy, repository fmt
and scoped diff-check are green.

The first concrete built-in Git SourceDriver is available through `aw-git/source-driver`. The default
Git review library remains Agent-independent; trusted hosts explicitly register the concrete
`GitSourceDriver` in the existing add-only leaf with an absolute trusted Git executable. Stable key
`builtin/git` retains binding schema 1, anchor schemas 1–2 and recovery schemas 1–3
(capture 1–2, restore 3). No new registry or ambient driver installation. The driver's SourceRef identifies the local common/object directories; its materialization
pins the exact worktree/admin directory plus canonical path. The shared platform DirectoryIdentity
exposes its existing local filesystem identity, not a cross-machine resource ID or authority.
Unexpected directory replacement, alternate object databases, executable filters and partial clone
are refused. No network, ambient Git config, hooks or replacement objects enter capture.

Read-only capture planning emits the shared `PreparedSourceOperation` with a bounded canonical
recovery descriptor, candidate checkpoint/source identity, original binding and exact base commit.
Schema 2 additionally binds a Git-normalized flat tree fingerprint and real index/untracked observation.
The host must durably retain the descriptor and hold its live source barrier before execute.

The same bounded tree observation serves planning, capture and revalidation. It uses committed HEAD
plus tracked index paths, applies final working-tree contents/deletions and includes nonignored
untracked regular files. Tracked symlinks remain tree entries; untracked symlinks/reparse paths are
not traversed. Executable conversion filters, partial clones, hidden/conflicted index entries and
untracked nested repositories fail closed. Git performs normalized blob hashing in bounded batches.
Initialized submodules must themselves be clean and contribute only their exact HEAD gitlink;
uninitialized empty submodules preserve the indexed gitlink. Missing paths are deletions. No nested
object retention or fetch is implied. Unsupported native symlink representations fail closed.

Execute revalidates the Prepared observation before effects. A final tree equal to HEAD retains the
base commit. Dirty capture builds two independent private indexes seeded from HEAD, writes their exact
observed trees, and requires matching tree/status fingerprints. A deterministic synthetic commit binds
the exact prepared identity, captured tree and original base parent. The original HEAD, branch and
real index remain untouched. Both cases create one private
`refs/aw/checkpoints/<checkpoint>/<source>` ref by absent-old CAS, never overwriting an existing ref.
The typed GitSourceAnchor carries exact base/captured commit identity and source/access/checkpoint
metadata. Read-only retention validation checks snapshot-local object closure, including the dirty
base, without walking unrelated history.

Inspection reopens only the exact prepared binding and validates the operation's private ref,
commit closure, and (for schema 2) captured tree and synthetic preparation identity. Absent,
changed or damaged retention is Unknown, never automatic replay or cleanup. An interrupted capture
may leave unreachable objects or operation-private index residue for future reconciliation.
Completed returns immutable Git content evidence; the ref is not a live fence or authority. The
future Store constructor still owns durable retention and must hold AW source/cleanup barriers
through publication, including final source/HEAD revalidation. Schema-1 clean-only recovery remains
compatible and preserves its original admission and anchor semantics. No public checkpoint,
retirement or effectful Store constructor is introduced here.

Isolated Git restore now uses the same Prepared descriptor construction and existing SourceDriver.
Read-only planning binds the exact retained anchor, origin checkout, host-selected absent destination
and private canonical parent identity. A fresh linked worktree is registered at the original base HEAD,
with an operation-specific Git lock reason. Its real index is seeded from the base; dirty content is
materialized from the captured tree through a private index, without checkout of the synthetic commit.
Clean restore has no private-index overhead. Source HEAD, branch, index and contents are unchanged.
No ambient credentials, hooks, network, submodule initialization or fetch are invoked by the driver.

Restore reuses the bounded tree observation, checking the actual base index independently from the
captured tracked-path context. Captured symlinks and ignored-but-tracked additions are restored even
when untracked relative to the base. Unknown extra files are refused. Unchanged gitlinks remain empty
uninitialized directories; deleted gitlinks are absent. New/changed gitlinks and directory replacements
of base gitlinks require separate materialization and fail closed before the effect. Destination private
custody must be platform-supported. The driver does not grant access to shared Git metadata.

Read-only recovery checks exact registered detached base, operation lock reason, retained anchor,
destination identity, base index and final contents. Missing, partial or changed candidates remain
Unknown, never blindly retried or deleted. Completed mutable materialization returns a HeldFence
identity for the required live AW local source/destination barrier; neither that handle nor Git's
worktree lock supplies authority. The Store publication owner must acquire/retain the real barrier
through commit. Candidate retirement, cleanup, grant realization and the durable Store constructor
remain pending; no automatic destructive cleanup is introduced.

The grouped real Git regressions and full `aw-git --features source-driver` suite **32/32** prove
clean/dirty capture and retention/restart, schema-1 compatibility, effect-free planning, exact
tracked/untracked contents and gitlinks, clean/dirty restore at original base after source HEAD
moves, preserved indexes, explicit private candidate identity, partial checkout and changed
content/index/lock/parent refusal. Strict Git feature Clippy, default-feature-independent Git
all-target check, full workspace all-target check, repository fmt and scoped diff-check are green
on L5. No Windows-native runtime qualification is claimed.

Schema **v56** adds `checkpoints` and `checkpoint_sources`, starting empty on migration.
The core SourceAnchor carries DriverKey + anchor_schema, immutable version/retention identities,
name and captured access/checkpoint policy, and bounded typed non-secret identity fields. The
same identity-field validator serves recovery descriptors (existing RecoveryField aliases/wire
unchanged). SourceSet validates coverage, unique names and the shared effective/absolute source
bounds. Git converts its typed clean/dirty anchors to/from this common envelope without losing
base/captured OIDs or private retention identity. Store has no Git dependency.

Checkpoint rows retain exact sealed HistoryBase/head and immutable source Agent identity,
coverage, creator/note/time and indexed authenticated request provenance. A live checkpoint's
generated FK retains the existing HistoryBase; retirement can preserve original identity and
replay without that live root. Source rows retain only immutable driver anchor data and captured
layout metadata. SQL protects immutable anchors and live source retention; compatibility diagnostics
can change. The lower transactional publication helper admits the complete set and resolves exact
anchor schemas; it is private, with source-bearing use limited to storage qualification until the
effect-fenced constructor lands. No production caller can inject arbitrary source anchors.

Trusted Rust-only history-only construction uses the existing latest-settled-history seal and
current Agent view authority; the trusted host must admit checkpoint-create capability and pass its
stable scoped envelope request identity. Indexed replay lookup precedes target resolution; exact
replay preserves the original checkpoint even after newer history or retirement, changed request
semantics refuse, and lost view prevents payload disclosure. No Agent rev/ACL/history-pointer
mutation and no external effects. Metadata get rechecks current view and exposes source name,
driver/schema, captured maxima and schema diagnostic only; protected source/anchor/retention
identities remain withheld. No public checkpoint RPC or source-bearing create/restore is promoted.

Existing owner/direct startup and staged backup restore now share one read-side registry snapshot
and one compatibility transaction for bindings and retained checkpoint anchors. Missing or
incompatible artifact schemas retain exact durable truth and mark recovery_required; compatible
reinstallation clears diagnostics without rewriting identity or advancing Agent/Sandbox revs.
Retired anchor rows awaiting cleanup remain dependencies until removed. This is schema
compatibility, not evidence of actual retained objects. The registry remains add-only; v57 adds unresolved recovery descriptor custody/pinning to
the existing construction operation receipt, not a speculative replay catalog.

The grouped real disk checkpoint-owner regression **1/1** covers v55→v56 migration, settled
history during an active turn, replay/current ACL, revision neutrality, immutable source storage,
bounded complete-set admission, metadata redaction, incompatible restart, compatible reinstall,
staged restore/direct open and hard corruption ceiling. Existing Sandbox owner **2/2** and
SourceDriver leaf **1/1** remain green. Git feature suite **32/32** includes real typed anchor
roundtrip. Strict affected-crate all-target Clippy with the Git source-driver feature, full workspace
all-target check, repository fmt and scoped diff-check are green.

Schema **v57** extends the existing immutable construction audit receipt family, not a new
operation/replay table. One exact replay index spans the historical task-only action and the
current typed construction receipt. Existing task-bearing Agent creation uses the shared
claim/lookup/CAS transition functions; historical receipts decode without rewriting audit
facts and recover their original stable creator from the matching security audit fact.
The source-preparation index uniquely reserves the operation-owned prepare identity.
Current receipts carry semantic operation, authenticated scope/creator, origin Agent, original
request/fingerprint, typed candidate IDs, optional initial-task custody and an optional complete
PreparedSourceSet. Ordinary task-only creation preserves its established scope and fingerprint
semantics; full contextual replay/preflight ordering remains part of the shared constructor cut.

The core PreparedSourceSet validates the existing effective/absolute source bounds, unique names
and effect identities, common operation and owner-minted preparation identity; descriptors retain
exact DriverKey/recovery schema and bounded non-secret fields. Capture claims identify their
candidate checkpoint; restore claims identify the fresh Agent/Sandbox candidate. Complete schema
admission and claim happen transactionally before any future external effect. Exact request or
prepare-ID reuse cannot create another claim. History-only checkpoint creation and task-free Agent
creation cannot consume a previously Prepared effectful request under changed semantics.
Full descriptor data stays in the owner-private audit receipt; security audit metadata receives
only operation/state, avoiding disclosure and duplicate large descriptor payloads.

Owner/direct startup and staged backup restore now also stream the indexed initial source
claims, resolve their exact current receipts, and validate unresolved per-source recovery pins
against the same registry snapshot as bindings/anchors. The current receipt must preserve original
candidate and descriptor identity. Compatibility is a derived diagnostic, not a rewrite of the
immutable receipt or authority to execute. Missing/incompatible definitions preserve Prepared/
Unknown custody; compatible reinstall resolves the same durable schema regardless of runtime
registration order. A lower host limit cannot erase old dependencies. No driver is invoked on open.
Source-bearing claims cannot become Applied or Rejected through the task-only transition path;
that requires future proven publication/cleanup. No source-bearing production constructor or
candidate resource is exposed by this slice.

The grouped construction-owner disk regression **1/1** covers v56→v57 migration and legacy
receipt decoding, exact named capture/restore custody, duplicate/mismatched/unsupported/over-limit
claims, shared checkpoint replay namespace, no public candidates, CAS Unknown, schema degradation/
reinstall and staged backup restore. The actual task-bearing Agent create/replay regression **1/1**
passes through the new receipt owner. Checkpoint owner **1/1**, Sandbox owner **2/2**, SourceDriver
leaf **1/1**, strict affected-crate all-target Clippy, workspace all-target check, repository fmt and
scoped diff-check are green. The broader Agent-host test group is **1/2**: its unchanged
legacy nonempty Job Event subscription fixture is denied by the v54 cutover; this slice does not
change that Event owner or claim the broader group green.

The Store-local source mutation barrier reuses the existing local coordination execution-lease
owner. The validated SourceMutationSet derives one stable scope per DriverKey + SourceRef,
deduplicating names/worktrees/artifact schemas of the same source without weakening the original
named-set bound. The same scope derivation accepts binding or anchor sets. The exclusive persistent
Store owner acquires the complete set in one transaction, under its operation-owned preparation ID.
Source claims last for the owner incarnation (no timed renewal); acquisition refuses both active
claims and hazards. Unrelated source sets may proceed. No new lease table, registry or migration.
The ordinary timed coordination admission and source-set acquisition share the same lower lease
mechanism and source acquisition reaps/checks the owner once for the whole set.

The non-cloneable host-only barrier checks exact StoreScope/process/lease generation and preparation
identity. Transactional settlement can release all scopes in the final AW publication commit;
rollback retains all claims. Explicit Unknown preserves hazards; dropping an unsettled token
never releases it, and an owner restart converts abandoned active claims into hazards. The raw
generic write/execution lease and hazard-resolution APIs cannot acquire, renew, settle or release
reserved source scopes. The existing fresh Sandbox source metadata publication checks the same
scopes inside its transaction. No driver effects, source grants or model/RPC admission are added.

This is a Store-local coordination primitive, not proof that arbitrary filesystem writers or
another Store are fenced. Source-bearing Agent execution stays closed until its Process/effect
admission and structural Sandbox mutation share this barrier; cross-Store/external authority
needs the reviewed driver/provider fence. An unresolved barrier is intentionally not recoverable
by a generic lease release; the recovery owner must inspect the exact operation first.

Grouped source-barrier disk regression **1/1**, affected coordination regressions **3/3**,
Sandbox owner **2/2**, construction receipt **1/1**, strict Store all-target Clippy, full workspace
all-target check, repository fmt and scoped diff-check are green. Unchanged Git/Phase-2 suites
were not repeated.

Trusted checkpoint capture preparation now reads the exact current named Sandbox bindings, selects
all required or an explicit nonempty named set, resolves its binding schemas, checks current Agent
view and open same-Project Agent/Sandbox placement, and fences the settled HistoryBase plus legacy
active-run/hazard boundaries. The lower source-bearing seam refuses empty auto sets before planning;
the eventual public auto wrapper must use history-only construction for that case. The independently
authorized host supplies a read-only planner outside SQLite, receiving the bounded canonical binding
revisions and owner-minted checkpoint ID. Before any effect, one transaction repeats the exact
observation, resolves recovery schemas, acquires the complete mutation scopes and commits the
existing Prepared receipt. No candidate checkpoint is published. Replay checks precede target
resolution/planning; partial, mismatched and stale source plans refuse.

The receipt now retains exact selected binding revisions, Sandbox rev, history base, current
Agent access generation, selection and note. This additive optional capture boundary is decoded
alongside prior v57 receipts and checked for immutable equality and binding/recovery schema
dependencies during startup inspection. The live non-cloneable PreparedCheckpointCapture exposes
the exact trusted driver plans and revalidates receipt, leases, history, placement and ACL together.
Its Unknown transition and whole-set hazard settlement commit atomically even after view
revocation. No generic release or source-bearing terminal publication path is opened. Actual
source capability and external fence admission remain the trusted host/driver responsibility;
source-bearing Agent realization and writer integration are still closed.

The grouped capture-preparation disk regression **1/1** exercises a real active/settled Turn,
required and named selection, stale binding/history, missing/partial selection, replay and
revocation, durable exact receipt + active barrier and atomic Unknown hazards. Source-bearing
binding rows in this regression are a test-only fixture, not a production realization path.
Checkpoint owner **1/1**, source barrier **1/1**, construction receipt **1/1**, Sandbox owner
**2/2**, task-bearing Agent constructor **1/1**, strict Store all-target Clippy, full workspace
all-target check, repository fmt and scoped diff-check are green.

The same capture token now supports read-only inspection for fresh and recovered operations.
Trusted recovery locates the original unresolved receipt by authenticated caller/request identity,
checks current Agent view and exact compatible binding/recovery schemas, and atomically reclaims
only that receipt's complete source hazard set. Existing execution lease generations advance
under the exclusive owner; live, missing, released, foreign or prior-restore-generation claims
cannot be substituted. Recovery does not re-admit the old set under a lowered new-operation
limit. There is no new operation claim, replanning, automatic execution or generic hazard release.

The trusted inspector receives the complete original binding/descriptor set and compatible registry
reader outside SQLite under the live barrier. Only a complete ordered set of matching completed
anchors and validated evidence returns InspectedCheckpointCapture. Current receipt, disclosure
and barrier are rechecked after inspection. Partial, NotStarted, Unknown, mismatched or failed
inspection preserves whole-set Unknown custody. The non-cloneable inspected token exposes
anchors and evidence identities, not execution or publication authority. A stale current source/
history boundary may be inspected with independent source authority, but fails Store-side
revalidation; a saved external fence handle is never a live provider fence.

The grouped capture-owner regressions **2/2** exercise exact original descriptor inspection
after a real disk owner restart, missing drivers, live barrier exclusion, lost/partial fixture
effects, recovery without a second Prepared claim, stale placement, wrong anchor and NotStarted
refusal, and current view revocation. Test-only source-bearing Agent association is removed
before restart and reinstated only for boundary qualification; the production realization gate
is unchanged. No public checkpoint publication or automatic cleanup is introduced.
Source barrier **1/1**, construction receipt **1/1**, checkpoint owner **1/1**, affected
coordination **1/1**, strict Store all-target Clippy, full workspace all-target check,
repository fmt and scoped diff-check are green.

Inspected captures now publish through one shared source-bearing construction boundary.
Core SourcePublicationProof distinguishes revalidated immutable/non-revocable evidence from
an actual provider-owned SourcePublicationFence guard; the latter must guarantee the exact
evidence and authority until dropped. Immutable content alone is not non-revocable authority,
and a saved HeldFence handle cannot enter the immutable branch. The trusted verifier receives
the exact original named descriptors, bindings, anchors and inspected evidence outside SQLite.
It must revalidate actual driver results, source/capture authority and fingerprints. The proof
set is complete and identity-matched; guards are owned through commit or rollback (static
generic dispatch, no new registry). This seam relies on reviewed host/driver implementations,
not a claim that all concrete provider fences are implemented.

The private shared construction receipt publication function checks the original unresolved
receipt and exact preparation-owned barrier, invokes the existing resource owner inside one
immediate transaction, verifies the candidate result, records Applied and settles the whole
barrier atomically. The checkpoint owner revalidates current view/access generation, exact
Sandbox/source revisions, settled HistoryBase, quiescence and schemas in that transaction.
Checkpoint row, all anchors, local checkpoint.created commit-log provenance, Applied receipt
and released source claims have one commit boundary. Failed verification or rollback preserves
Unknown custody and source hazards; no partial public resource. The guards are dropped only
after the transaction and Store connection guard finish. No Agent revision fanout; optional
public Agent changed Events remain separate.

History-only and source-bearing replay share the indexed checkpoint result lookup and original
semantic fingerprint; the trusted source-bearing replay method returns the same disclosed
published snapshot without planning/inspection. Unresolved claims remain non-retryable and
changed semantics refuse. Source-bearing Agent realization and public host RPC remain closed.

Grouped capture-owner regressions **2/2** now also cover final-transaction view revocation
during external verification, saved-fence-handle refusal, actual fixture-provider read guard
held through commit/rollback, rollback after partial anchor insertion, exact Applied replay
and released complete-set leases. Checkpoint owner **1/1**, construction receipt **1/1**,
source barrier **1/1**, task-bearing Agent create **1/1**, SourceDriver **1/1**, strict
Core/Store all-target Clippy, workspace all-target check, fmt and scoped diff-check are green.

Restore now has a trusted lower preparation/inspection path for source-bearing checkpoints.
It resolves the original live checkpoint's exact retained HistoryBase (never the source
Agent's newer head), uses the existing Derive/Share/HistoryGrant audience checks and
destination Project writer authority, and requires independent host source/materialization
authorization. Private and current inherited access use the ordinary history-fork rules;
cross-Domain inherited ACLs fail closed. Custom initial ACLs, task custody and history-only
baseline restoration remain pending. The existing exact-history constructor accepts the
retention owner's resolved source; there is no restore-specific Agent constructor.

The bounded immutable checkpoint SourceSet is referenced by ID and set digest, not copied into
a second source owner. The same receipt retains the original request fingerprint, checkpoint
history and coverage, destination Project/writer epoch, title/access, host binding digest,
fresh Agent/root/branch/Sandbox IDs and complete per-source restore descriptors. The unresolved
receipt is a retention dependency; retirement/cleanup must preserve the retained anchor rows
until recovery completes. Additive receipt fields decode old v57 facts; startup resolves both
anchor and recovery schemas. No migration.

Read-only planning precedes one transaction rechecking current authority, exact checkpoint,
destination writer/layout and absence of private candidates. Capture and restore reuse
claim_sources_in, require_current_sources_in and mark_sources_unknown in the existing receipt/
coordination owner. No external effect precedes Prepared + whole-set barrier commit. Restart
inspection reclaims only the original hazards and inspects the original descriptors, never
replans. Complete ordered binding results must preserve captured names, driver/source
identities, access maxima and checkpoint policies; current compatible binding schema and
evidence are checked. Partial, mismatched, failed or unknown inspection keeps whole-set
Unknown custody. A retired checkpoint cannot pass final restore revalidation.

The grouped restore disk regression **1/1** covers retained history after source advance,
shared exact-history constructor in a rolled-back transaction, view-only denial, no empty
source fallback, private fresh IDs, replay, changed layout, missing drivers, partial fixture
effects, exact restart recovery and retirement refusal. No actual source-bearing Agent or
Sandbox is published by this slice; the existing source-bearing realization gate remains
closed. Concrete provider effect and fence integration is still separate.
History owner **4/4**, capture owner **2/2**, checkpoint owner **1/1**, construction receipt
**1/1**, source barrier **1/1**, task-bearing Agent create **1/1**, strict Store all-target
Clippy, full workspace all-target check, fmt and scoped diff-check are green.

Restore now consumes the shared source publication boundary. The trusted verifier receives
the exact inspected binding results and original anchors/descriptors, validates destination
isolation and source authority, and returns the complete live publication proof set. Final
Store transaction repeats retained history, current destination/writer and source compatibility
checks. Known existing same-Project layouts refuse fresh restore. Physical isolation, including
path aliases/external writers, still belongs to the reviewed host/driver verifier.

The existing Sandbox owner publishes the private candidate with all restored bindings, and
its constructor-owned FreshSandbox token enters the ordinary resource/Agent/exact-history
constructor. Initial selection never creates an intermediate auto Sandbox, never rebinds an
existing Agent, and checks the fresh same-Project layout. Agent, Sandbox, HistoryGrant,
commit-log provenance, Applied receipt and complete source lease settlement share one commit.
Failed publication rolls back every resource; the original receipt and hazards remain
recoverable. The replay lookup uses the original request fingerprint and current destination
Agent disclosure, even if the checkpoint is subsequently retired.

Source-bearing restored Agents are discoverable/readable with ordinary admission held. This
is not a second publication state or a source grant. The shared source-execution gate denies
legacy Session activation/model context, future Actor admission, queue Claim and attempts to
open admission; auto Sandbox selection does not fall back to a source-less alias of the same
layout. Startup accepts only held quiescent source-bearing associations with exact layout/
Project placement; incompatible driver schemas degrade binding metadata without erasing
the published Agent. No source-bearing runtime effects are enabled, and no prior runtime
authority, credentials, leases, staged inputs or Vault state are copied. The host/driver
realization and SandboxGrant admission cut is still required before these Agents may execute.

Grouped restore **1/1** now also exercises actual atomic publication of the fresh held Agent
and Sandbox, exact retained history, failed HistoryGrant insertion rollback, lease settlement,
current replay after checkpoint retirement, restart with missing/reinstalled driver and
direct/model/queue/open-admission refusal. Capture **2/2**, Checkpoint **1/1**, Sandbox **2/2**,
History **4/4**, receipt/barrier/task-bearing create **1/1 each**, Actor admission **2/2**,
Session view **6/6**, strict Store Clippy, workspace all-target check, fmt and scoped diff-check
are green.

V58 adds agent_sandbox_grants_current, one durable evidence row per exact Agent/Sandbox
binding. No grants are synthesized from existing Agents, source bindings, Project authority
or restored history. The trusted host supplies independently authorized exact Agent,
Sandbox, actor PrincipalId/stable user, policy ref/digest and authority ref/generation,
plus named source ceilings pinned to DriverKey, SourceRef and binding revision. Issuance
checks current Project writer authority, open placement, exact actor Submit/access
generation and all compatible current binding pins. Revoke retains a monotonically
increasing grant revision; stale CAS or source replacement cannot follow a name to
another binding. Unchanged issuance is idempotent. Grant changes do not fan out Agent
or Sandbox revisions and do not claim to revoke an existing Process.

The lower trusted preflight checks current Agent/Project placement, actor/access
generation, grant revision/state and independently supplied live host policy identity.
Exact current binding schemas/identities must match the recorded and host-authorized
pins. Effective source mode intersects binding maximum, persisted grant ceiling,
current host source ceiling and current tool ceiling. Missing names grant no access.
Core SourceAccess::intersect/permits and NamedSourceAccess are reusable; actual
physical mount/network/device policy remains in its existing owner. SourceGrant
preflight is a read-only observation, not a capability or durable authorization to
execute. Direct exact actor ceiling only in this cut (group-backed host policy may
authorize an exact actor; no group-wide grant expansion). Source-bearing Agents
remain held, including after successful grant issuance/preflight. Actual host policy
resolver, typed SandboxDriver realization and live effect/writer participation are
required before enabling source-bearing runtime execution.

Grouped grant regression **1/1** covers populated v57→v58 disk migration, absence
of implicit grants, independent authority on a shared Sandbox, current actor/ACL
generation, source/host/tool maxima, mismatched host subject and stale policy/source
pin refusal, revision-neutral grant issue, revoke/reissue and missing/reinstalled
driver restart. Test-only source insertion into held shared Sandboxes does not
enable production structural mutation. Existing Sandbox owner **2/2**, checkpoint
owner including capture/restore **4/4**, receipt/barrier/SourceDriver **1/1 each**,
strict Core/Store all-target Clippy, workspace all-target check, fmt and scoped
diff-check are green.

The final typed SandboxDriverRegistry leaf now uses the existing StagedRegistry
publication primitive and the shared NativeDefinition implementation custody also
used by SourceDriver. Add-only until live/unresolved execution dependencies can be
checked; typed handles bind the owning registry and exact registration. No physical
Sandbox policy or Process owner is introduced.

Trusted host source-effect handoff now resolves a live policy/tool guard outside
SQLite, observes the exact current grant and requested named modes, pins the
destination writer/layout/Store scope, and prepares an inert driver capability
outside the transaction. The one-shot start repeats that observation under the
existing complete-set mutation-barrier transaction before handing the capability
to the original effect owner. Read and write source exposures both participate.
The host guard is retained through the start future and dropped before the
existing effect owner waits/settles. The caller must own durable operation intent
and its exact effect ID; the handoff adds no independent execution/replay ledger.
No source-bearing Agent runtime route uses this seam yet, and held admission stays
closed. Reviewed concrete host resolver, driver containment and runtime effect
ownership remain required; the frozen physical Sandbox plan is unchanged.

The source-effect lease settles independently of current grant revocation.
NotStarted releases without mutation revision; factual Settled of a write-capable
effect advances Sandbox rev once with local source-change provenance and lease
release in the same transaction. Unknown retains the whole hazard set. Abandoned
claims stay fenced; exact effect-owner recovery and public Sandbox changed Event
projection remain pending. No synthetic Agent rev fanout.

Grouped effect regression **1/1** covers actual fixture file handles and writes,
typed registration/cross-registry refusal, stale grant at start, guard lifetime,
complete read/write exclusion, post-revocation settlement, no-start neutrality
and Unknown across restart. No production containment or Process launch is claimed.
All Sandbox owner tests **4/4**, checkpoint/capture/restore **4/4**, receipt/barrier/
SourceDriver **1/1 each**, strict Core/Store all-target Clippy, workspace all-target
check, fmt and scoped diff-check are green.

The SQLite-only aw-host source-effects feature now consumes the exact prepared source
effect through the original PipeProcess / aw-process owner. ProcessToolAuthority
composes the independent live source-policy guard with the original authenticated
ToolBindingAuthority evidence (exact Process effect, actor and Sandbox scope).
Both read-side preflight and the final source-claim commit use the existing synchronous
ToolBinding publication fence; no synchronous lock crosses await. Revocation after
that admission uses the original cancellation/authority-loss signal through the spawn
control and the original Process owner's wait. No new ToolPolicy grant is minted.

PreparedPipeLaunch carries the trusted driver's already-built command and typed
launch pins, not a layout-only PipeSpec fallback. All PipeSpec/driver commands share
the same existing output preparation and aw-process spawn path. start_with_authority
transfers the source-policy guard together with the capability into the existing
spawn control's lane-owned cancellation probe; caller drop during queued/actual spawn
cannot release those pins before the lane finishes. Ordinary start keeps its guard
in the owning start future for non-detached effects. No new queue, Process lifecycle,
physical Sandbox implementation or per-launch registry is introduced.

PipeLaunchFailure preserves definite NotStarted vs Unknown from the actual shared
runtime, without fabricating ProcessTerminal. The original effect owner receives the
actual PipeProcess plus source custody, or the launch failure plus source custody,
and must record its original effect fact before settling. SourceProcessLease uses
the actual known ProcessTerminal and reviewed driver proof of source quiescence;
a stop operation reaching a live scope or an empty Unix process-group observation
alone cannot prove descendants cannot still mutate sources. Unproven quiescence
preserves Unknown. Output completeness remains independent of physical settlement.
NotStarted releases without Sandbox rev; settled write-capable effects advance it
once through the existing Store settlement transaction. Terminal facts remain with
the original owner, including if settlement fails.

Grouped host regression **1/1** executes a real fixed trusted fixture Process with
current ToolBindingAuthority, driver pins and a real disk Store; revoked preparation,
pre-cancel and OS refusal, actual source mutation, original receipt, post-revocation
settlement and unproven quiescence across restart. It is not a proof of arbitrary
shell containment. No model/RPC launch path has been promoted. Existing physical
Bubblewrap BwrapPlan owns its own child; do not route it here by creating a second
Process owner or bypassing frozen physical work. Held source-bearing Agent admission
still refuses legacy Turn/tool/queue routes. Host **14/14**, existing PipeProcess
**27/27**, Sandbox owner **4/4**, strict Host/Adapter/Store all-target Clippy,
workspace all-target check, minimal build and fmt/diff-check are green. Minimal
normal dependency tree excludes aw-store/rusqlite; minimal check retains the
two existing CLI dead-code warnings (configured_agent_options/local_provider_account).

Direct journaled tool source effects now use SandboxEffectOrigin::Tool {turn_id,call_id}
and the original live ToolBindingSnapshot. Admission resolves the exact active original
ToolStarted on the authoritative Agent/Turn, verifies unique intent/no terminal,
initiating actor (original AuthoritySegment or ordinary run identity), source/effect/site,
current grant and admitted writer epoch. The source claim ID derives from that immutable
run_events sequence. ProcessToolAuthority supplies its exact original tool binding and
cannot use an unlinked Host origin. Generic trusted non-tool host operations retain
their existing seam; the journal-linked ID namespace is excluded from raw barriers.

The existing immutable commit_log owner records one local source custody fact atomically
with complete-set lease acquisition, keyed by the original ToolStarted. It retains
canonical named effective modes and one exact versioned-binding set digest, Sandbox/
Store-generation/driver identity and the original journal pointer. No argument/output
or materialization copy, new table, execution ledger, or runtime authority is introduced.
An already claimed original intent cannot launch again even after source scopes release.
The existing original ToolFinished is the logical receipt authority. Known source release
requires that unique matching terminal, independently proved physical quiescence/no-start,
and the live exact barrier; release provenance references the terminal sequence and commits
with lease release and the existing Sandbox rev advance. A missing/mismatched terminal
leaves Unknown, rather than creating a synthetic receipt.

Trusted terminal-linked recovery checks current View/Project writer, original immutable
claim/terminal and Store generation, exact complete binding set and compatible SourceDriver
schemas. It reclaims only the original hazards, inspects outside SQLite, and settles via
the same source owner. No current tool/SandboxGrant reissue is required for factual
settlement; the trusted inspector separately authorizes inspection and proves quiescence.
Unknown preserves hazards. Released custody returns the prior disposition without
reinspecting, rerunning or advancing Sandbox rev. Incomplete original tool receipts still
need their original journal/reconciliation owner; this does not fabricate a ProcessTerminal,
infer physical quiescence from ToolFinished, or yet support multiple Job nodes per tool.

The existing grouped host regression now uses real TurnJournal begin/Assistant/ToolStarted/
ToolFinished/finish and real fixture Processes. It covers missing intent, duplicate prepared
launch, reserved identity, no-start terminal, missing terminal refusal, actual receipt,
unproven physical settlement, missing driver restart and exact recovered release/replay.
Only the test associates an admitted source-free Turn with a held source-bearing Sandbox.
Host **14/14**, Sandbox owner **4/4**, checkpoint/capture/restore **4/4**, source barrier
and construction receipt **1/1 each**, strict Host/Store all-target Clippy, workspace
all-target check, fmt and scoped diff-check are green.

The direct native filesystem integration now uses PreparedNativeRequest, the original
canonical parser/limits/executor/result projection shared with the ordinary rooted tool
adapter. No second filesystem engine or compatibility fallback on source-aware calls.
NativeFilesystemDriver pins the independently authorized exact source directory via the
existing platform CapabilitySet/PreparedGrant owner, compares the physical root identity,
and restricts the capability to the effective read/write mode and original tool root.
Initial admission is one directory and exactly one source in the Sandbox; multiple or
overlapping source layouts need a reviewed complete physical policy. Source materialization
verification and independent physical authority remain with the trusted host resolver, not
caller-supplied model paths. No arbitrary shell/remote containment promotion.

SourceFilesystemRoute installs explicitly through the original OperationRouterSlot and
Agent ToolResult hook; exact Agent/Session/branch, direct host tool, original actor/source/
effect/site, ToolBindingAuthority and Actor Envelope checks are reused. It refuses Graph/
Process/control/legacy native arguments rather than falling back to the ambient executor.
Installation refuses another tool authority or an occupied router slot. A weak registry
authority reference breaks the route→registry→slot ownership cycle; invocation upgrades
only while the effect is live. Native and Process share SourceToolAuthority. Tool origin
now carries the full original ToolCall so the actual arguments are compared against the
immutable ToolStarted; they are not copied into durable source custody. The source barrier
and current authority commit precede the original blocking worker; its pinned directory
and live source-policy guard stay with the worker even when the awaiter is dropped.

Actual tool return precedes ToolFinished. defer_until_tool_finished persists one compact
positive source quiescence/no-start disposition in the existing local custody facts, keeping
the complete barrier hazardous until the matching original receipt commits. ToolResult
settles that exact claim using the original actor and no new effect authority. Restart
manager recovery consumes recorded proof without another inspection or launch. Reclaim,
release fact, optional Sandbox rev and complete lease release share one transaction for
recorded proof; failure rolls all back. Unknown still requires original inspection.
No pending in-memory completion map, additional table, duplicate tool receipt, or second
execution lifecycle. The callback does not infer quiescence from a logical result.

Grouped native host regression exercises real pinned read/write, symlink escape denial,
changed original arguments refusal, no fallback, original TurnJournal receipt and post-
receipt hook, and missed hook followed by disk restart/release without reinspection.
Dropping the Agent/route releases Store ownership. Held source-bearing Agent admission
is still closed; the route is an explicit reusable host composition, not yet installed
by the production Actor Service. The concrete Git resolver is covered by the next slice below.
Host **15/15**, native adapter **99/99**, router **3/3**, tool binding authority **6/6**,
Sandbox **4/4**, checkpoint/capture/restore **4/4**, source barrier/receipt **1/1 each**.
Strict Core/Host/Adapter/Store all-target Clippy, workspace all-target check, minimal
build and normal dependency SQLite exclusion, fmt and scoped diff-check are green
(minimal retains its two existing CLI dead-code warnings).

GitSourceDriver::verify_materialization now checks an independently approved absolute
checkout path and local directory identity before Git inspection. It reuses the original
binding_repository/source+checkout stamps and returns the Repository's retained identity
pins. A replaced directory or repointed Git administration mapping cannot inherit the
original binding. Dirty mutable content is not mistaken for a restore fingerprint.
The actual SourceDriver registered in SessionStore is looked up by typed handle; no
duplicate registry, durable registry revision or new source grant.

GitNativeSourceResolver composes the current independent host guard and physical approval
with exact Store SandboxGrant preflight, selects one authorized compatible Git binding,
and verifies its materialization. The original checkout pin stays live until the native
CapabilitySet pins that exact directory in the requested effective mode; no launch-time
pathname reopening. Native source realization excludes the checkout's .git pointer/
directory and actual Git admin/common directories within the root, using existing
capability exclusions. This is not a new Git process sandbox or a claim about arbitrary
external writers/aliases. Independent physical policy and private-artifact registry still
come from the trusted host, never from the persisted SandboxGrant alone. Source
verification runs on a blocking worker, before the existing effect claim; final admission
rechecks the exact selected binding/authority/layout as before.

SourceFilesystemRoute::configure now uses configure_routed_native through the existing
adapter registration/policy/parallelism owner and original router/hook. The selected
canonical native tools have no ambient backend, even if the router is removed. No root
open or private-artifact reconciliation during registration; no Jobs, shell, wake/control,
legacy native shapes or remove without separate durable private-artifact admission.
Explicit tool selection only, same builder authority and limits; no replacement of an
occupied router slot. This is the reusable host builder seam for source-aware activation.
The optional aw-host/git-source-effects feature is enabled by the product workspace
feature; generic source-effects-only hosts do not need Git.

Existing grouped native regression runs with the actual Git driver when enabled (and
with the original generic fixture otherwise), real source read/write, .git exclusion,
no ambient root during registration, original journal/receipt and restart settlement.
The existing Git restore regression checks native realization of the exact restored
binding and wrong root/physical identity/repointed .git refusal. No new production
Actor Service admission is enabled: HostAgentActivation still requires the independent
live host policy resolver and source-aware admission across activation/queue/journal/
context. Do not loosen those gates merely because a configured native route exists.
Git repository **32/32**, Host **15/15** with Git and **15/15** without Git,
native adapter **99/99**, router **3/3**, Sandbox and checkpoint owners **4/4 each**.
Strict Git/Host/Adapter/Store all-target Clippy, workspace all-target check, minimal
build with no Git/SQLite normal dependencies, fmt/scoped diff-check green. Minimal
retains the two existing CLI dead-code warnings.

NativeSourceApproval owns one explicit independently approved source directory and
exact Agent/actor/Store binding, retains its physical identity pin, and derives the
policy digest from the actual native approval. It is not a registry or a reconstructed
persisted grant. The trusted host supplies the source binding, directory access, original
private-artifact owner and stable authority identity/generation; it must not reuse a
withdrawn generation. Publication uses the original Project-writer-authorized
SandboxGrant CAS. Live withdrawal prevents new reads, waits for admitted guards and
releases the pin permanently; it does not fabricate a Process stop or automatically
mutate durable grant evidence. Current Store grant and tool/Actor authority remain
independent requirements. Trusted host lookup now has an exact authoritative
AgentExecutionBinding and live Store-owner identity check.

GitNativeSourceHost composes that approval, the actual registered Git SourceDriver,
and the existing typed native realization handle. Verify materialization against the
independently approved physical directory, revalidate live authority at resolution,
refuse non-native or beyond-ceiling selection, configure one root-free Agent builder
with a fresh per-build router slot, and preserve exact original receipt settlement.
No automatic grant or ambient path fallback. A persisted grant without live approval
does not authorize execution.

HostAgentActivation has an explicit workspace-feature Git native host selection;
the original Store activation gate runs before legacy tool/root realization or the
native builder. Native selection would install only the approved tools, no Job runtime,
wake/control capabilities or inherited ambient router. The production source-bearing
gate remains closed across activation, queue, model context and journal. This slice
provides the host composition seam but does not claim a live source-bearing Actor,
production config/RPC issuance, or physical Process containment. Other agent journal
work was preserved.

The existing native grouped regression exercises the concrete approval owner in both
Git and generic builds, separate grant publication, wrong Store/backing Agent refusal,
Git native builder selection, withdrawal with a held guard, denial despite an active
persisted grant, original file effects and restart settlement. The original source-free
task-bearing activation regression still passes. Recovered the interrupted working
tree at f9b9761 and reran its focused gates. Host **15/15** with Git and **15/15**
without Git, Sandbox/checkpoint **4/4 each**, router **3/3**, original task-bearing
Actor activation **1/1**. Strict Host/Store/Adapter all-target Clippy, workspace
all-target check, durable-only and minimal builds, minimal dependency exclusion
of Git/SQLite, fmt and scoped diff-check are green. Minimal retains its two existing
CLI dead-code warnings.

Quiescent metadata-only sandbox_sources_set now uses the original Sandbox owner and
Project-writer authority, exact Sandbox rev CAS, current driver compatibility and host
source-set limit. Trusted callers independently authorize old/new sources and the
complete resulting physical layout (including exclusion of removed/omitted sources),
verify already-materialized bindings and retain live authority through publication.
No materialization, deletion, remount or external driver effect is executed. Effectful
changes still need original Prepared custody. The existing complete old source set and
incoming source scopes must both be free of active/Unknown claims inside the same
immediate transaction; no extra persisted lease or receipt for a SQLite-only mutation.
The shared legacy layout quiescence check is reused by checkpoint capture and mutation:
exact tool-root run/hazard key plus the whole backing Session of every sharing Agent.

First attachment is limited to an unused Sandbox with no other known open exact tool
root. Existing source-bearing mutation requires held Agent admission. Final-source
removal remains refused until verified source-free layout/physical retirement support;
no ambient legacy fallback. Exact no-op changes preserve revisions and events; each
real change advances Sandbox rev once and uses that generation for the changed binding
(initial publication uses rev 1). Removal/reinsertion cannot resurrect an old grant,
even for identical SourceRef/materialization. Unchanged binding pins and Agent revs
stay untouched. Local sandbox.sources.changed provenance records only source name/rev,
not opaque locators. Public Event projection and effectful structural realization remain
pending. Existing grouped grant regression uses the production mutation owner: unused
attachment, legacy retrofit refusal, Project authority, complete old/incoming barrier,
limit, non-final detach, identical reattach, stale grant/CAS, idempotency and restart.
Sandbox owner **4/4**, checkpoint/capture/restore **4/4**, barrier and construction
receipt **1/1 each**, real Host source-effect **2/2**, strict Store all-target Clippy,
workspace all-target check, fmt and scoped diff-check green.

Checkpoint owner now provides bounded live metadata enumeration (exact Agent View,
immutable creation-order cursor, since-retired cursor accepted), current Agent Manage
logical delete, and trusted retired-source reconciliation. Retirement is idempotent,
removes the live history GC root, retains the original request/result tombstone and
does not advance Agent rev or disclose source locators. Unresolved restore receipts
retain the checkpoint's history/anchors; refuse retirement until original custody
is reconciled rather than orphaning their history dependency. No independent Project
retention-admin authorization path is introduced yet. Applied restore replay remains
valid after source retirement; fresh restore refuses it.

Retired checkpoint rows and their exact immutable anchor set are the cleanup intent.
Cleanup requires exclusive Store owner, current Manage and independent trusted source/
provider cleanup authority, compatible registered schemas, no live anchor sharing
the driver/source/retention identity, and the whole original source mutation set.
One reserved checkpoint-retention claim identity derives from the checkpoint ID;
reclaim exact original hazards, never active/absent claims as recovery. Retained
cleanup is not new source admission and can exceed a lowered host limit. The trusted
reconciler inspects exact original anchors outside SQLite and either proves absence
or conditionally releases them under its live external authority/fence. It does not
recapture/restore or reclaim materializations/shared backing. Unknown retains all
anchor rows and fences; final receipt-free local transaction revalidates custody and
dependencies, removes all retained rows and settles claims with local provenance.
Already-cleaned tombstones never reinspect. No extra durable cleanup table or ledger.

GitSourceDriver::release_retired_anchor verifies exact source repository identity,
inspects the private checkpoint ref, refuses symbolic/changed/unreadable refs, and
uses no-deref expected-OID conditional deletion; verifies absence, never touches
HEAD/index/other refs/objects. True absence is successful retirement observation,
not evidence of NotStarted for capture. Git without show-ref --exists fails closed.
Provider/cross-Store fencing and independently authorized repository resolution
remain the caller's responsibility. This is a trusted driver primitive, not a
production automated cleanup worker or public RPC. No real user checkpoint or
repository was retired during qualification; only isolated fixtures.

Existing checkpoint/restore regressions exercise actual logical retirement, current
Manage vs View, bounded list, replay, unresolved restore pin, live shared retention,
complete-set exclusion, partial cleanup/Unknown, missing-driver restart and exact
recovery with lowered limit. Existing Git regression exercises exact conditional
release, changed/symbolic refs, absent replay, preserved HEAD/index/other anchor and
substituted checkout refusal. Git repository **32/32**, checkpoint/capture/restore
**4/4**, Sandbox **4/4**, barrier/construction receipt **1/1 each**; strict Git/Store
all-target Clippy, workspace all-target check, fmt and scoped diff-check green.

Source-bearing Sandbox logical close now uses the existing Project-writer lifecycle
owner. Requires exclusive Store ownership, every bound Agent closed, no known live
Agent sharing either exact execution path, legacy layout quiescence and the complete
retained SourceBinding mutation set free of active/Unknown claims. Logical close
does not require a compatible installed driver or a new effect admission limit; it
increments Sandbox rev once and keeps every original binding, generation, materialization
and dependency. Closed retained binding compatibility is revalidated on restart.
A closing/open bound Agent cannot coexist with a closed source-bearing Sandbox.
No physical deletion, mount change, or grant resurrection.

Known closed retained tool-root/working-directory paths are fenced across the Store
(including different Project or cwd) at fresh layout validation, publication, automatic
and explicit selection, legacy execution admission, and real source binding mutation.
An older empty Sandbox cannot re-adopt that retained layout. Matching is exact known
path metadata, not a claim of physical alias/ancestor or cross-Store containment;
independent host physical authority still owns those boundaries. Source rows continue
to reserve the layout until a separately proved physical retirement releases them.
Existing source-bearing execution gates stay held. The original grouped restore
regression now covers actual Agent close, live same-root/different-cwd Agent refusal,
active/Unknown source claim refusal and recovery, missing-driver logical close,
unchanged bindings and physical markers, CAS/replay, legacy/explicit/fresh selection
and mutation refusal, and compatible-driver restart. A test-only connection guard
was dropped before reacquiring the Store for recovery settlement. Sandbox **4/4**,
checkpoint/capture/restore **4/4**, barrier and construction receipt **1/1 each**,
real Host source effects **2/2**; strict Store all-target Clippy, workspace all-target
check, fmt and scoped diff-check green.

Closed-Sandbox reconciliation now uses sandbox_reconcile_closed_sources with the
original exact versioned bindings (including ephemeral sources) and immutable closed
layout. Reuse the original Project-writer/Agent/run/hazard owners, compatible installed
drivers and complete-set coordination claims; refuse open materialization sharing,
open source-bearing exact-path sharing and open derived-child dependencies. Closed
retained bindings are the cleanup intent, not a new ledger. Checkpoint and Sandbox
cleanup share reconcile_retained_sources_in: claim or recover the original reserved
hazard, never steal a live owner, never apply a lowered new-admission bound to cleanup.

The trusted reconciler independently authorizes physical inspection/release and proves
the entire original layout safe for reuse (not merely absence of a locator); any returned
provider/physical guard is held through final Store commit. No default destructive driver
action, shared backing reclamation, or inference of physical authority from metadata.
Unknown or failed final publication retains the original complete set and claims.
Successful release atomically deletes retained bindings, advances Sandbox rev once,
records local release provenance and settles the barrier. A replay performs no inspection.
Retained-path reservation ends only at that commit. The original historical source-bearing
Session remains effect-inert via its indexed immutable Sandbox release fact, even after
a freshly authorized Agent uses a clean recreated root. No Agent revision fanout.
The grouped restore regression exercises open shared dependency refusal, complete-set
exclusion, partial physical release, missing-driver restart, recovery under a lowered
limit, idempotent settlement, and fresh clean layout vs historical Session admission.
Only isolated fixture files are removed; concrete managed Git worktree cleanup and
independent production physical/provider authorization remain to be integrated.
Sandbox **4/4**, checkpoint/capture/restore **4/4**, barrier/construction receipt
**1/1 each**, real Host source effects **2/2**; strict Store all-target Clippy,
workspace all-target check, fmt and scoped diff-check green.

GitSourceDriver::release_restored_materialization now reconciles exact original
managed restore ownership using the original Prepared descriptor and published
SourceBinding. Reuse the existing private parent stamp, source/checkout identities,
detached base, worktree registration/lock marker and exact restored tree/index verifier.
An unchanged clean or captured-dirty checkout may be released after independent
physical authorization. Later edits, ignored extras, changed index/HEAD/marker,
substituted directories, mismatched binding or unavailable original objects fail
closed. Only Git's exact worktree removal is invoked; its two force flags are required
for a locked checkout and captured dirty delta and are gated by these verification
and live host-fence requirements. No unlock/retry gap, broad prune, recursive
caller-side deletion or shared object-store deletion. Revalidate target, registration
and original admin absence; bounded original marker check also refuses a relocated
or partially registered original operation. Absence is a cleanup observation, never
restore NotStarted. No private retention ref is required after retirement; original
commit/tree content must remain available for exact present-worktree verification.

Store owner-private sandbox_restore_preparation retrieves the exact original Applied
restore SourceSet descriptors through the existing indexed immutable construction
receipt. Validate initial/current claim identity, exact candidate Sandbox and bound
Agent/result identity and compatible recovery schemas. No copying locator metadata
into another ledger. Current Project writer and independent source metadata authority
are required; closed retained Sandbox only. It works after checkpoint anchor release
and restart, including a lowered host admission limit. Shared current_source_claim_in
also serves unresolved receipt validation. Trusted host can compose this lookup and
Git driver release inside the existing closed-Sandbox reconciliation, independently
authorizing all source/destination physical fences and proving the entire layout
safe before settlement. No automatic production cleanup worker, arbitrary dirty
worktree discard, unpublished candidate cleanup or provider fence is introduced.
Real Git grouped restore regression covers unchanged clean/captured-dirty release
after checkpoint ref retirement, modified content/extra files/lock/binding refusal,
substituted or moved registration refusal, absence replay and preservation of
unrelated worktrees, original HEAD/index. Store grouped restore regression covers
exact original provenance after retirement/anchor release/restart, missing-driver,
wrong Sandbox/actor and released metadata refusal. Only isolated fixtures were
physically removed. Git repository **32/32**, checkpoint/capture/restore **4/4**,
Sandbox **4/4**, construction receipt/barrier **1/1 each**; strict Git/Store
all-target Clippy, workspace all-target check, fmt and scoped diff-check green.

History-only and empty Auto capture now share the existing immutable checkpoint
publication owner. checkpoint_create_empty_auto verifies the current effective open
Sandbox has no required bindings, anchors latest committed history even during an
unresolved Turn, preserves AutoAllRequired coverage and uses the same Auto request
fingerprint/replay as source-bearing capture. No source effects, no fallback if any
required binding exists. Explicit None keeps its original replay namespace semantics.

checkpoint_restore_baseline restores the exact retained immutable history with the
ordinary fresh Agent/Sandbox constructor and current Project/history Derive/Share/
audience checks. The host explicitly selects and independently authorizes a fresh
destination layout and any already-materialized current baseline sources, holding
physical/provider authority through publication. None may select current destination
baseline sources; empty Auto may include only current ephemeral sources. No captured
source set is ever silently replaced by baseline state. Complete incoming source
scopes must be unleased, source-bearing baseline remains held, source-free baseline
uses ordinary admission. Isolated restore checks exact known open cwd/tool-root
paths across the Store as well as closed retained paths; physical alias/ancestor and
cross-Store isolation stay host-owned. External materialization or other effectful
baseline creation still requires original Prepared custody; no host policy provisioning,
external driver calls, task or custom ACL is added.

Both restore paths reuse publish_restored_agent_in, the original exact-history lower
constructor and candidate result validation. The metadata-only case records one
Applied construction receipt atomically with its resources and no fictitious Prepared
or empty recovery descriptors. Original literal request fingerprint and replay lookup
are shared with captured-source restore; replay returns the current authorized
destination Agent and original coverage, even after checkpoint retirement, missing
drivers or invalid new layout selection. No new receipt ledger or migration.
Existing grouped checkpoint/restore regressions exercise empty Auto at the latest
committed prefix, actual capture/replay identity, captured-source fallback refusal,
View-only and existing layout refusal, current ephemeral baseline under held admission,
required baseline refusal for Auto, incoming barrier, exact history and retired/restart
replay. Required source capture never silently becomes empty Auto. Checkpoint/capture/
restore **4/4**, Sandbox **4/4**, receipt/barrier **1/1 each**, real Host source
effects **2/2**; strict Store all-target Clippy, workspace all-target check, fmt and
scoped diff-check green.

Prepared checkpoint capture and restore can now explicitly abandon their original
private candidates; checkpoint_abandon_capture/restore recover the exact original
hazards for the original authenticated request after restart, never steal a live
claim or replan. Reuse the initial indexed Prepared receipt/current immutable claim
validation, candidate absence checks and complete-set source barrier. Current
inspection disclosure and independent host cleanup authority are required before
effects; callback success proves all original operation-owned retention/materializations
released or absent, without affecting live backing dependencies. Returned external
guard survives final commit. Revalidate exact original receipt, candidate absence
(including checkpoint request publication) and barrier; one transaction appends
Rejected and releases the claims. Failed/partial cleanup remains Unknown with the
whole original recovery identity. Rejected replay does not reinspect or authorize
new construction; Applied resources cannot be abandoned. Existing receipt owner,
no new cleanup state/ledger. Recovery remains available under a lowered admission
limit. Shared candidate absence primitive also serves ordinary restore preparation.

GitSourceDriver::release_prepared_capture reuses exact descriptor/anchor verification,
checked retention absence and expected-OID conditional ref deletion, shared with
retired anchor cleanup. Never infer current HEAD or delete changed/symbolic refs.
Interrupted scratch directories without proven physical custody remain fenced, not
deleted by pathname. release_prepared_restore reuses original private parent,
origin/worktree/operation marker and exact restored tree/index verification and
the existing verified worktree removal/absence check. Exact completed candidates,
untouched registered --no-checkout candidates (no index or foreign content), and
verified absence can be reconciled. Modified or partially materialized content,
uncertain scratch/registration and missing required verification fail closed.
No broad prune, shared backing deletion, or automatic production cleanup worker.
The trusted host must independently verify and authorize original physical
ownership and preserve external fences. Only isolated Git/Store fixtures were
removed in validation. Grouped regressions cover live claim exclusion, partial
cleanup, missing-driver/restart/lowered-limit recovery, terminal replay, Applied
refusal, exact dirty retention release, changed ref and uncertain scratch refusal,
completed and untouched registered candidate release, foreign content refusal.
Git repository **32/32**, checkpoint/capture/restore **4/4**, Sandbox **4/4**,
construction receipt/barrier **1/1 each**; strict Git/Store all-target Clippy,
workspace all-target check, fmt and scoped diff-check green.

Custom initial ACL construction now uses the original AgentCreateAccessGrant,
bounded validation/resolution and Agent ACL initialization primitives. The shared
AgentHistoryForkAccess adds Custom(Vec<AgentCreateAccessGrant>) (Clone, no longer
Copy; existing private/inherit serialized forms unchanged). Ordinary history-derived
agent.create and both checkpoint restore paths resolve the destination-domain custom
principals and publish one complete initial ACL + HistoryGrant, rather than expanding
a private grant one viewer at a time. Explicit custom audience expansion retains
the current manifest/source-share checks (no historical legacy-coverage shortcut).
Destination owner remains implicit; reject duplicate/empty/foreign-domain/owner
entries. Custom requires authenticated destination owner. Before source preparation
and again at publication, restore revalidates the complete audience and current
history/source disclosure. No new ACL owner, source grant, provider authority, or
Agent revision fanout. Original request fingerprint/receipt preserves literal access
semantics; initial task custody remains separate.

Grouped restore regression exercises custom ACL on baseline and actual source-bearing
restore, invalid audience refusal before planning, exact viewer history and permissions,
one HistoryGrant, initial revs and no SandboxGrant. Existing history fork regression
also exercises ordinary agent.create(from=...) custom access. The initial test-only
SandboxGrant assertion used a wrong column and was corrected. Broad agent_host state-shell
test still fails at its unchanged legacy replace_agent_job_subscription call, which
is deliberately denied after Phase-2 cutover; not fixed by weakening that gate or
changing unrelated Event tests. Task-bearing Agent create regression passes.
Final focused gates: checkpoint/capture/restore **4/4**, history owner **4/4**,
task-bearing Agent create **1/1**, Sandbox **4/4**, construction receipt **1/1**;
strict Store all-target Clippy, workspace all-target check, fmt and scoped
diff-check green.

InitialTask now owns shared candidate-local queue identity minting, encrypted
payload custody identity and initial Pending publication for ordinary Agent create
and captured-source checkpoint restore. New task receipts pin the trusted
execution_site; historical task-only receipts decode with None and preserve their
original encoding. Original queue request ID derivation is unchanged. Restore
request adds optional task (omitted None preserves old serialization/fingerprint);
task-bearing fingerprint includes the task digest, never plaintext. The lower
checkpoint_prepare_restore takes an explicit trusted execution_site argument.
Task validation and inert custody minting precede driver planning; original
Prepared receipt and complete source barrier commit before encrypted payload write.
Failed write/verification retains Unknown, with the complete original descriptors
and task custody. No new candidate or re-encryption on replay/recovery.

Publish re-verifies exact encrypted task custody under the original source barrier
before the final transaction. Shared Agent/history/ACL/Sandbox constructor appends
one ordinary Pending queue fact (original candidate, site, current writer epoch)
in the same transaction as Applied and barrier settlement. Source-bearing admission
stays held; the queue cannot dispatch. Task text never enters receipt/audit metadata.
Unpublished source abandonment deletes the exact private task only after all
source cleanup succeeds, before atomic Rejected/settlement; partial cleanup
preserves the task and claims. Terminal replay does not repeat effects or delete
an Applied input. Normal queue owner handles deletion after publication.
No new queue, task lifecycle or receipt ledger. Source-free/empty-Auto baseline
with an initial task remains explicitly unsupported pending task-only Prepared
custody/recovery without a fictitious source barrier.

Grouped restore regression verifies separate encrypted input, exact site across
restart, failed final Applied publication rolls back Agent/Sandbox/history/ACL/
queue while retaining custody, exact single Pending input, changed-task replay
refusal, held queue claim refusal, partial abandonment preserves input and
successful abandonment deletes it, normal queue deletion before close. Existing
task-bearing Agent creation remains green. Final focused checkpoint/capture/restore
**4/4**, task create **1/1**, construction receipt **1/1**, Sandbox **4/4**, encrypted
queue restart integration **1/1**; strict Store all-target Clippy, workspace
all-target check, fmt and scoped diff-check green. The first queue unit filter
matched zero tests and is not counted.

Task-only baseline restore now admits optional initial input for None and empty Auto
using the original InitialTask, queue custody and construction receipt. The baseline
API takes an explicit trusted execution_site (same as captured-source preparation).
No-task restore still performs one metadata-only Applied transaction, with unchanged
receipt encoding and replay fingerprint. Task-bearing baseline pins the original
canonical source-set selection digest and destination binding/history boundary,
without copying opaque materialization locators into a second owner. Existing
compatible-driver/source-set/fresh-layout and unleased preflight checks run before
the local task write and again at publication. Baseline sources are independently
authorized, already materialized, and not operation-owned effects.

The existing exclusive Store owner and connection guard serialize the bounded local
encrypted write, final transaction and explicit recovery/abandonment. No new lock,
source lease, empty barrier, or long-lived external callback in that critical section.
Open the existing vault (initialization before claiming task custody); Prepared
commits before ciphertext write. Shared PreparedQueueCustody methods reuse the
original AEAD/identity/digest checks on an already-open SecretStore, avoiding
connection reentry. Missing master with original prepared baseline custody refuses
vault regeneration. Unresolved task-only restores retain their exact checkpoint
history root and block retirement even without SourceDriver dependencies.

checkpoint_resume_baseline inspects original task ciphertext, exact indexed
Prepared/current receipt and candidate, current authority and independently
authorized original layout/source selection. It never rewrites missing ciphertext
or performs external materialization. Publish the fresh Sandbox/Agent/history/ACL/
Pending queue/Applied atomically. Failed publication retains Unknown; ambiguous
commit never overwrites an Applied fact. Applied replay before current context
returns the existing result. checkpoint_abandon_baseline removes only the private
original task, never baseline files or an Applied input, and atomically rejects
the original receipt. Source-free baseline admits ordinary execution; any sources
keep admission held. Existing grouped restore regression covers rollback after
queue insertion, task-only retention, abandonment and unchanged baseline files,
source-free pending input, held empty Auto with restart resume and exact selection
refusal, terminal replay and no fictitious source claims. Final focused gates:
checkpoint/capture/restore **4/4**, construction receipt **1/1**, task create **1/1**,
Sandbox **4/4**, SecretStore **6/6**, queue restart/missing master **2/2**; strict
Store all-target Clippy, workspace all-target check, fmt and scoped diff-check green.

---

## 11. Copy-ready continuation prompt

See [AW-DL200-PHASE3-NEXT-AGENT-2026-11-24-LATE.md](AW-DL200-PHASE3-NEXT-AGENT-2026-11-24-LATE.md).
The prompt deliberately points to this single canonical handoff and live plan,
so the next agent gets the initial design, complete history, exact current
checkpoint and safe next cut rather than reconstructing an old chat.

This handoff refresh changed documentation only. It did not change code, run
new implementation qualification, modify dotlink/release, inspect reserved UX
content, or publish anything.


---

# Appendix B — Exact active implementation TODO snapshot (verbatim)

Source: .agents/plans/dl200-unified-jobs-agent-events-2026-11-20/TODO.md at signed implementation 3c67319c473ae394ceb3bbbb73b7a649b568e3bd. The live TODO supersedes this snapshot.

# DL-200 — R6 simplification review + implementation queue

Base: `f035a00031b8f5879f4d77f3fd14bfe02b89305c`

Status: **R6 + SHARED PROCESS/RELEASE-CORRECTION PUBLISHED / PHASE 0B COMPLETE / PHASES 1–2 COMPLETE AND PUBLISHED / PHASE 3 UNDERWAY / PHASES 4–7 PENDING**

Current implementation: quiescent SourceDriver and VaultProvider maintenance (this checkpoint; local parent `05e552380b56d457fbb2860e28769ad7f29064b4`). See [CURRENT_HANDOFF](../../../docs/CURRENT_HANDOFF.md) for the latest delta and validation. Store v60, Git recovery v4. Independently verified published AW remote main `0f9807f4` before this local slice. The signed chronology through `a747e78`, current owner map and historical design lineage are in the [November 26 comprehensive handoff](../../docs/AW-DL200-PHASE3-FULL-COMPREHENSIVE-HANDOFF-2026-11-26.md), with the [copy-ready next-agent prompt](../../docs/AW-DL200-PHASE3-NEXT-AGENT-2026-11-26.md); CURRENT_HANDOFF supersedes historical next steps.

## Committed

- [x] `132bfd7` — published R1 DL-200 seal/implementation-plan baseline.
- [x] `7c3800c` — R6 architecture sealed.
- [x] AW shared Process runtime published through `7c16708`; AW main `59d67ba` adds the
      focused bounded-drain regression test only.
- [x] dotlink source `16475e4` + handoff/main `fb1b7b9` — repinned to AW `7c16708`, real
      `aw-process` consumer cutover complete, old shell Process owner deleted.
- [x] AW corrective R6/Phase-0 publication `20a63a4d4547cc20b2a154787823125b82f5e385`.
- [x] dotlink R6 consumer/product-policy publication `85ceccc1088e201c98c994a46a68834440eeab32`,
      atomically repinned to AW `20a63a4`; ordinary pinned qualification green.

## R6 design approval and real implementation queue

- [x] Write one R6 normative owner/locality model and six descriptive internal roles in
      `SPEC.md`, keeping global IDs distinct from transactional/ordering boundaries.
- [x] Propose `Occupancy` instead of Process `Tree`, with unchanged dotlink `tree`
      compatibility wire and existing physical-exit/stop/output semantics.
- [x] Specify one internal store-local `StorePos`, replay/effect vocabulary,
      non-secret ExternalEvidence, projection safe-prefix+swap, cursor envelope,
      EventScan, DriverKey and typed registry staging; no generic manager or new ledger.
- [x] Choose **`aw-process`** as the dedicated Agent-neutral async Process/pipe lifetime
      crate shared by AW and dotlink; retain only policy, output storage and transport at edges.
- [x] Integrate those primitives into existing Phases 0–7, preserving R5 security,
      disclosure, migration, causal, failure and retirement contracts.
- [x] Reduce `README.md` to the developer mental model, shared roles, crate boundaries
      and phase map. Keep detailed normative owner semantics only in `SPEC.md`.
- [x] Make the SPEC single-definition normative: replace the repeated invariant restatement
      with a section index and move R1–R5 resolution history to the archived checklist.
- [x] **R6 design approval/reseal** — explicitly approved 2026-11-21 after the final
      live-owner review. R6 is normative; implementation status remains independently proven.

**Next implementation slices (R6 sealed; no extra phase):**

- [x] **Phase 0 shared corrective convergence published** — `Occupancy`, `aw-process`, the stable
      Linux Spawn Facility/linearizable pre-spawn gate, strict child-terminal proof, stop/exit
      reconciliation and Windows source correction are live in AW `20a63a4`; no parallel Process
      owner was introduced.
- [x] **dotlink-main v0.17.9 convergence + product policy + shared-Process consumer published** —
      dotlink `85ceccc` pins AW `20a63a4`; exact release reference remains v0.17.9 `576d0a1`.
      Ordinary pinned all-target/all-feature build, shell **86/86**, Graph **13/13**, queued real
      Spawn-Lane cancellation, pre-spawn timeout/no-Process projection, canonical spawn refusal,
      strict Clippy, fmt and diff-check are green. Real Bubblewrap worker-retirement and
      Windows-native qualification were explicitly deferred by the user and remain follow-up evidence.
- [x] **Phase 0B COMPLETE and published** — existing policy/guardian/Remote Start owners now carry
      original-invocation, actor, disclosure and lifetime replay correctness without a global replay
      database. Consumed AW policy rows compact only after a durable/effect recovery boundary into a
      <256-byte indexed tombstone while immutable audit retains full evidence; dotlink full Remote
      Start receipts compact after ordinary retention to payload-free never-retry tombstones rather
      than deleting the authorization identity. Unknown outcomes remain tombstones. Long-lived
      admission no longer depends on Session-lifetime audit/event scans, and live capacities remain
      explicitly scoped to active Turns/subscriptions/exposures rather than retained history.
- [x] **Phase 1 COMPLETE and published** — private `StoreScope` reuses existing `store_id` + nonzero
      `restore_generation`; transparent `StorePos(u64)` carries internal `commit_log.seq`; exact
      Agent lookup reuses indexed `job_exposure_current` with current-authority recheck. **v38
      owner cutover landed:** one exclusive migration transaction creates/seeds
      `agent_state_current` + `agent_acl_current`, freezes exact canonical/backing identity,
      legacy initial rev/title/owner/lifecycle/parent lineage and conservative five-permission direct
      ACL, validates completeness/FKs, then activates epoch 38. New creation/fork/Turn/Input-Accepted/
      Applied-Control/subscription/child/close/recovery paths mutate the exact owner; hot ordinary
      paths remain allocation-free and recovery alone deduplicates arbitrary changed Agents. Agent
      Jobs/history/wake/list authority now uses direct Agent ACL revisions rather than Session
      participation; exact title/access compatibility mutations CAS Agent rev and ACL changes advance
      `acl_rev + rev` together. Legacy Session title/participation remain backing compatibility only.
      Populated v37->v38 seed, branch-local rev/title isolation, direct ACL revoke/regrant fencing,
      mixed exposure, coordination 24/24 and stable lifecycle/control regressions are green. **v39
      principal/group owner landed:** one Domain-scoped user/group handle namespace, stable-user
      backfill from Domain/Agent/ACL ownership, membership-insert registration, lazy authenticated
      user registration for group/direct grants, simple owner-managed non-nested groups with bounded
      complete-set replacement + monotonic rev, tombstone/no-handle-reuse deletion and no Agent-rev
      fanout. Populated v38->v39 backfill and grouped lifecycle tests are green. **Group-aware Agent
      access landed:** one bounded owner/direct-user/group-union authorization path, group-owner
      membership support, shared direct/group compatibility ACL mutation primitive, and 32-byte
      `access_generation` derived from Agent acl_rev + actor security epoch + exact grant/group
      revisions + effective permissions. History cursors and wake v3 authority digests bind to it;
      wake mint->persist revalidates the full generation without a new durable column; mixed exposure
      candidate filtering is group-aware before authoritative recheck. End-to-end group removal/re-add
      proves wake/history fencing with unchanged Agent rev. New group audience expansion is
      intentionally fresh/quiescent-branch-only until HistoryGrant/share closure lands. **v40
      immutable history owner landed:** additive lazy `HistorySpan`/`HistoryBase`/`HistoryGrant`
      storage; normalized grant principals; persistent SHA-256 content-addressed DisclosureManifest
      leaves/branches + authority roots with fanout 64; conservative extraction of exact legacy-node
      and materialized-fact provenance; parent/local structural manifest composition; exact checkpoint
      seal memoization in the existing transaction with no Agent rev/Event. **Full seven-permission
      Agent ACL landed:** one `AgentPermissions`/authorization owner for view/contribute/submit/control/
      derive/share/manage; bounded `agent_access_list`; canonical principal-ref `agent_access_set`
      replacing complete user/group grants under rev CAS; old five-permission setters reduced to thin
      adapters over the same path. New history audience expansion requires current Agent share,
      bounded manifest-root reauthorization and mints one immutable superseding HistoryGrant in the
      same transaction; already-disclosed principals can be re-added without share, narrowing never
      rewrites grants, and materialized external-policy expansion fails closed pending a reviewed
      source-share contract. Same-branch base layers are replaced rather than duplicated on reseal.
      Existing HistoryGrant/group AgentJobs/principal tests + strict aw-store/aw-cli Clippy remain
      green. **Exact Agent-ref history fork landed:** one lower
      `create_agent_from_agent_history(private|inherit)` transaction requires current derive, seals
      latest committed source history (using active run `produced_from_head`/turn when source is busy),
      validates disclosure roots, creates a physically fresh destination Session/Agent, fresh rev/
      runtime/input state, fresh independent ACL rows, new destination HistoryGrant lineage, inherited
      `next_turn`, and no copied history nodes. `history_in`/activation now resolve structurally shared
      HistoryBase spans + local tail with recorded-node digest verification. Inherit/private ACL
      profiles are non-broadening; source/destination ACLs diverge independently. **Exact `from`
      selectors/adapters landed:** canonical Store `create_agent_from_history_ref` accepts Agent or
      settled-Turn refs; settled Turn resolution handles both local attached runs and inherited
      HistoryBase facts while active/unsettled Turns fail closed. Model `agent(...,from?)` resolves the
      existing contextual ref grammar to a same-Project canonical source, fingerprints that canonical
      identity, and attaches history inside the existing durable child-allocation transaction before
      publication. `from="."` and equivalent absolute refs replay identically; no-`from` fingerprint
      shape stays backward-compatible. Focused Store/model/no-from replay tests and strict Clippy are
      green. **First external host Agent state-shell cut landed locally:** project-scoped row-authorized
      list/get, title edit, admission, canonical access list/set adapters and the lower close-request
      seam compose `agent_state_current`; fresh/exact-history create keeps trusted current Project +
      execution binding outside caller/model fields and installs private/inherit/custom access inside
      the same immediate existing-constructor transaction. Real Actor future-Input admission now checks
      Agent lifecycle/admission before the legacy pause gate. **Stable-Agent active close is now
      preemptive:** one shared close/cancellation primitive tracks only the current Turn token; close
      cancels that token before worker settlement, background construction arms it before handoff, and
      repeated close does not enqueue duplicate close commands. One real blocking-provider regression
      proves the child reaches factual cancelled settlement instead of waiting forever. **Durable
      receiver retirement is also complete without a new Event schema:** close removes the receiver
      from existing source books, drops pending deliveries + durable wake admission, bumps each affected
      source Agent once, and delegated close evicts its cached wake admission before signalling the
      worker. Replay repairs retirement idempotently. The transitional implementation intentionally uses
      a cold close-path scan rather than prebuilding Phase-2 indexing. **Finite Job close ownership is
      now reusable too:** the canonical per-Agent `JobRuntime` can be retained by the host via
      `configure_with_runtime`; `close_owner` fences new finite work, cancels through the existing
      JobHost/JobManager + exact runner tokens, waits for quiescence, and refuses terminal success while
      JobManager still reports ambiguous/in-flight/live-writer state. No parallel Job lifecycle or index
      was added. **Stable-child terminal composition is now complete:** preparation retains the exact
      configured JobRuntime; close awaits finite-work quiescence before the existing atomic child/Agent
      settlement, keeps the live worker in durable `closing` on unresolved work, and permits one later
      close retry without duplicate in-flight close commands. **Root/default lower close seams are now
      complete without a new lifecycle owner:** trusted host close can cancel the exact active Actor Turn
      through the existing durable Actor Control owner keyed by close revision, and the Store can publish
      `closed` only from `closing` after rechecking that no journaled Turn is active. The Store terminal
      seam deliberately does not inspect finite Jobs. **Current-root terminal composition is now complete:**
      native Host retains one `RootAgentClose` that composes durable close request + pending queue retirement,
      exact pre-claim withdrawal/active-Turn Control, retained JobRuntime `close_owner`, factual Turn
      quiescence, terminal Store close and live-router retirement. Stdio exposes the same current-root owner
      concurrently as `agent_close(ref="."|canonical, rev?)` with no authority-bearing fields. **Taskless
      host-created Agent activation is now reusable too:** `HostAgentActivation` reconstructs only an
      already-published Agent into the normal Actor/Router/JobRuntime worker, and stable + host-created
      workers share one live-control/wake primitive. This is reconstructible post-commit runtime state,
      not another publication path. **Prepared/atomic initial `task` custody + dispatch is now complete as
      a lower host primitive:** candidate Agent IDs + an audit-backed preparation receipt are claimed before
      encrypted SecretStore custody; one final Store transaction publishes Agent + ordinary Pending queue
      + Applied receipt; exact Applied replay returns the same Agent and uncertain outcomes never auto-retry;
      activation wakes the normal queue owner only after worker readiness. **Native/public current-Project
      `agent.create` is now composed too:** trusted provider selection is rebuilt for the destination
      canonical stable-user principal (personal/OAuth stay owner-only; persisted server accounts retain
      current Store grants), `Router::for_actor` gives root/local and child/stable principals exact-actor
      facades over one shared live registry, exact replay uses live-owner fast-path + insert-if-absent, and
      stdio exposes only the sealed create fields with RPC id as durable request identity. **Logical Sandbox
      ownership + Agent binding are now implemented in v41:** canonical SandboxRef is the durable ID;
      Project+layout state owns `rev/open|closed`, migration binds every existing Agent without collapsing
      distinct layouts, generic constructors auto-bind only once v41 exists, trusted `sandbox=auto` uses the
      current Agent's immutable Sandbox, explicit refs must be open + exact destination Project + exact
      trusted layout, and no Agent rebind verb exists. Store `sandbox_get/list/create_fresh/close` primitives
      are present; SourceBindings/SandboxGrant/driver realization remain deferred and frozen 017 is untouched.
      **Native/stdio Sandbox list/get/close is now exposed for the trusted current Project** through one
      concurrent `SandboxPort`; it accepts no raw layout/mount/provider authority, supports bounded list
      continuation + logical snapshot reads, and refuses cross-Project refs. `include=["sources"]` is empty
      until SourceBindings exist. `sandbox_create` is deliberately advertised unavailable: a reviewed
      row-local replay shortcut was rejected because true fresh/derived Sandbox materialization needs the
      sealed Prepared claim before external SourceDriver/filesystem effects, and the current lower logical
      helper must not falsely promise isolation. **Host non-current Agent close routing is now complete:**
      one `HostAgentClose` preserves full root composition for `.` while other canonical live Agents pass
      Agent-control/revision preflight before Router topology lookup, atomically enter `closing/held` through
      the existing Store owner, then signal their existing live close controller; host-created and delegated
      runtimes retain their separate factual settlement owners. Already-closed replay is authorized and
      idempotent; a post-request controller race remains inspectable `closing` rather than fake success.
      **Cross-Project host `agent.create` redirect is now implemented for the native/public trust model:**
      destination `i:` must equal the authenticated stable user, active destination Domain membership and
      current Workspace writer are revalidated before preparation and final publication, history redirect
      additionally requires source `share` plus `derive`, and the shared lower history constructor validates
      the destination owner/audience disclosure closure. Redirected create requires an explicit open Sandbox
      in the destination Project; `auto` fails until Phase-3 materialization can truthfully create/derive one.
      Task-bearing redirected create reuses the existing Project+Sandbox fingerprinted Prepared receipt and
      stable-principal activation path. Raw `project=` never impersonates another principal. **The v42
      staged input-plan owner is now implemented:** one per-Agent `inputs_rev`, opaque `q:` IDs, encrypted
      SecretStore text, sparse ordered drafts with transactional rebalance, immutable creator/source +
      last-editor provenance, followup/contribute vs steer|interrupt/control permissions, manage for other
      users' drafts, exact Turn validation, close freeze, and one `agent.changed aspect=inputs` fact per
      successful mutation without Agent-rev churn. **Atomic staged Send is now internally complete:** v43
      adds one stable-user/request replay owner; `HostAgentInputs` authorizes the complete set before Router
      lookup; any number of followups plus at most one Runtime-pending steer/interrupt are supported; control
      uses existing Prepared AuthoritySteer + live staging + transactional accept/withdraw/Unknown semantics;
      followups publish through existing prepared ActorQueue custody; the final transaction removes every
      selected draft, advances `inputs_rev` and Agent `rev` exactly once, emits the input-change fact and
      records Applied replay. Same-request followup Send replay is proven not to duplicate execution, and
      existing steer/interrupt segmented-custody regressions remain green. **All five native host input
      methods are now exposed together** through one `AgentInputsPort`; add/edit/delete share the same v43
      stable-user/request replay owner, exact replays perform no new SecretStore write or revision bump, and
      changed semantics under the same request ID conflict. RPC frame ID is the mutation identity, strict
      field whitelists block authority-bearing extras, and only Send touches Router/live Runtime.
      **Committed Turn/Tool/model provenance is now projected from the existing v40 history owner:** one
      batched `TurnFactProvenance` preserves original canonical Agent/Turn/actor/timestamp through exact
      forks, `jobs_read` explicit history records carry it, default result reads remain unchanged, and
      `llm.attempt_settled` commit evidence now names canonical Agent + Turn while retaining internal
      Session/branch locators. No new provenance schema or hot Tool/Invocation fields were added.
      **Finite Process/Job provenance is now complete without a new owner:** immutable finite exposure
      reservations carry canonical Job + original Agent/Turn + initiating actor, publish/release cannot
      rewrite that actor, old events derive the same provenance from typed ref + original commit actor, and
      the hot exposure projection remains unchanged. `JobHost` projects the same value from immutable
      TaskIdentity for bounded finite list/get/ack/send/cancel receipts; raw `jobs_read` bytes and
      `ProcessTerminal` remain untouched. `ModelProcessFact` freezes canonical Agent/Turn/actor at Prepared
      and reduced close/terminate receipts expose it without private Process metadata.
      **Agent exposure/index normalization is now complete:** `agent_state_current` remains authoritative;
      owner-locked Store open compares the rebuildable mixed exposure projection and, only on mismatch,
      replaces Agent rows from authoritative state while recovering immutable original positions from
      `session.created`/`branch.created` commit evidence. No synthetic events/revs/clocks are created, finite
      Job rows are preserved, and exact projections are a zero-write no-op. **Native Agent state RPC
      exposure is now complete:** one concurrent `AgentStatePort` directly composes the existing Store
      `agent.list/get/edit/admission/access.list/access.set` operations; strict headless whitelists reject
      provider/model/Sandbox/owner or other unknown authority-bearing fields before dispatch; only `.` or
      canonical Agent roots are accepted; list/get/access-list remain pure projections; and title/admission/
      ACL mutations stay in their existing owners. The existing host state-shell regression now exercises a
      real group ACL grant through `agent_access_set_ref`; the existing strict headless regression exercises
      all six methods, capability advertisement and authority-field rejection. A fresh SPEC §28 audit found
      no remaining Phase-1 owner/surface gap. Event provenance/cutover remains Phase 2; Vault bindings and
      public fresh/derived `sandbox.create` remain Phase 3; View/Extension enrichment and Phase-4 Jobs
      traversal remain in their sealed later phases. No Phase-2 source was started in this checkpoint.
      Defer reachability/flatten acceleration until a real consumer requires it.
- [x] **Phase 2 COMPLETE and published** — v44 lands the scan prerequisite first: one canonical
      `aw-tools::event_subject` grammar, one rebuildable parsed `event_projection_index`, and one
      StoreScope-bound contiguous `event_projection_state` watermark over immutable `commit_log`.
      Literal handle `.` encodes as uppercase `%2E`; malformed hierarchy/escaping fails closed.
      The existing commit writer advances the watermark for every row and projects only reserved v4
      DL-200 Event markers; Event-marked writes require an existing transaction. Pre-v44 rows remain
      non-Events. Projection-local dirty triggers make healthy open O(1) while any out-of-band
      insert/update/delete forces owner-open rebuild from immutable truth; rebuild changes only
      projection generation/scope/watermark and creates no Event/resource revision. Focused subject
      and projection regressions are 1/1 each; current-schema aw-tools/aw-store all-target check +
      strict Clippy are green. Broad aw-store lib is 226 green / 4 historical stale-downgrade reds.
      **EventScan boundary landed locally:** one absolute typed `EventPattern` matcher implements
      one-token typed `*` + terminal one-or-more `>` with canonical encoded handles; one bounded private
      scanner rechecks StoreScope/projection generation plus caller-owned placement `Current/Stale/Unknown`
      before scan and before returning candidate/progress. Pattern nonmatch and proven source/deeper deny
      advance privately; Unknown never advances; dirty/rebuilt/scope/placement mismatch is stale. Immutable
      payload is loaded only after matching source allow. Source and deeper checks are statically dispatched
      `Allow(evidence)|Deny|Unknown`; both preliminary evidence values travel with an allowed candidate for
      mandatory consumer-side final reauthorization. The visible candidate alone is boxed to keep skip/
      blocked/end outcomes small. Focused pattern 2/2, scanner 1/1 and projection 1/1 are green with strict
      current-schema all-target Clippy/check. The temporary reachability allowance is now removed by the
      real v46 read consumer below; no fake/public scanner surface was introduced.
      **v45 source-local Event authorship landed locally:** one generic `event_sources_current` owns
      exact source ref + first-unissued event_rev + nullable future delivery cutover. Migration seeds every
      legacy SourceEventBook at its exact next revision without rewriting Event history. New legacy source
      books align from the generic counter, and Agent/Turn result/settled transitions dual-write real
      immutable DL-200 envelopes in the same authoritative transaction while legacy delivery ownership
      remains unchanged. One transition reserves one revision; Turn result+settled share it; legacy and
      generic revisions must match exactly or the transaction aborts. System envelopes retain canonical
      subject, factual actor/Turn provenance and source-only disclosure for these metadata facts. Focused
      legacy 4/4 + subject 2/2 + scanner 1/1 + projection 1/1 + attached-Turn coexistence/migration 1/1 are
      green with strict current-schema all-target Clippy/check.
      **v46 first EventScan consumer landed locally:** one opaque durable read cursor binds principal +
      canonical selector hash + exact-Agent placement + StoreScope + private position; 24h idle/64-principal
      bounds and the seven-day-or-newest-65,536 replay floor are enforced. The first read scope is
      intentionally exact-Agent only: broader selectors fail closed until the placement owner can prove
      one-store completeness. `after=Now` captures the current safe watermark; cursor reads scan <=4096
      rows for <=256 visible Events. One Store transaction caches current Agent-view evidence for the page
      and rechecks it once before visible progress commits; proven denial/nonmatch advances privately,
      protected/indeterminate deeper authority returns candidate-oblivious AuthorizationUnavailable without
      progress, and scope/placement changes stale the cursor. The existing attached-Turn regression now
      proves owner read-once semantics plus revoke->private-skip->regrant non-retroactivity and
      v44→v45→v46 migration. EventScan is production-reachable and its dead-code allowance is gone.
      **Exact-Agent wait/wake landed locally:** `SessionStore::events_read` composes
      `wait_ms=0..30000` around the same single-attempt cursor read using one process-local Tokio watch
      generation. Registration happens before the first durable recheck; committed Agent/Turn Event
      producers signal only after transaction commit; wakes re-run the same bounded source-first scanner;
      timeout performs one final durable recheck, so trusted-local commits from another process remain
      correct without polling/new IPC even though their wake latency may reach the deadline. The existing
      attached-Turn regression proves the reader is pending before publication, commit wakes it to the
      three Events, and a drained 1ms wait returns empty. No Event worker/per-Agent waiter registry was
      added; Tokio `time` is the only runtime feature addition.
      **v47 exact-Project wildcard placement landed locally:** opaque cursors now persist generic
      `placement_kind/ref`; migration preserves existing exact-Agent cursor tokens. The only new broad
      selector shape is exact Domain + Principal + Project with one-token `a:*`; Project-level Events and
      wildcard Project/Principal/Domain remain fail-closed. The Project handle is the existing Workspace ID;
      admission proves the exact Workspace is active/local-hosted in the selector Domain and requires active
      Domain membership as a conservative discovery gate. Concrete matching sources still authorize through
      current Agent `view`, cached once per Agent per page and rechecked before progress. ACL-only
      collaborators retain exact-Agent reads but cannot broaden Project discovery. Missing Agent authority
      is Unknown, not proven deny; Workspace move/archive/Domain deactivation stales Project cursors.
      Existing attached-Turn coverage now proves exact-Project `a:*` returns the same three Events,
      ACL-only observer broad admission is denied, exact-Agent wait/revocation semantics remain intact, and
      v44→v45→v46→v47 migration is green under strict all-target Clippy/check.
      **v48 durable subscription state owner landed locally:** the second selector consumer extracts one
      shared private `event_placement` primitive for exact-Agent/exact-Project same-Store affinity. One
      subscription row is keyed by recipient Agent + normalized subject and stores StoreScope/placement,
      monotonic generation, private baseline+scan, creator/host authority provenance, recipient management
      evidence and active|lagged|disabled state; backlog remains only the shared immutable Event log.
      Enable requires open recipient + current control/manage + selector placement admission. First enable
      baselines at the safe Event tail; repeated current active enable is a zero-write no-op; disabled,
      lagged or stale-affinity re-enable increments generation and rebaselines; disable tombstones without
      changing generation. Every Agent close path disables live rows in the same lifecycle transaction.
      Management-only bounded inspection exposes no baseline/scan/StoreScope/token. The existing attached-
      Turn regression proves baseline/scan equality, active replay timestamp/position stability,
      disable→generation-2 rebaseline, close fencing, private inspection, and
      v44→v45→v46→v47→v48 migration under strict all-target Clippy/check.
      **v49 typed EventInput + subscription delivery landed locally:** `event_authority` shares exact
      Agent source-first evidence + immutable envelope/data validation across read/delivery, while
      `event_retention` shares only the sealed logical retention floor. `agent_event_inputs` is append-only
      typed Agent input fact storage, not a second Event queue; deterministic delivery IDs bind recipient +
      normalized subscription + generation + Event.id. One same-Store admission transaction reloads the
      active generation/affinity, rechecks creator control-or-manage plus recipient submit, source Agent
      view and preliminary envelope evidence, suppresses self-delivery, dedupes before charging the durable
      causal root, inserts the EventInput and advances recipient Agent rev. Fresh Event.id is the causal root
      when none is inherited; the current projection counts <=256 accepted deliveries/root and max hop<=16.
      The explicit lower `event_subscription_deliver` host-scheduler sweep is bounded/no-worker/no-polling:
      accepted/deduped/proven-denied may advance; Unknown holds; proven placement/retention failure lags the
      generation. Current metadata-only system Events deliver; any DisclosureManifest remains Unknown.
      Existing combined Event coverage proves 3 real EventInputs to a separate recipient, 3 self-suppressed
      skips to the source Agent, drained replay no-op, 3 fresh causal roots at count1, all prior privacy/state
      contracts, and v44→v45→v46→v47→v48→v49 migration under strict all-target Clippy/check.
      **v50 disclosure + causal execution closure landed locally:** accepted EventInputs now retain the
      existing v40 manifest DAG plus a concrete `agent_source` authority root and immutable normalized
      recipient audience. Reader authorization rechecks the current reader; delivery snapshots the recipient
      Agent's current owner/view ACL audience and requires source `share` when that audience broadens beyond
      source viewers. Agent-source and legacy-session roots reauthorize through existing owners; exact active
      materialized policy can authorize an individual reader, while whole-recipient provider/materialized
      expansion remains Unknown until a principal-level provider fence exists. History sealing unions
      EventInput manifests from causal prompt ancestry, retaining source/share dependencies across forks.
      `event_subscription_deliver` returns stable ready input IDs; host-only
      `SessionHandle::bind_event_input` binds one to the normal begin transaction, which records exact
      delivery/root/parent-hop on the run. Descendant system Events inherit the root and increment hop once;
      parent hop16 suppresses hop17 while still reserving source revision. Count256 or hop exhaustion emits
      exactly one non-deliverable host-visible attention commit fact. Combined coverage proves retained
      source-manifest denial after revocation, EventInput→real Turn binding, descendant root/hop 0→1 with
      publication-time max-hop projection, retry inheritance without reusing the EventInput ID, all prior
      Event semantics and v44→…→v50 migration; focused history disclosure tests + strict Clippy/check are
      green.
      **v51 EventTypeRegistry + custom publication landed locally:** the first definition leaf introduces
      one shared private staged-registry primitive over the existing left-right immutable publication owner:
      complete successor build+validation once, exact base-generation CAS publish, lock-free registered
      readers, no placeholder root clock. EventType durable identity is Extension/local id + schema version;
      typed Rust handles pin registration revision/TypeId so unrelated definitions do not stale them while
      exact remove/re-register does. Schema tags ride ordinary Event envelopes/read/EventInput metadata;
      same-subject raw Events remain generic and cannot typed-decode. Host custom publication requires exact
      open Agent + current control and derives the Agent disclosure ceiling. Lower Turn/model publication
      derives source/actor from the exact running Turn, inherits v50 disclosure+causal scope and durably caps
      successful custom publishes at 32/Turn. Pre-cutover custom revisions advance an existing legacy
      SourceEventBook without fabricating legacy deliveries, so the next system transition stays on one
      source-local sequence. Combined coverage proves generic+typed model publication, raw host collision on
      the typed subject, schema-only decode, causal inheritance, legacy revision alignment, and
      v44→…→v51 migration; EventType staging **1/1**, Job Event **4/4**, strict all-target Clippy/check green.
      **model Events tool exposure landed locally:** `aw-tools-adapter::events` adds only
      `events_publish` + `events_subscribe` definitions and a composition-only EventRouterSlot. They use
      normal exact Host/Control ToolPolicy grants + Actor Envelope; no Store capability registry and no fake
      OperationId/OperationRouter entry. The existing durable Agent router is reused as the Store-backed
      EventRouter and rechecks exact Host/Control provenance, ToolContext actor, journal scope, canonical
      execution owner and Store binding. Host-created root + stable delegated Agents install that same router
      in both Jobs/Events slots; legacy one-shot children stay unchanged. The existing durable top-level
      Agent, whose router is available only after persistence load, registers the same two trusted host tools
      at that bind point; remote MCP execution-site owners leave them unavailable rather than mislabel local
      Store effects as remote. Model publish has implicit current source/actor/Turn and reaches the v51
      running-Turn owner directly; this fixed the rejected re-activate-during-active-Turn seam by extracting
      `SessionStore::events_publish_turn`, with SessionHandle remaining a convenience delegate. Model
      subscribe has implicit current recipient, resolves Agent/Project-relative patterns and permits only
      exact same-Project Agent or current-Project `a:*` placement; wider scope stays fail-closed. Focused
      adapter **1/1** proves exact grants/installed-router gating/unchanged ToolContext, Store-backed router
      **1/1** proves relative subscription + real Turn publication/readback + cross-Project denial, and the
      existing v51 combined Event lifecycle remains green. Zero-test filtered historical subagent commands
      are not counted as evidence.
      **v52 EventHandler third consumer landed locally:** EventHandlerRegistry is the second typed leaf on
      the same staged-registry core and owns inert definitions only; registration creates no cursor/authority.
      Store activation persists one authority/StoreScope/placement-bound cursor plus at most one deterministic
      in-flight receipt keyed by activation generation + Event.id, with no payload/output/product-state copy.
      `now|earliest_available` baselines reuse the shared logical retention floor. Poll is EventScan's third
      consumer: proven skips may advance only before a receipt, Unknown holds, structural placement loss
      lags, while service-authority loss blocks. A receipt replays the same immutable Event until explicit ACK;
      ACK re-runs exact source + DisclosureManifest authorization before deleting the receipt/advancing the
      cursor. Suspend preserves cursor/receipt but stops delivery/pinning; compatible activation resumes the
      same generation; lag requires explicit rebaseline/new generation. Handler callback/product state and
      external-effect idempotency stay host-owned; no EventInput/Agent rev/causal budget or second Event
      queue exists. Shared selector hashing/public Event projection/earliest-retained-floor mechanics were
      reused rather than cloned. Focused Handler registry **1/1**, real receipt lifecycle **1/1**, EventScan
      **1/1**, projection **1/1**, EventType **1/1**, combined Event migration/lifecycle **1/1** and strict
      affected Clippy/check are green; migration now reaches v52.
      **v53 same-store cross-Domain Event universes landed locally:** the reviewed broad Agent-subtree
      grammar is exact/wildcard Domain + exact/wildcard Principal + wildcard Project + wildcard Agent. One
      private `universe` placement shape reuses StoreScope and the existing Domain/Workspace owners; for the
      scanning principal it enumerates only currently-authorized active Domains and requires each included
      Domain's authority Store to equal this StoreId and every active Workspace to be locally hosted.
      Hidden remote Domains do not perturb affinity; an authorized remote Domain makes read stale and
      subscription/Handler lagged rather than returning a partial world. Concrete source membership + Agent
      view + DisclosureManifest checks remain per Event, and EventInput admission rechecks the same placement-
      aware source evidence after scan. No topology generation or merged cursor was added: production
      Domain/Workspace owners do not retarget Event-store placement in place; Workspace writer epochs are
      intentionally not misused as Event placement generations. v53 only widens the existing three durable
      placement-kind CHECKs to include `universe` while preserving progress/receipts. Model contextualization
      now exposes only these same provable exact/Project/universe shapes. One grouped regression uses real
      Agents in two distinct local Domains: read sees both Events, subscription self-suppresses one and admits
      the cross-Domain EventInput, Handler ACKs both; hidden remote Domain is invisible to affinity, while an
      authorized remote fixture stales/lags all three. EventSubject **2/2**, cross-Domain grouped **1/1**,
      Handler lifecycle **1/1**, combined migration/lifecycle **1/1**, model contextualizer **1/1**, model
      router **1/1**, affected all-target check and strict Clippy are green; migration now reaches v53.
      **v54 final Event delivery cutover landed locally / Phase 2 complete:** one schema-owner IMMEDIATE
      transaction proves each legacy SourceEventBook next revision equals `event_sources_current.next_event_rev`,
      writes `delivery_cutover_rev = current next_event_rev`, translates exact result/settled/attention rules,
      bridges only genuinely pending pre-cutover rows through the normal typed EventInput owner, clears old
      pending JSON and fences all later non-empty legacy subscription admission. Whole revisions stay on one
      owner. Same-revision same-effective-mode legacy names coalesce under deterministic
      source/revision/recipient/generation/mode identity; existing ordinary exact DL-200 subscriptions are
      preserved via a `shadow_existing` compatibility overlay rather than overwritten. Already-accepted
      legacy `qi_...` Inputs keep their exact factual identity and receive only an immutable
      `legacy_protected` disclosure sidecar. Its frozen ceiling contains only the factual recipient actor;
      a later ACL viewer is not inferred as historical audience. Where the legacy sender hash uniquely
      reconstructs the source Agent, the normal `agent_source` root is retained so future view/share can
      explicitly reauthorize expansion; otherwise the fact stays hard-frozen. New v54 sources are born with
      cutover rev 1. Runtime reconciliation is worker-free: existing source-transition wake points drive only
      translated compatibility subjects, accepted EventInputs project into existing ActorQueue custody under
      their exact `edi_...` ID, and live-owner registration/restart reprojects any unconsumed compatibility
      Input with no factual run binding. Focused cutover **1/1**, combined v44→...→v54 migration/lifecycle
      **1/1**, Agent Jobs group-authority **1/1**, affected all-target check and strict Clippy are green; generic
      zero-test name filters are not counted.
      **EventInput adapter reconciliation:** the three uncommitted forwarding
      edits required by original v54 Actor queue calls are retained in signed
      history; BudgetJournal now forwards both trusted causal-binding methods
      to the original SQLite owner. Real stable child accepted EventInput
      reaches its original budgeted Turn and descendant result, with exact
      causal root/hop, duplicate suppression and no next-Turn hint leakage.
      No new schema/owner/scheduler. Journal 14/14, Store Event
      2/2, Actor queue and wake/disclosure 1/1 each, stable child 2/2,
      strict affected Clippy, durable-only and minimal all-target checks,
      full CLI and scoped fmt/diff passed. Restore workspace-only child
      private-state feature guard; the previous durable-only binary
      compilation blocker is corrected without widening runtime authority.
      Exact mechanical formatting follows in a separate commit.
      **Next:** begin sealed Phase 3 — one durable DriverKey plus shared Prepared/ExternalEvidence contracts
      for bounded SourceSet capture/restore, checkpoint constructors and driver recovery. Legacy cutover
      contraction remains Phase 7 after cross-version drain/restart proof.
- [~] **Phase 3 UNDERWAY** — one durable DriverKey and shared Prepared/ExternalEvidence contracts
      for bounded SourceSet capture/restore, checkpoint constructors and driver recovery.
      **first SourceDriver leaf/prerequisite landed locally:** `aw-agent-core::source_driver` reuses the
      Phase-2 private staged-registry core; durable `DriverKey` is stable built-in/Extension namespace +
      local ID only, while `DriverSchemaPin` keeps binding/anchor/recovery schema adjacent and independent
      of runtime registry generation. Exact typed handles pin registration revision/type; durable resolve
      uses DriverKey + artifact schema and survives unrelated leaf publication. The leaf is deliberately
      add-only until Store can prove the complete live binding/anchor/unresolved-recovery dependency set;
      no caller-supplied incomplete pin list can authorize replacement/removal. Shared validated vocabulary
      now includes SourceName/access/checkpoint policy, symmetric Capture/Restore Prepared descriptors,
      `NotStarted|Completed(evidence)|Unknown` inspection, typed non-secret recovery fields and immutable
      vs opaque-held-fence ExternalEvidence. Opaque fence handle is not publication authority; later
      constructor must hold the live provider fence through AW commit. Host effective SourceSet limit
      defaults to 128 and may only be lowered; absolute safety ceiling remains 1024. Focused SourceDriver
      **1/1** + repository fmt, full workspace all-target check, strict aw-agent-core Clippy and scoped diff-check are green.
      **v55 binding/restart owner landed locally:** `sandbox_source_bindings_current` retains exact
      named SourceBinding identity, DriverKey + binding_schema, access, checkpoint policy and binding_rev;
      v54 migration seeds empty SourceSets. Trusted fresh Sandbox publication atomically admits the
      complete already-materialized set under the effective host limit, with absolute bounded decoding.
      Owner/direct startup and staged SQLite backup restore resolve every live binding through the
      installed registry; incompatible/missing pins retain their exact rows with durable recovery_required
      diagnostics, and compatible reinstall revalidates without advancing revisions. Snapshot metadata
      omits protected source/locator values. Agent selection and source-bearing close fail closed until
      realization/lifecycle support; no implicit replacement, rebind or external effect.
      Grouped Sandbox owner **2/2** and SourceDriver **1/1** are green. Full workspace all-target
      check, strict affected-crate all-target Clippy, repository fmt and scoped diff-check are green.
      **Git clean/dirty capture and retention landed locally:** concrete `aw-git/source-driver`
      registers builtin/git (binding schema 1, anchor 1–2, recovery 1–3) in the existing leaf;
      the default Git library stays Agent-independent. Shared bounded tree observation and read-only
      Prepared planning bind exact source/checkout/base, Git-normalized tree and index/untracked
      fingerprints. Two independent private indexes seeded from HEAD produce the same dirty tree;
      the deterministic synthetic commit binds the preparation identity and original base parent.
      Final tracked contents/deletions and nonignored untracked regular files are captured; tracked
      symlinks are entries, untracked links are not traversed. Clean initialized gitlinks capture
      exact nested HEAD, uninitialized empty gitlinks retain the indexed OID; dirty nested sources
      fail closed. Clean/dirty capture uses one create-only private retention ref, immutable content
      anchor and exact read-only recovery inspection, including schema-1 compatibility. Missing,
      changed or damaged retention is Unknown; no blind retry, original HEAD/index mutation or
      retention cleanup. Snapshot-local object closure and synthetic identity are verified; ref
      retention and live AW barriers remain the future publication owner's responsibility.
      **Isolated Prepared Git restore landed locally:** recovery schema 3 binds exact retained anchor,
      origin checkout, absent private destination and parent identity. The fresh linked worktree
      remains detached at original base HEAD with its real index based on that commit. Dirty content
      is materialized through a private index; synthetic HEAD is never exposed. Shared tree observation
      verifies captured contents including formerly tracked additions, independent of base index.
      Unchanged gitlinks are empty/uninitialized; new/changed gitlinks and ambiguous directory
      replacements fail closed before materialization. No submodule fetch/initialization. Recovery
      requires exact operation-marked registration and complete matching materialization; absence,
      partial or changed effects are Unknown, no automatic retry or removal. HeldFence is identity
      only; the future Store owner must hold the live local source/destination barrier through commit.
      Real Git suite **32/32**, grouped capture/restore, retention, restart, legacy schema and failure
      boundaries. Workspace all-target check, strict Git feature Clippy, default-feature check,
      repository fmt and scoped diff-check are green on L5.
      **v56 checkpoint storage landed locally:** common validated SourceAnchor/SourceSet, typed
      Git anchor roundtrip (no Store Git dependency), immutable checkpoints and checkpoint_sources
      with live HistoryBase retention, captured layout, version/retention identities and independently
      versioned driver schemas. Retirement preserves replay identity without a live history root.
      The private complete-set publication helper is qualified at the storage boundary only;
      source-bearing production publication remains closed pending Prepared/fences. Trusted Rust
      history-only construction uses the latest settled HistoryBase, current view, and indexed
      stable authenticated request provenance; replay precedes ref resolution and rechecks disclosure,
      no Agent revision mutation. Metadata reads omit protected source identities. Owner/direct
      startup and staged backup restore use the same registry snapshot/compatibility transaction
      for bindings and retained anchors; retired rows awaiting cleanup remain dependencies.
      Missing/incompatible schema keeps exact anchors and marks recovery_required, not materialization
      authority. Grouped checkpoint owner **1/1**, Sandbox owner **2/2**, SourceDriver **1/1**, real
      Git suite **32/32** (typed anchor roundtrip). Strict affected-crate all-target Clippy with
      Git source-driver, full workspace all-target check, repository fmt and scoped diff-check
      are green.
      **v57 construction receipt/source recovery custody landed locally:** existing immutable
      construction audit owner now has one indexed replay lookup across historical task-only and
      current typed receipts. Task-bearing Agent construction uses the shared claim/CAS transition;
      legacy receipts decode their original stable creator without rewriting audit. Named
      PreparedSourceSet uses the common source bound, exact operation/preparation ID, unique names/
      effect identities and driver recovery schema. The indexed prepare identity is reserved once.
      Unresolved capture/restore receipts retain private candidates/descriptors; history-only/
      task-free constructors cannot bypass a consumed effectful request. Security audit metadata
      omits protected descriptors. Startup/staged restore resolve current unresolved dependencies
      from indexed original claims and the same SourceDriver snapshot as bindings/anchors.
      Missing/incompatible definitions leave exact Prepared/Unknown custody; no blind retry,
      external effect or terminal source transition. Grouped construction receipt **1/1**, actual
      task-bearing Agent create/replay **1/1**, checkpoint owner **1/1**, Sandbox owner **2/2**,
      SourceDriver **1/1**, strict affected-crate Clippy, workspace all-target check, fmt and
      scoped diff-check are green. Broader Agent-host **1/2**: unchanged legacy
      subscription fixture refuses at v54 cutover (not claimed green).
      **Store-local source mutation barrier landed:** validated binding/anchor sets share
      DriverKey + SourceRef scopes, deduplicated after the original source-count bound. Existing
      coordination execution leases acquire the whole set atomically for the exclusive owner
      incarnation and preparation identity (no timed renewal); active or hazard conflicts refuse,
      independent sets proceed. Exact live token revalidation and settlement in the publication
      transaction, rollback retains claims, Unknown/abandon/restart preserve hazards. Generic raw
      lease APIs cannot bypass reserved source scopes. Existing fresh Sandbox source metadata
      admission checks the same scopes transactionally. No new lease table, migration or driver
      effect. Source-bearing Agent execution remains closed; cross-Store/external fences and
      full runtime writer/structural mutation participation are not yet implemented.
      Grouped source barrier **1/1**, affected coordination **3/3**, Sandbox **2/2**,
      construction receipt **1/1**, strict Store Clippy, workspace all-target check, fmt and
      scoped diff-check are green.
      **Receipt-bound checkpoint capture preparation landed:** trusted source-bearing planning
      selects the current required or explicit named bindings, resolves exact binding schemas,
      checks current Agent view/open same-Project placement and settled HistoryBase/run hazards.
      Read-only host planning runs outside SQLite with the owner-minted candidate ID. Final
      pre-effect transaction reobserves exact binding/Sandbox revisions, history and access
      generation and commits the complete source barrier and Prepared receipt together. Replay
      precedes planning; missing, partial, incompatible and stale inputs refuse. Additive capture
      boundary retains selected bindings and note in the existing receipt; startup resolves
      binding and recovery dependencies. Live Prepared capture rechecks the exact receipt and
      complete barrier; Unknown settles all scopes as hazards atomically. Source grants/external
      fences remain separately authorized by the trusted host; production source-bearing
      realization/publication stays closed. Empty automatic selection routes to the future
      history-only wrapper. Grouped capture preparation **1/1** (test-only source-bearing fixture),
      checkpoint owner **1/1**, source barrier **1/1**, construction receipt **1/1**, Sandbox
      **2/2**, task-bearing Agent create **1/1**, strict Store Clippy, workspace all-target check,
      fmt and scoped diff-check are green.
      **Exact Prepared capture inspection/recovery landed:** authenticated original receipt lookup,
      current view and compatible driver schema checks; complete same-generation hazard set
      reclamation in one existing coordination transaction, with no new operation or live-token
      theft. Read-only host inspection receives the exact original named bindings/descriptors
      under the barrier; only the complete matching Completed set returns an inspected token.
      Missing, partial, NotStarted/Unknown and mismatched results preserve unresolved custody;
      no blind replay or generic release. Evidence is not authority. Stale original boundary
      can be inspected but fails publication revalidation. Grouped capture owner **2/2** covers
      real disk restart and fixture effects (source-bearing association test-only).
      Source barrier **1/1**, construction receipt **1/1**, checkpoint owner **1/1**,
      coordination **1/1**, strict Store Clippy, workspace all-target check, fmt and
      scoped diff-check are green.
      **Evidence-fenced checkpoint publication landed:** generic core SourcePublicationProof
      distinguishes immutable/non-revocable evidence from a live provider-owned fence guard.
      Trusted verifier revalidates exact descriptors/results/fingerprints/current authority;
      saved HeldFence handles cannot substitute for guards. Shared private construction receipt
      publication owns the complete matching proof set through commit/rollback and checks
      the exact unresolved receipt/preparation barrier. Checkpoint owner rechecks current
      Store authority/history/binding boundary in the final transaction; all anchors, local
      provenance, Applied receipt and lease settlement commit together. Failure preserves
      Unknown custody; replay uses original fingerprint and current disclosure without effects.
      No new registry or migration; reviewed concrete external fences and runtime realization
      remain separate. Grouped capture-owner **2/2** includes final authority revocation,
      live guard lifetime, saved handle refusal, atomic rollback and exact replay. Checkpoint
      owner, receipt, barrier, task-bearing Agent create and SourceDriver **1/1 each**;
      strict Core/Store Clippy, workspace all-target check, fmt and scoped diff-check green.
      **Receipt-bound restore preparation/inspection landed:** exact live checkpoint HistoryBase,
      retained named SourceSet and current Derive/Share/HistoryGrant checks use the existing
      history owner, current destination Project writer and fresh Agent/root/branch/Sandbox IDs.
      Receipt references retained checkpoint anchors, pins exact source set/layout and original
      literal request, preserves captured layout and complete restore descriptors; startup
      resolves anchor/recovery schemas. Capture/restore share claim, exact receipt/barrier check,
      Unknown settlement and existing hazard recovery. Planning is read-only; restart inspection
      never replans/reexecutes. Complete matching bindings/evidence only; retired checkpoint
      blocks publication. Grouped restore **1/1**, including source history advance, rollback
      of the ordinary exact-history constructor, private candidate identity, partial effects
      and restart. History owner **4/4**, capture owner **2/2**, checkpoint, receipt, barrier
      and task-bearing Agent create **1/1 each**; strict Store Clippy, workspace all-target
      check, fmt and scoped diff-check green. Source-bearing Agent realization/publication
      remains closed; no migration.
      **Atomic source-bearing restore publication landed:** existing Sandbox owner publishes
      fresh candidate bindings; constructor-owned FreshSandbox selection enters the ordinary
      resource/Agent/exact-history constructor without an intermediate auto Sandbox. Complete
      live driver proof set, current retained history/destination/writer/registry checks,
      fresh layout, new Agent/Sandbox/HistoryGrant, commit-log provenance, Applied receipt and
      complete lease settlement share one commit. Rollback preserves unresolved custody.
      Original fingerprint replay survives checkpoint retirement. Restored Agents are readable
      but held; direct Session activation/model-context admission, Actor/queue admission and
      reopening refuse pending actual source-aware execution authority. Startup accepts only
      held quiescent exact-layout associations; missing drivers degrade metadata. No copied
      grants/secrets/live state or new visibility owner. Grouped restore **1/1** includes actual
      publication/rollback/restart; capture **2/2**, checkpoint **1/1**, Sandbox **2/2**,
      History **4/4**, receipt/barrier/task-bearing create **1/1 each**, Actor admission **2/2**,
      Session view **6/6**, strict Store Clippy, workspace all-target check, fmt/diff-check green.
      **V58 independent SandboxGrant evidence landed:** one row per exact Agent/Sandbox,
      no implicit grants; trusted exact actor/stable user + host policy/authority identity,
      current Agent access-generation dependency, bounded exact source binding pins.
      Project writer-authorized CAS issue/revoke with retained revisions and no Agent/Sandbox
      revision fanout. Issuance refuses stale host subject or binding; current read-only
      preflight checks actor/access/host identity and binding compatibility, intersects
      binding/grant/current host/tool source ceilings, denies omitted names. Direct exact
      actor ceiling; no group-wide expansion or new physical policy owner. Runtime
      source-bearing execution remains held; observation is not an effect capability.
      Grouped grant **1/1** covers v57 migration, same-Sandbox independent authority, ACL
      broadening, narrowing, stale source/authority rejection, revoke/reissue/restart.
      Sandbox **2/2**, checkpoint/capture/restore **4/4**, receipt/barrier/SourceDriver
      **1/1 each**, strict Core/Store Clippy, workspace all-target check, fmt/diff-check green.
      **Typed SandboxDriver and fenced host effect handoff landed:** native typed leaf
      reuses StagedRegistry and NativeDefinition with SourceDriver, registry-bound handles,
      add-only dependency policy. Trusted live policy/tool guard, exact requested source
      modes and Store/writer/layout observation precede inert driver preparation outside
      SQLite. One-shot start rechecks the boundary and claims the whole read/write source
      set before handing off to the original effect owner. Guard survives start, not
      Process lifetime. Caller owns durable intent/identity; no separate execution ledger.
      Factual settlement releases claims and advances Sandbox rev once for settled write
      capability; NotStarted is neutral and Unknown preserves hazards. No runtime dispatch
      promotion, concrete containment claim or Agent rev fanout. Grouped effect **1/1**
      with real fixture file effects, revocation race, full barrier, guard and restart.
      Sandbox owner **4/4**, checkpoint/capture/restore **4/4**, receipt/barrier/SourceDriver
      **1/1 each**, strict Core/Store Clippy, workspace all-target check, fmt/diff-check green.
      **Original Process host composition landed:** SQLite-only aw-host source-effects
      consumes the prepared driver command through the shared PipeProcess/aw-process
      path. ProcessToolAuthority reuses the existing exact authenticated tool binding
      and synchronous publication fence for the Store claim; revocation after admission
      uses original cancellation/watch semantics. Typed launch pins and source-policy
      guard transfer into the actual spawn lane, including dropped awaiters. No second
      Process or policy owner; ordinary PipeSpec/driver launches share output setup.
      Definite no-spawn vs uncertain setup preserved without invented ProcessTerminal.
      Original effect owner records actual facts before settlement; known terminal plus
      driver-confirmed source quiescence required for release, otherwise Unknown.
      Grouped real host Process **1/1** covers revocation, pre-cancel/OS refusal, actual
      mutation and terminal, lease release/revision, unknown restart. Fixed fixture
      command is not arbitrary shell containment; frozen physical plan untouched.
      Host **14/14**, PipeProcess **27/27**, Sandbox **4/4**, strict Host/Adapter/Store
      Clippy, workspace all-target check, minimal check/no SQLite dependency, fmt/diff-check
      green (minimal retains two existing CLI dead-code warnings).
      **Direct journal-linked source custody landed:** exact active original ToolStarted
      (Turn/call/source/effect/site/actor/writer epoch) identifies one source effect.
      ProcessToolAuthority supplies the live binding; tool origins cannot use the generic
      Host ID namespace. One immutable local commit-log custody fact plus existing
      source barrier commit before launch; exact named modes and versioned-binding digest,
      no duplicated ToolRecord or Process lifecycle. Original intent cannot relaunch.
      Matching ToolFinished and factual quiescence/no-start are required for release;
      release fact references original terminal and commits with barrier/rev settlement.
      Missing terminal/uncertainty preserves hazards. Terminal-linked recovery reclaims
      exact set under current disclosure/Project writer and compatible drivers, not a
      new grant/effect; released replay performs no inspection/write. Existing host
      regression uses real TurnJournal and real Process, including duplicate start,
      missing terminal, unproven quiescence, restart and idempotent release.
      Host **14/14**, Sandbox **4/4**, checkpoint/capture/restore **4/4**, barrier/receipt
      **1/1 each**, strict Host/Store Clippy, workspace all-target check, fmt/diff-check green.
      **Pinned native filesystem route landed:** shared original canonical request/engine/
      limits/output over existing platform CapabilitySet. One exact independently resolved
      source directory and tool-root identity, effective read/write capability, no ambient
      or legacy fallback, no multi-source/Graph/Process admission. Original host router
      and ToolResult hook, exact bound Agent/Turn/ToolCall including actual arguments,
      current ToolBinding + Actor Envelope commit; shared SourceToolAuthority for native
      and Process. Weak registration-side authority prevents router/registry ownership
      cycle; explicit install refuses mismatched owner or occupied slot. Pinned capability
      and host guard follow blocking worker. Positive quiescence is durably recorded
      before original ToolFinished with complete claims retained; post-receipt hook or
      restart uses the same release transaction, no pending completion map/duplicate
      receipt. Unknown stays fenced. Grouped native regression uses real pinned read/
      write, symlink escape refusal, changed arguments, post-journal hook and missed-hook
      restart. Actual Actor Service installation/materialization authority still pending.
      Host **15/15**, native adapter **99/99**, router **3/3**, tool authority **6/6**,
      Sandbox **4/4**, checkpoint/capture/restore **4/4**, barrier/receipt **1/1 each**;
      strict Core/Host/Adapter/Store Clippy, workspace all-target, minimal/no SQLite,
      fmt/diff-check green (minimal retains two existing CLI dead-code warnings).
      **Concrete Git native resolver + root-free host builder landed:** actual Store
      registered typed Git driver verifies independently approved checkout path/physical
      identity and original source/materialization stamps before realizing native capability.
      Existing Repository pins survive until the narrowed capability pins the same root.
      Git admin/common/pointer exclusions use platform CapabilitySet; host live policy
      and private-artifact registry remain independent. Resolver runs on blocking worker;
      final effect admission revalidates original Store boundary. SourceFilesystemRoute
      configure uses the original registration/policy/parallelism/router/hook owners,
      explicit canonical native-only selection, exact authority/limits, no ambient root
      open or fallback, no shell/Jobs/control/remove. Optional Git source-effects feature.
      Existing grouped native regression uses real Git when enabled; original restore
      regression qualifies exact restored materialization and wrong root/identity/admin
      mapping refusal. Held production admission stays closed. Git **32/32**, Host
      **15/15** with Git and **15/15** without, native adapter **99/99**, router **3/3**,
      Sandbox/checkpoint **4/4 each**; strict Git/Host/Adapter/Store Clippy, workspace
      all-target, minimal/no Git or SQLite dependencies, fmt/diff-check green.
      **Live native approval and Actor host selection landed:** independent exact
      directory/source/Agent/actor/Store approval with retained physical pin, real policy
      digest and existing CAS grant publication. Live revocation waits for original
      guards and permanently withdraws the approval; persisted grant alone insufficient.
      GitNativeSourceHost composes the existing driver handles, live approval, root-free
      builder and fresh per-build router. HostAgentActivation selects it explicitly and
      checks the original Store gate before any ambient tool-root realization. No native
      Job/control/wake grant or production source-bearing admission opened. Grouped
      native regression covers separate publication, exact owner/backing binding,
      tool selection and withdrawal in both feature variants; source-free task activation
      remains green. Revalidated interrupted work without touching concurrent journals:
      Host **15/15** with Git and **15/15** without, Sandbox/checkpoint **4/4 each**,
      router **3/3**, task-bearing activation **1/1**. Strict Host/Store/Adapter
      Clippy, workspace all-target, durable-only/minimal and minimal dependency
      exclusion, fmt/diff-check green (two existing minimal CLI warnings).
      **Quiescent metadata-only source binding mutation landed:** trusted host
      sandbox_sources_set uses original Project writer + Sandbox rev CAS, compatible
      incoming driver, bounded selection, and complete old/incoming source scopes free
      of active/Unknown claims in the same transaction. Shared legacy run/hazard
      quiescence check with capture includes all backing Sessions of sharing Agents.
      First attach only unused isolated known layout; existing source-bearing Agents
      held; final removal blocked pending safe source-free layout. Caller verifies
      complete physical layout and independent source authority; no external effect
      or new durable receipt for metadata-only changes. Changed binding uses next
      Sandbox rev, never reuse name generations; unaffected binding and Agent revs
      unchanged, idempotent no-op, local source-change provenance. Grouped grant
      regression now uses real mutation, including remove/reinsert identical source,
      complete-set barriers, stale grant/CAS and restart. Sandbox **4/4**,
      checkpoint/capture/restore **4/4**, barrier/receipt **1/1 each**, real Host
      source effects **2/2**; strict Store Clippy, workspace all-target, fmt/diff-check green.
      **Checkpoint retirement and retention reconciliation landed:** bounded live
      list (current View, exact immutable cursor), current Manage idempotent retirement
      retains tombstone/replay identity, no Agent rev fanout; unresolved restore
      pins history/anchors and blocks retirement. Trusted cleanup uses retired anchor
      rows as original intent and existing complete source claims; no second ledger.
      Current Manage, independently authorized external cleanup/fences, compatible
      schemas and no shared live retention. Inspect outside SQLite; exact Unknown
      hazards recover with original set even under lowered limit; final complete
      row deletion + claim settlement atomic, replay no inspection. Actual Git ref
      release verifies repository identity and exact private ref, no-deref expected
      OID CAS + absence verification; changed/symbolic refs fail closed, no worktree/
      object/HEAD/index deletion. Existing grouped checkpoint/restore and Git
      regressions exercise retirement, shared/unknown custody, restart and CAS release.
      Trusted driver/Store seam only; automated production cleanup and RPC pending.
      Git **32/32**, checkpoint/capture/restore **4/4**, Sandbox **4/4**, barrier/
      receipt **1/1 each**; strict Git/Store Clippy, workspace all-target, fmt/diff-check green.
      **Source-bearing Sandbox logical close landed:** original Project writer and
      exclusive Store owner; all bound Agents closed, no live exact-path sharing
      Agent, legacy layout quiescence and whole retained-source set unleased. Missing
      driver or lowered admission limit cannot prevent metadata retirement; original
      binding/dependency rows remain, closed compatibility revalidated on restart.
      Exact known closed retained cwd/tool-root paths fenced across Store constructors,
      automatic/explicit selection, legacy execution and binding mutation (physical
      alias/ancestor/cross-Store authority remains host-owned). No ambient reuse,
      physical deletion or new lifecycle owner. Existing restore regression exercises
      close/refusal, Unknown recovery, missing driver, retained files/pins and restart.
      Sandbox **4/4**, checkpoint/capture/restore **4/4**, barrier/receipt **1/1 each**,
      real Host source effects **2/2**; strict Store Clippy, workspace all-target,
      fmt/diff-check green.
      **Closed-Sandbox retained-layout release landed:** trusted reconciliation of
      exact original versioned bindings and closed layout; shared existing close/run/
      hazard checks, compatible driver, open shared-materialization/known layout/child
      dependencies and complete source barrier. Checkpoint and Sandbox cleanup reuse
      one claim-or-recover helper; retained rows are intent, no new ledger. Caller proves
      exact physical release and whole layout safe, retaining returned external guard
      through commit. Unknown retains complete bindings/claims; successful atomic
      release removes bindings, advances Sandbox rev once and records provenance.
      Historical source Session remains fenced by immutable release fact; fresh clean
      baseline may reuse released layout. Existing grouped restore regression covers
      open dependency, partial cleanup, restart, lowered limit and idempotency.
      Trusted seam only; actual managed Git worktree cleanup and production physical
      authority remain pending. Sandbox **4/4**, checkpoint/capture/restore **4/4**,
      barrier/receipt **1/1 each**, real Host source effects **2/2**; strict Store
      Clippy, workspace all-target, fmt/diff-check green.
      **Managed Git restore-materialization release landed:** original Prepared
      descriptor + exact published binding, existing parent/source/checkout identity,
      detached base/operation lock, exact original tree/index verification. Unchanged
      clean/captured-dirty release via exact Git worktree removal under independent
      physical fences; later edits, extra files, changed identity/marker/index, missing
      content or relocated registration fail closed. No broad prune or shared backing
      deletion. Require absent target/registration/operation marker, including restart.
      Checkpoint ref may already be retired. Original Applied restore preparation
      resolves through existing indexed claim/current receipt and exact candidate/
      bound Agent/result identity; compatible recovery schema, retained closed Sandbox
      and trusted Project/source authority. No new durable ledger. Existing Git/Store
      grouped regressions cover actual cleanup, changed/foreign worktrees, absent
      replay and exact provenance after retired anchor cleanup/restart. Git **32/32**,
      checkpoint/capture/restore **4/4**, Sandbox **4/4**, receipt/barrier **1/1 each**;
      strict Git/Store Clippy, workspace all-target, fmt/diff-check green.
      **Metadata-only fresh baseline restore landed:** explicit None/empty Auto
      capture shares immutable checkpoint owner; empty Auto verifies no required
      bindings and keeps Auto replay identity/coverage, latest committed history.
      Restore exact history through ordinary fresh Agent/Sandbox constructor, same
      candidate checks and literal replay as captured-source restore. Independently
      authorized fresh current baseline may contain already-materialized sources
      (only ephemeral for empty Auto); no captured-source fallback. Complete incoming
      scopes unleased, source-bearing admission held, known exact open/retained
      execution paths excluded across Store. One atomic Applied receipt without
      fictitious Prepared or empty descriptors, no new ledger/schema. Existing grouped
      regressions cover latest history, required-source refusal, authority, current
      baseline, original replay after retirement/restart. Effectful baseline materialization
      and production policy remain with their Prepared/host owners.
      Checkpoint/capture/restore **4/4**, Sandbox **4/4**, receipt/barrier **1/1 each**,
      real Host source effects **2/2**; strict Store Clippy, workspace all-target,
      fmt/diff-check green.
      **Unpublished capture/restore candidate reconciliation landed:** original
      Prepared live abandon or exact restart hazard recovery; current inspection and
      independent cleanup authority, indexed initial/current receipt and unpublished
      candidate checks, complete source set. Trusted proof of release/absence with
      external guard held through atomic Rejected + barrier settlement. Unknown
      retains original custody; Rejected replay never inspects/replans; Applied
      cannot abandon. Reuse candidate absence and recovery primitives; no new ledger.
      Git releases exact prepared capture retention using original descriptor and
      conditional ref deletion; exact completed or untouched registered restore
      candidates use existing verified removal. Foreign/modified/partial content,
      changed refs and uncertain scratch/registration remain fenced. Existing
      grouped regressions qualify partial cleanup/restart, lowered limits, replay
      and real Git release. Production reconciliation/physical authority and
      arbitrary partial/scratch cleanup remain pending. Git **32/32**,
      checkpoint/capture/restore **4/4**, Sandbox **4/4**, receipt/barrier **1/1 each**;
      strict Git/Store Clippy, workspace all-target, fmt/diff-check green.
      **Shared custom initial history ACL landed:** ordinary history-derived
      agent.create and both restore paths use existing AgentCreateAccessGrant,
      destination principal resolution, current manifest disclosure and initial ACL
      owner. One complete HistoryGrant + initial ACL, no sequential expansions or
      source authority. AgentHistoryForkAccess Custom (Clone, existing unit encoding
      unchanged); literal receipt semantics; current preflight and final revalidation.
      Grouped history/restore tests exercise actual custom viewer history, invalid
      audiences before planning, one grant and no source grant. Unchanged broad
      agent_host state-shell test hits retired legacy Job Event admission; original
      task-bearing creation passes. Initial task integration remains separate.
      Final focused checkpoint **4/4**, history **4/4**, task creation **1/1**,
      Sandbox **4/4**, receipt **1/1**; strict Store Clippy, workspace all-target,
      fmt/diff-check green.
      **Captured-source restore initial task landed:** shared InitialTask mints
      original candidate queue identity, encrypted custody and trusted site, used
      by ordinary Agent create and restore. Optional task digest in request
      fingerprint, old taskless serialization unchanged. Prepared receipt + complete
      source barrier before task write, verify custody before final commit, one
      ordinary Pending input atomic with fresh Agent/Sandbox/history/ACL/Applied.
      Held source admission remains; abandon releases private task only after
      complete source cleanup, Unknown/replay preserve original custody. No new
      queue owner or ledger. Existing grouped restore covers restart, rollback
      after queue insertion, exact pending input, replay and abandonment.
      Baseline task explicitly unsupported until task-only Prepared recovery.
      Checkpoint **4/4**, task creation **1/1**, receipt **1/1**, Sandbox **4/4**,
      encrypted queue restart **1/1**; strict Store Clippy, workspace all-target,
      fmt/diff-check green.
      **Task-only baseline restore landed:** None/empty Auto with optional initial
      task through original InitialTask/Prepared/queue owners; trusted site, exact
      original layout and canonical baseline digest, no source lease. Existing
      exclusive Store connection serializes bounded local vault write + recovery
      + publication; shared custody methods on original vault, no connection reentry
      or external callbacks. Missing master refuses regeneration; unresolved task
      receipts retain checkpoint history. Resume verifies original ciphertext and
      current exact baseline authority, never rewrites missing input or materializes.
      Abandon deletes only private task, Rejected replay inert, Applied protected.
      Atomic Agent/Sandbox/history/ACL/Pending/Applied, ordinary source-free
      admission or held source-bearing admission. Grouped restore covers failure,
      restart, retained history, exact selection, abandonment and replay.
      Checkpoint **4/4**, receipt **1/1**, task create **1/1**, Sandbox **4/4**,
      SecretStore **6/6**, queue restart/missing master **2/2**; strict Store Clippy,
      workspace all-target, fmt/diff-check green.
      **Fenced Git checkpoint restore host consumer landed:** registered driver +
      original Store Prepared/recovery/publication/cleanup owners, no extra ledger.
      Replay before layout/approval; exact whole-set live independent host fence
      covers repository administration, retention, source disclosure and fresh
      destination isolation. Approved canonical checkout/parent identities and
      original descriptor/anchor/target checked before effects or inspection.
      Restore only after Prepared; resume inspects without executing/replanning;
      publish revalidates under the actual live guard through Applied; abandon
      releases only original unpublished candidates through Rejected. Two real
      dirty Git sources, incomplete approval, failed commit, restart, wrong
      destination refusal, original recovery, replay, abandonment and unchanged
      source HEAD/index in one grouped Host regression. Host **16/16**,
      Git **32/32**, checkpoint owner **4/4**; strict affected all-target/all-feature
      Clippy, workspace all-target/all-feature check, scoped fmt/diff green.
      Trusted captured-Git composition
      only: actual production physical/provider approval provisioning, mixed
      drivers, effectful baseline, partial/scratch cleanup and RPC remain open;
      source-bearing execution stays held, schema v58 unchanged.
      **Managed closed-Sandbox Git retirement consumer landed:** reuse original
      retained bindings, Applied descriptors, source barrier, independent live
      whole-layout fence and Store settlement; exact approved origin/target
      verification shared with restore. Require unchanged initial binding
      generations and complete disjoint locations. One checkout root or a
      private parent containing only direct managed checkout children; cwd must
      be contained. Refuse foreign entries, verify exact releases and absent/empty
      whole root; never delete extra files or shared backing. Partial release
      retains whole-set custody across restart/lowered source limit. Released
      replay performs no authority/driver call. Extended real grouped Host
      regression covers checkpoint-retention release, ordinary close, wrong
      locations, foreign files, later work and partial cleanup/recovery.
      Host **16/16**, Git **32/32**, strict affected Clippy, workspace all-target/
      all-feature check and scoped fmt/diff passed. Other layouts, changed bindings, mixed drivers and production physical/
      provider authority provisioning remain separate. Schema v58 unchanged.
      **Effectful versioned baseline restore landed:** original Prepared restore
      constructor and source barrier cover independently selected retained destination
      versions without altering the checkpoint SourceSet or coverage. None permits
      required/ephemeral sources; empty Auto only ephemeral; captured sources cannot
      be replaced. Receipt owns exact baseline selection; startup compatibility,
      recovery, encrypted initial task, fenced publication and abandonment reuse
      existing owners. Git host shares replay-first restore flow. Extended grouped
      regression covers real dirty Git baseline, forbidden substitution/Auto,
      failed commit, history retention, missing-driver restart, exact resume/replay,
      and task-free ephemeral Auto abandonment. Host **16/16**, checkpoint
      **4/4**, construction receipt **1/1**, strict affected Clippy, workspace
      all-target/all-feature check and scoped fmt/diff passed. No schema or second ledger. Selection/retention authority is independently supplied; new snapshot creation
      and unversioned baseline effects are still pending.
      **Fenced Git capture and retired retention host consumer landed:** registered
      driver, exact whole-set approved checkout identities, shared canonical
      checkout pin/descriptor checks, replay-first read-only planning, durable
      Prepared before capture, inspect-only resume and exact abandon. Real
      independent GitSourceFence held through capture publication and retired
      retention settlement; content OID alone is not authority. Retired refs
      are conditionally released, including proven absence on recovery; no
      backing GC or new ledger. Grouped Host lifecycle uses the actual host,
      covers incomplete approval, failed capture commit/restart, wrong location,
      exact recovery/replay, separate abandon and failed retirement commit with
      already-absent refs. Host **16/16**, Git **32/32**, strict affected Clippy,
      workspace all-target/all-feature check and scoped fmt/diff passed. No schema
      change, source admission remains held.
      **v59 Vault references + actual broker consumer landed:** final staged typed
      VaultProvider leaf, named Agent grants, exact provider projection/entry/scope,
      actor stable identity/access generation and original Store scope. Manage plus
      independent live provider attach authority and Agent CAS; one rev advance,
      idempotent no-op and null cleanup even closed. Bounded redacted metadata,
      no raw secret/target/key locator, no ACL/history/Sandbox inheritance. Concrete
      registered SigningVaultProvider uses existing encrypted SecretStore under its
      provider-owned root. Real live provider guard and Store writer transaction
      fence bounded domain-separated HMAC; no secret-read/model/Process route.
      Rotation/revoke/restart cannot silently reactivate old grant or fanout Agent
      writes. Grouped real migration/broker regression covers independent attach,
      actor/generation/rotation/restart, non-inheritance and held/closed boundaries.
      Final focused Vault **1/1**, checkpoint **4/4**, construction **1/1**,
      Sandbox **4/4**, Host **16/16**, strict affected all-target/all-feature
      Clippy, workspace check and scoped fmt/diff passed. Broad Store lib **235/244** before
      four obsolete v58 assertion corrections (all four passed on rerun); five
      unchanged legacy Event/ACL/remote fixtures still fail, not claimed green.
      See CURRENT_HANDOFF for exact failures and limits; no unrelated repair.
      **Fenced Process Vault proof projection landed:** opt-in Agent-neutral one-shot
      SpawnControl fence at the original OS spawn/attachment, final cancellation and
      deadline check, exact factual no-spawn/uncertainty and driver pins retained.
      Original source claim/ToolStarted, complete lease pin, Sandbox/tool/writer
      authority and current VaultGrant revalidated under actual provider and Store
      fences. Concrete SigningVaultProvider Env projection uses fixed
      AW_VAULT_SIGNING_PROOF, domain-separated exact-effect proof only; no key,
      arbitrary targets, reserved-name overwrites, alternate Process or ledger.
      Real grouped source Process regression covers stale rotation, collision,
      successful proof-bearing child and original settlement. Shared Process
      regression covers cancellation inside fence. Process **7/7**, adapter
      Process **27/27**, Vault **1/1**, Sandbox **4/4**, Host **16/16**, strict
      affected Clippy, workspace all-target/all-feature check and scoped fmt/diff
      passed. No schema or held-admission change; relying-service freshness,
      Windows runtime and production containment remain separate.
      **Interrupted source custody recovery landed:** one original release owner
      accepts exact settled Interrupted Turn when ToolFinished is missing; numeric
      ToolFinished release encoding remains compatible. No synthesized terminal,
      inferred physical result or Run-hazard acknowledgement. Independent positive
      quiescence/no-start proof still required; Unknown retains claims. Exclusive
      Store reopen permits only held unresolved Runs with original source custody
      for their exact Agent/Sandbox/scope; direct/staged paths remain quiescent-only.
      Grouped real Process regression covers missing terminal, original owner reopen,
      missing driver, Unknown, release and degraded-reopen replay with unchanged
      journal/history/hazard. Sandbox **4/4**, checkpoint **4/4**, source barrier
      **1/1**, Host **16/16**, strict affected Clippy, workspace all-target/all-feature
      check and scoped fmt/diff passed. No schema or held-admission change.
      **Worker-owned native quiescence landed:** existing non-cloneable source
      barrier owns one cheap Store reference, lease uses the same owner, and
      Prepared admission can transfer the actual capability/authority/lease to
      its worker. Native blocking executor commits quiescence or Unknown before
      releasing live authority/returning, even if async awaiter disappeared.
      No new ledger, lease owner or schema. Existing grouped native regression
      pauses real staged write, drops awaiter, checks active exclusion/withdrawal,
      completes worker, reopens original interrupted Run and reuses recorded proof
      without inspection. Normal missed-hook recovery and Git exclusions preserved.
      Source barrier **1/1**, construction **1/1**, checkpoint **4/4**, Sandbox
      **4/4**, Host **16/16**, strict affected Clippy, workspace check and scoped
      fmt/diff passed. Actual process loss/failed proof commit remain unresolved; no arbitrary
      Process containment, artifact GC or whole-Run hazard acknowledgement.
      **Worker-owned finite Process quiescence landed:** ordinary source launch
      shares the Vault final exact-intent/grant/lease/tool authority fence, so
      revoke/regrant after admission cannot follow the queued launch. Original
      launch boundary + lease transfer by value to one finite PipeProcess owner;
      dropped result awaiter cancels only that execution, not the parent Turn.
      Wait/stop/reap and driver-proven physical settlement continue independently.
      Factual receipt and deferred proof result remain distinct; refusal/panic
      preserves Unknown, no synthesized ToolFinished. Existing grouped regression
      covers post-claim revocation, definite no-start, factual terminal with proof
      refusal, dropped live Process awaiter and original interrupted Turn recovery
      from worker-recorded proof. Sandbox **4/4**, Vault **1/1**, Host **16/16**,
      strict affected Clippy, workspace check and scoped fmt/diff passed.
      No new persistence, Process owner or admission.
      Production containment and interactive/Vault automatic settlement remain open.
      **Marked Git private-index scratch reconciliation landed:** original Prepared
      operation, shared capture/restore private-index primitive, synced bounded
      sibling ownership marker before index writes; exact protected parent/directory
      identity. Successful execution requires explicit known cleanup. Failed subprocess
      preserves scratch for original abandonment; no recursive Drop deletion. Read-only
      inspection/revalidation require absence. Authorized recovery removes only known
      regular index/lock files and exact directory before marker retirement. Same-mode
      replacement, unexpected entries, unmarked/malformed evidence or surviving writers
      remain unresolved. Grouped real Git tests inject failure after index write and
      checkout, preserve original checkout/index and settle exact scratch. No schema,
      descriptor or dependency change. Final Git repository **32/32**, Git library/doc
      tests, Host **16/16**, strict affected Clippy, workspace check and scoped fmt/diff
      passed. Independent physical namespace authority required; legacy/pre-marker
      gaps and partial checkout cleanup still open at that checkpoint.
      **Exact-subset unpublished restore abandonment landed:** shared bounded physical
      tree verification, exact base index/registration, absent unresolved index lock;
      expected directories/leaves only, empty unchanged gitlinks, no followed links or
      ignored/empty foreign content. Missing leaves allowed only for original unpublished
      private candidate cleanup; raw partial blob equality, complete Git normalization
      preserved. Published retirement/publication still require full tree. Original
      scratch and worktree release owners reused. Real grouped regression exercises
      partial Git checkout, changed/foreign refusal, exact abandonment/replay, and
      published missing-leaf refusal. Final Git repository **32/32**, Git library/doc
      tests, Host **16/16**, strict affected Clippy, workspace check and scoped fmt/diff
      passed. No new descriptor, schema or dependency. Host namespace protection
      remains required; ambiguous/truncated partial content and uncertain registration
      remain Unknown.
      **Verified metadata-only final detach landed:** existing source mutation owner
      accepts final-null only with exact sole binding, unused isolated Sandbox, CAS,
      Project writer, complete old source exclusion and legacy quiescence. Live verifier
      guard spans original transaction; no extra receipt. Concrete registered Git host
      verifies independently approved canonical private empty unchanged cwd/root,
      disjoint from the exact old checkout and administration/backing by path/identity.
      No physical deletion, layout change, Agent rebind or admission. Normal unverified
      final-null still refuses; current-rev empty no-op skips verification, reattachment
      gets fresh binding revision. Grouped real Store/Host tests cover existing Agent,
      shared layout, active claim, stale rev, wrong pin, nonempty root and exact detach/
      reattach preserving original Git state. Sandbox **4/4**, Git repository **32/32**,
      Git library/doc tests, Host **16/16**, strict affected Clippy, workspace check
      and scoped fmt/diff passed. Physical alias/writer/mount exclusion is
      independently host-owned; effectful final removal still pending. Frozen lower
      mount convergence remains untouched.
      **Named multi-source native realization landed:** one live approval/guard and
      canonical bounded root set with per-root artifact owner, original whole-root
      single-source encoding retained. Disjoint direct named children, no parent
      capability; exact physical pins and current source grants checked by original
      driver/route. Git resolver verifies each checkout and excludes administration
      across the selected roots. Reads narrow to RO; mutation requires writable
      source and preserves RO ceilings. Original journal effect claims every exposed
      root. Grouped native regression covers mixed RO/RW, unapproved sibling/parent,
      Git exclusions, per-root barriers, worker ownership and interrupted recovery;
      non-Git native variant exercises same primitives. Unreleased host API unified
      around the set. Final non-Git native **1/1**, Host **16/16**, strict Host
      Clippy for both feature variants, workspace check and scoped fmt/diff passed.
      No schema/new executor/admission or lower mount changes. General Process
      containment and independent host provisioning still pending.
      **Durable native artifact custody/recovery landed:** same adapter FileStore and
      cache, persistent source-owner discriminator prevents ambient cleanup of that
      namespace on reopen. Explicit durable provisioning/recovery-only open, no
      source-file cleanup during opening or silent volatile fallback. Native worker
      keeps unresolved writable artifact custody Unknown even with factual successful
      ToolOutput. Existing Git native resolver composes original journal recovery,
      exact registered driver/intent/set, independent permanent quiescence and original
      durable namespace authority, shared physical pin/admin exclusions and existing
      exact artifact reconciler. No new operation ledger, Run acknowledgement or
      execution admission. Missing namespace/RO records/protected administration
      refuse; writable records must retire before release. Adapter real durable
      reopen plus grouped native fixture simulate private Stage loss under original
      claim, preserve successful terminal/unowned files, recover/replay and retain
      detached-worker tests using actual native mutation lock. Host must independently
      establish exact original state and physical exclusion; not automatic recovery
      or authority from empty registry. Unsupported private-file platforms deny.
      Artifact owner **8/8**, non-Git native **1/1**, Host **16/16**, strict affected
      Clippy (including Host source-effects-only), workspace and scoped fmt/diff
      passed. Adapter broad **254/255**; unchanged `skipped_node_read_does_not_wait_for_sibling`
      acknowledgement assertion fails isolated rerun too; parent not rerun, no
      full adapter green or proven pre-existing failure claim at that checkpoint.
      **Exact Store-backed native approval provisioning landed:** trusted read of
      exact named bindings from original owner, Project writer + actor Submit + open
      canonical Agent/Sandbox + rev + registered schemas; independent host must
      authorize metadata and exact physical location/revision/modes. Git resolver
      checks whole selection before durable artifact provisioning, pins through live
      approval creation, verifies actual roots and exact current Store observation.
      Existing grant publication CAS remains separate and revalidates the actual
      source/actor pins. No raw public metadata, implicit grant, new persistence or
      admission. Original generic approval spec reused; no separate policy registry.
      Existing Store/Host regressions cover wrong manager, stale/duplicate selection,
      wrong physical pin, no state on refusal, actual two-source grant and recovery.
      Previous Job ACK failure was an obsolete suffix assertion; corrected to verify
      ACK and canonical provenance together, with no runtime change. Final adapter
      **255/255**, Sandbox **4/4**, non-Git native **1/1**, Host **16/16**, strict
      affected Clippy (both Host feature variants), workspace check and scoped
      fmt/diff passed. Earlier Store-wide legacy failures not rerun.
      **Shared finite Vault Process settlement landed:** ordinary/Vault interactive
      start and finite run share one statically selected private spawn projection
      and the existing finite worker. `run_source_process_with_vault` retains
      original lease through wait/stop/reap and physical proof even on awaiter loss;
      factual result remains separate from deferred quiescence. Grouped real
      Process regression exercises stale Vault/collision no-spawn, interactive
      proof success, actual finite proof-bearing child, provider withdrawal,
      dropped awaiter/local cancellation and original interrupted recovery.
      No extra Process/Job/receipt owner, dependency or schema. Independent
      quiescence/containment required, no retroactive proof erasure. Interactive
      settlement remains explicit. Standalone effectful Sandbox construction
      needs Project-owned receipt scope, not synthetic Agent audit origin.
      Final Host **16/16**, strict Host Clippy (both feature variants), workspace
      check and scoped fmt/diff passed. Unchanged Store/adapter suites not repeated.
      **Standalone Project-scoped versioned Sandbox construction landed:** v60 widens
      the existing immutable audit/receipt origin (Session XOR Project) with legacy
      seq/data and indexes preserved. No synthetic Agent, Session or new ledger.
      Exact Project writer/creator/request/fingerprint/candidate/layout and independently
      retained baseline versions plus original Restore descriptors are held by the
      common Prepared/source barrier. Existing inspection validation, fenced publication,
      replay, Unknown recovery and Rejected cleanup reused. Final transaction publishes
      only fresh Sandbox + bindings + Applied receipt; same Git driver materialization
      and physical fences as checkpoint restore. Original standalone Applied provenance
      supports closed retirement. Real grouped Host lifecycle tests failed publication,
      missing driver, restart/resume, exact replay, retirement, no fabricated Agent/
      Session and no-start abandonment. Existing receipt regression preserves legacy facts.
      Broad Store **239/244**, exact same five previously recorded legacy failures.
      Final Host **16/16**, strict Store/Host all-target/all-feature Clippy,
      workspace check and scoped fmt/diff passed. Fresh retained versions only; mutable parent derive, unversioned baseline effects,
      effectful structural mutation and public RPC remained open at that checkpoint.
      **Same-Project required-source Sandbox derivation landed:** same Project receipt,
      barrier, inspection/publication and exact cleanup; original versioned required
      parent bindings and rev, current writer/quiescence, fresh isolated destination,
      exact parent fingerprint and lineage. One `Derive` descriptor, Git recovery
      schema 4 (schemas 1–3 unchanged): original capture + destination fixed before
      effects, reuse deterministic retained snapshot and original RestorePlan/outer
      lock identity, no new planner on inspection. No Agent/Session/public checkpoint
      or extra ledger. Release child before private retention; missing retention
      requires original target and marked registration absent. Parent physical
      retirement and binding mutations blocked by retained children even after
      logical close; derived binding edits held pending effectful structural custody.
      Real grouped Git capture-only failure and Host dirty linked-parent derive,
      partial-set abandonment, failed publication/reopen/resume/replay, exact child
      and parent retirement; no parent HEAD/index rewrite. Baseline encoding retained.
      First realization nonempty all-required same-SourceRef Git; ephemeral/source-free
      parents/new backing identities need explicit policy. Independent physical authority
      remains mandatory. Schema v60 unchanged. Validation: core 1/1, Git 33/33,
      construction 1/1, Sandbox 4/4, Checkpoint 4/4, Host 16/16; strict Clippy,
      workspace all-target/all-feature check, scoped fmt/diff passed. Earlier
      broad Store 239/244 was not rerun.
      **Exact managed-source structural removal landed:** one original Applied
      restore/derive descriptor + reserved exact Sandbox CAS release claim in the
      existing complete-set source coordinator. No fresh materialization plan,
      parallel receipt ledger or schema. Independent read-only preflight, same
      writer/revision/layout/binding/dependency checks at claim/commit; old rows
      and hazard retained on uncertainty. Shared sources.changed mutation CAS
      publishes the factual release; stable original-descriptor event ID proves
      which original descriptors may be omitted during later closed retirement.
      Managed metadata edits cannot discard original custody. Concrete Git
      removal limited to unused private named-child layouts, cwd=root, independent
      complete physical fence. Only selected original worktree/derived retention
      released; sibling identity retained without requiring unchanged content.
      Final removal keeps original empty directory. Grouped Host lifecycle covers
      failed publication/restart, wrong claim refusal, independently edited sibling,
      exact subset retirement and final-source removal. Attachment/replacement and
      other removal cases still open. Final construction 1/1, Sandbox 4/4,
      Checkpoint 4/4, source barrier 1/1, Host 16/16; strict affected Clippy,
      workspace all-target/all-feature check and scoped fmt/diff passed.
      Earlier broad Store 239/244 not rerun. Schema v60 unchanged.
      **Versioned managed-source attachment landed:** original Project-scoped
      Prepared receipt with private attachment candidate, exact old Sandbox
      CAS/writer/layout/bindings and incoming retained anchor; one Restore
      descriptor + complete old/incoming mutation claim before external effect.
      Resume inspects and abandon reconciles the exact original candidate.
      Atomic source.changed publication + Applied receipt + claim settlement;
      new binding rev equals next Sandbox rev. Exact per-binding materialization
      provenance via original construction or attachment changed fact + existing
      Prepared index. Reattach requires proven prior release; heterogeneous
      release/retirement uses actual original descriptor per binding. Existing
      homogeneous view remains compatible. Shared managed observation and
      mutation CAS; no schema, driver operation or parallel ledger. Concrete
      Git path: nonempty already-managed unused named-child layout, cwd=root,
      fresh independently authorized incoming retained version and full-set
      physical fence. Grouped Host lifecycle covers abandoned candidate,
      failed publication/restart, missing driver, exact replay, dirty sibling,
      reattached name/new rev and mixed-origin retirement. Replacement,
      empty-layout attachment and bound-Agent mutation remain held. Final
      construction 1/1, Sandbox 4/4, Checkpoint 4/4, source barrier 1/1,
      Host 16/16; strict affected Clippy, workspace all-target/all-feature
      check and scoped fmt/diff passed. Earlier broad Store 239/244 not rerun.
      Schema v60 unchanged.
      **Atomic versioned managed-source replacement landed:** same attachment
      Prepared owner (explicit replace selection, old attach encoding preserved),
      original old bindings + exact incoming Restore descriptor, complete old/
      incoming backing identity claim at resulting named-slot limit. Reuse
      original release and materialization; single binding CAS, old-release
      identity + incoming provenance in same changed fact, Applied and barrier
      settlement. Git permits occupied destination only when exact old checkout
      releasable; independently authorized complete physical fence covers both
      origins. Reject old edits and incoming dependence on released derive
      retention. Publication proves exact new checkout and old registration/
      retention gone. Inspect-only resume; untouched abandon only; explicit
      post-release gap continuation requires positive absence of surviving new
      effects and reconciles original release before original restore. Unknown
      partial incoming remains held. Real grouped Host lifecycle covers old
      dirty refusal, untouched abandon, third backing at two-name limit,
      gap/unsafe-abandon refusal, continuation, failed publication/restart,
      exact replay, preserved sibling, derive retention release, mixed-origin
      retirement and same-common replacement/final removal. Schema unchanged;
      first realization unused private named layout, cwd=root. Empty-layout
      attachment, partial replacement recovery and bound-Agent cases remain.
      Final Git 33/33, construction 1/1, Sandbox 4/4, Checkpoint 4/4, source
      barrier 1/1, Host 16/16; strict affected Clippy, workspace all-target/
      all-feature check and scoped fmt/diff passed. Earlier broad Store
      239/244 not rerun.
      **First-source attachment landed:** same Project Prepared attachment and
      original Restore descriptor, with exact root/cwd layout scopes in the
      existing source claim when the old set is empty. No new schema/ledger;
      scopes do not consume named-source slots. Reserve before effects, block
      competing backing selection, Sandbox create/close, metadata changes and
      ambient Agent binding/execution. Empty preflight refuses retained Agent
      or Session aliases at either exact path; after publication legacy
      ambient alias admission remains denied. Independent physical fence
      still required for alias/ancestry/mount/cross-Store exclusion. Recover
      original layout/source hazard together; settle on Applied or proven
      abandonment. Per-binding provenance permits no initial construction
      receipt, while legacy rev-1 without original descriptor remains held.
      Managed attachment facts prevent metadata-only custody loss after
      final release. Grouped Host lifecycle covers empty/private layout,
      competing first attachment, abandonment, failed publication/restart/
      missing driver, exact replay, replacement/removal, reattachment and
      closed retirement. Bound-Agent and partial replacement cases remain.
      Stronger ambient alias gate updated the existing checkpoint regression
      and two Host source-effect fixture publication orders, not runtime bypasses.
      Broad Store 231/244 initial; corrected alias 1/1 and stable-executable
      coordination 24/24 resolved one old expectation and seven spawn ENOENTs
      from overlapping rebuild; five known legacy failures remain (239/244
      combined). Host 14/16 initial + corrected fixture retest 2/2. Strict
      affected Clippy, workspace all-target/all-feature and scoped fmt/diff passed.
      **Exact partial replacement recovery landed:** explicit continuation uses
      original Prepared + live complete-set fence, verifies incoming registration
      and old release (shared publication proof), retains a completed candidate
      or reconciles exact unpublished partial effects with existing restore
      cleanup. Re-execute original descriptor only after positive target and
      registration absence. Foreign/ambiguous/modified effects stay held;
      normal resume remains inspect-only. No new schema, operation or state
      machine. Existing grouped real Host lifecycle covers partial checkout,
      foreign entry refusal/preservation, recovery, failed publication,
      completed candidate retention and restart inspection. Host 16/16,
      Git 33/33, strict affected Clippy, workspace all-target/all-feature
      check and scoped fmt/diff passed. Broad Store not rerun.
      **Enforced minimum Process containment landed:** one reusable
      aw-process ContainmentRequirement and spawn_with_containment. Strict
      closed descendants refuses Direct Unix before fence/lane/OS spawn;
      existing Windows suspended Job is the current closed backend, runtime
      qualification still deferred. No weaker fallback or terminal evidence
      changes. PreparedPipeLaunch preserves requirement through custody
      and both adapter launch routes. Independent SourceToolAuthority minimum
      combines monotonically at shared finite/interactive/Vault handoff;
      unsupported becomes original factual NotStarted and source settlement.
      Existing weak path still needs independent quiescence. Runtime/adapter
      regression and grouped Host journaled refusal; no lower mount changes,
      new backend, schema, dependency or Process owner. Production physical
      authority/provider configuration and source-aware dispatch remain held.
      Process 8/8, adapter 258/258, Host 16/16, source-effects-only Host 2/2;
      strict affected Clippy, workspace all-target/all-feature and scoped
      fmt/diff passed. Broad Store not rerun.
      **Trusted local shell containment landed:** configured host-native shell
      minimum (default BestAvailable) feeds the same PreparedPipeLaunch for
      direct/finite/Graph dispatch, with typed Job launch failure and factual
      retained diagnostics. Strict minimum enters sealed runtime identity;
      legacy identities stay exact. No Unix strict fallback, Process terminal
      invention, model selector, new execution owner or source-admission
      promotion. Grouped real no-spawn regression 1/1, adapter 259/259,
      original source Process host 2/2, strict adapter Clippy, full/minimal
      CLI all-target checks and scoped fmt/diff passed on L5's installed
      Rust 1.95.0 (pinned Nix shell unavailable offline; minimal two existing
      warnings). Shared checkout includes concurrent dependency work; exact
      owned tree only for signing. Windows/Bubblewrap and broad Store/workspace
      runtime not requalified. Original journal owners still occupied.
      **Production Git SourceDriver owner-open registration landed:** existing
      typed leaf installed before startup compatibility on eager/lazy main,
      OAuth, scheduled and realm-checked team owners. Trusted executable
      selection only; missing driver degrades, invalid explicit executable
      refuses before Store open. Typed installed handle resolution reuses the
      original leaf. No source probe/grant/activation, new registry or schema.
      Real Git/SQLite restart, registry and Store migration regressions **1/1**
      each; strict AgentCore/Store Clippy, full/durable-only/minimal product
      checks and scoped fmt/diff passed (L5 Rust 1.95.0; pinned Nix shell not
      qualified, existing durable/minimal dead-code warnings). Resource CLI
      owner remains occupied, so its separate open paths still need composition.
      Original source-bearing admission stays held; no automatic recovery or
      physical authority from the installed definition.
      **Persistent signing Vault provisioning landed:** explicit trusted
      existing private config/key backend activation, no initialization or
      secret copies. Reuses exact provider policy/registry/grants, broker and
      Process projection. Configured keys remain with configuration owner;
      live revoke does not delete them. Host must withdraw live authority
      before editing persistent config. Fresh authority on explicit restart,
      old grants stale, key-ref substitution denied at attach/use. No implicit
      product startup/CLI grant, physical isolation or new schema. Signing
      2/2, SecretStore 6/6, original source Process host 2/2, strict Store/Host
      Clippy, full product check and scoped fmt/diff passed (L5 Rust 1.95.0;
      pinned Nix and platform-native qualification not rerun). Journal and
      resource-CLI owners remain occupied. Source-bearing admission held.
      **Exact SourceDriver ownership and artifact-state preflight landed:**
      runtime handles pin their live registry owner without changing durable
      schema compatibility. Complete verified Git source/admin set checked
      before provision/reopen of artifact namespaces; duplicate physical
      checkout identities denied, existing recovery custody and verified repo
      pins reused. Actual mount/ancestor-alias and external-writer exclusion
      remains the independent host's responsibility; no source admission
      promotion. Registry 1/1, private artifacts 8/8, source Process/native
      route 2/2, grouped Git checkpoint/restore/construction 1/1, product
      restart 1/1, strict affected core/adapter/Host Clippy, full product
      check, scoped fmt/diff passed (L5 Rust 1.95.0; pinned Nix and native
      platform qualification not rerun). Journal and resource CLI occupied.
      **Trusted native-shell startup minimum landed:** explicit host-only
      `AW_LOCAL_SHELL_CONTAINMENT` selects the existing typed minimum before
      Agent setup or scheduled claims; full/minimal/stateless and web-owner
      composition preserve it through existing tool options. Default unchanged,
      invalid fails startup, strict unsupported Unix launches refused by the
      original shared Process owner. No global containment, model selector,
      grant, external route or schema change. Full/stateless config 1/1 each,
      original direct/finite/Graph regression 1/1, full/minimal all-target
      checks, strict full-product Clippy, full binary build + metadata-only
      startup smoke, scoped fmt/diff passed (L5 Rust 1.95.0; pinned Nix and
      platform-native qualification not rerun). Source admission still held.
      **Source-aware single-link native capability landed:** opt-in Unix
      link-count policy in original descriptor-rooted content, metadata,
      staged publication and bounded lifecycle engine; ordinary capability
      behavior unchanged. Actual source approval/layout and recovery consume
      it; aliases to unapproved/protected Git files denied. Independent host
      exclusion of concurrent external writers/mount aliases remains required;
      Windows strict constructor refuses unsupported mode. Unix filesystem
      42/42, Git source Process/native 2/2, non-Git native 1/1, strict affected
      Clippy, full product check and scoped fmt/diff passed (L5 Rust 1.95.0;
      pinned Nix and native cross-platform qualification not rerun). No schema,
      admission or frozen physical Sandbox change.
      **Configured Git native source authority landed:** explicit owner-private
      `git-native.json` host selection, exact Store generation/manager/Agent/
      Sandbox and named physical roots, original typed Git driver and approval
      owner, complete layout/administration/host state checks. Fresh live
      authority per activation; separate grant CAS; no implicit discovery,
      grant, automatic reload or Agent admission. The independent host must
      still protect physical roots/state and revoke before config changes.
      Configured real native regression 1/1, Git Process/native 2/2, non-Git
      native 1/1, strict Host Clippy, full and durable-only checks and scoped
      fmt/diff passed (L5 Rust 1.95.0; pinned Nix/native cross-platform gates
      not rerun; existing durable dead-code warning). No schema change.
      **Protected source metadata and checkpoint reads landed:** existing
      Sandbox read port projects actual redacted bindings and supports
      `sandbox_sources_list`; optional checkpoint read port uses the same
      authenticated current-Project state owner and original Store view,
      immutable history, source summaries and cursor. Raw paths, source/
      anchor/provider identities withheld; no driver effects or mutations,
      independent protected disclosure remains held. Bounded response and
      capability negotiation. Real Store-backed port 1/1, headless protocol
      8/8, full/minimal checks, strict full-product Clippy, scoped fmt/diff
      passed (L5 Rust 1.95.0; pinned Nix/platform gates not rerun). No schema
      or source-bearing admission change.
      **Replay-safe history checkpoint construction landed:** explicit local
      Actor-owner stdio `--agent-checkpoint-create` capability, original Store
      history/empty-Auto publication and caller-scoped receipt. Literal ref
      fingerprint/replay precedes current Agent resolution, current view and
      Project checks, no retarget after rebind or retirement. Ordinary RPC
      request-ID gate before constructor; default off; required/selected source
      capture and restore/delete RPC remain held. No new schema or authority.
      Original checkpoint owner 1/1, grouped Store-backed port 1/1, headless
      8/8, full/minimal checks, strict Store/full-product Clippy, binary build
      and opt-in smoke, scoped fmt/diff passed (L5 Rust 1.95.0; pinned Nix and
      native platform gates not rerun).
      **Replay-safe empty-baseline checkpoint restore landed:** explicit
      local Actor-owner `--agent-checkpoint-restore-root` host-selected
      existing canonical private empty layout, task-less history-only/empty
      Auto restore through original constructor and receipt, same Project and
      current disclosure. Replay before physical layout probe; ordinary RPC
      ID gate, no caller path or implicit materialization/activation. Host
      protection of all other physical layouts and external writers remains
      required; known exact occupied roots denied by original Store. Captured
      source/task-bearing restore and retirement RPC remain held. Headless
      8/8, Store-backed port 1/1, original restore owner 1/1, strict Host/full
      Clippy, durable/minimal checks, full binary build + opt-in smoke and
      scoped fmt/diff passed (L5 Rust 1.95.0; pinned Nix/platform qualification
      not rerun). No schema/admission/frozen Sandbox change.
      **Replay-safe logical checkpoint retirement landed:** explicit local
      Actor-owner stdio `--agent-checkpoint-delete`, default off, `id` only,
      ordinary RPC gate; current Project/Manage in the original retirement
      transaction, unresolved restore refusal and unchanged history/Agent
      rev. Existing indexed immutable commit-log identity retains caller +
      request semantics, including new idempotent acknowledgements on
      retired rows. Exact replay appends nothing; mismatch denied, current
      disclosure loss returns opaque `prior_invocation`. No new ledger,
      schema, physical effect or release authority. Original retained anchors
      and independent cleanup owner unchanged. Checkpoint owner 4/4, headless
      8/8, Store-backed port 1/1, strict Store/CLI all-target/all-feature Clippy,
      durable/minimal checks, full binary build/opt-in smoke and scoped fmt/diff
      passed (L5 Rust 1.95.0; pinned Nix/platform qualification not rerun).
      **Configured signing Vault activation + binding RPCs landed:** explicit
      local Actor-owner `--agent-signing-vault-root`, original tool-free
      durable binding and typed provider registry/handle. No implicit grant;
      host protects the provider root independently. Redacted current-Agent
      list and exact typed set/null removal require current Manage; fresh
      attach retains live configured provider authority through the original
      Store grant commit. Indexed immutable replay fact covers literal
      selector, full request semantics and original resulting revision;
      mismatch denied, lost disclosure opaque, replay never regrants. No
      new schema/ledger or broker/Process admission. Corrected tools-off
      local startup's unintended model Event registration to permit the
      existing Actor-owner guard. Signing Vault owner 2/2,
      headless 8/8, source-Process 2/2, actual configured Host/Actor/stdio
      1/1; strict Store/Host/CLI Clippy, durable/minimal checks, binary build,
      actual flag/Actor-owner smoke and scoped fmt/diff passed (L5 Rust
      1.95.0; pinned Nix/platform qualification not rerun).
      **Offline Git checkpoint retention reconciliation landed:** the original
      retired-source owner authorizes read-only outside SQLite before the
      cleanup claim, then atomically rechecks exact anchors/current authority.
      Denied preflight creates no new Unknown custody; actual failure retains
      original set and hazard. Original Git host uses pinned checked Repository
      objects and exact conditional retention release; lazy registered-driver
      lookup skips settled replay. Explicit workspace CLI `checkpoint-retention`
      accepts only a private, exact Store/manager/checkpoint approval file;
      live advisory approval lease, ordinary private checkout roots and
      independent host exclusion required. No Agent activation, deletion of
      live checkpoints/worktrees, GC, general containment or new schema/ledger.
      Store checkpoint 4/4, real Git 33/33, Host lifecycle 1/1, offline
      reconciliation 1/1; strict Store/Git/Host/CLI Clippy, durable/minimal
      checks, full binary build and required-approval CLI smoke passed.
      See CURRENT_HANDOFF for validation corrections and remaining
      platform/inventory qualification.
      **Configured offline Git checkpoint capture/recovery landed:** the existing
      configured native approval acquires a separate exact host-operation
      fence after Store source selection, before physical probes. Explicit
      offline `checkpoint-capture` uses original capture Prepared/inspect/
      publication owners with the live approval guard, advisory config lease
      and private ordinary checkout pins. Manager/actor/current OS principal
      and complete named selection must match; no SandboxGrant or activation.
      Exact Applied replay before config/driver lookup; explicit recover
      matches original semantic fingerprint before receipt/barrier reclamation,
      never recaptures an unresolved invocation. Shared offline Git maintenance
      helpers, no new schema/ledger/config format. Independent host physical
      exclusion remains mandatory. Store checkpoint 4/4, Host lifecycle 1/1,
      native source Process 2/2, grouped offline capture/recovery/retention
      1/1; strict Store/Host/CLI Clippy, durable/minimal checks, full binary,
      actual command help/required-argument smoke and scoped fmt/diff passed.
      See CURRENT_HANDOFF for remaining platform qualification.
      **Offline captured Git restore/recovery landed:** exact independent
      private Store/manager/checkpoint/layout/backing approval and held file
      lease, private named destination, taskless same-Project/private history,
      original Prepared/inspect/publication owners; restored Agent remains held,
      no inherited grants or credentials. Replay before config/Git probes;
      exact recovery checks original request fingerprint and layout digest,
      excludes baseline substitution before original receipt reclamation;
      hold fence through failed inspection settlement too. Shared offline Git
      approval loader/Store scope and checkout pins. No new durable schema,
      recovery descriptor or ledger. External exclusion remains host-owned.
      Grouped offline lifecycle 1/1, Store checkpoint 4/4, Host
      checkpoint lifecycle 1/1; strict Store/Host/CLI Clippy, durable/minimal
      checks, full CLI build, actual command/required-argument smoke and
      scoped fmt/diff passed. See CURRENT_HANDOFF for limitations.
      **Offline original capture/restore abandonment landed:** explicit mutually
      exclusive recover/abandon modes on the original commands, same private
      approvals and exact request namespace. Original semantic fingerprint,
      plus captured restore layout digest, checked before original custody
      reclamation; published candidates refused and Rejected replay skips
      config/driver/physical selection. Existing exact Git release and
      all-source barrier; guards survive Unknown settlement after cleanup or
      final settlement failure. Modified/ambiguous effects remain held. No new
      schema/ledger/config format. Continuous host exclusion mandatory.
      Grouped offline lifecycle 1/1, Store checkpoint 4/4, Host lifecycle 1/1;
      strict Store/Host/CLI Clippy, durable/minimal checks, full CLI build,
      actual mode-conflict smoke and scoped fmt/diff passed.
      **Exact closed Git Sandbox retention reconciliation landed:** explicit
      offline private named-child layout approval pins closed revision and
      complete retained original Applied descriptors. Fenced authorization
      before the original cleanup claim, exact whole-set/current authority
      recheck before effect, same Git release and original custody settlement.
      Refused preflight creates no new Unknown hazard; partial or uncertain
      release retains the closed reservation. Exact terminal replay verifies
      existing release fact/revision, skips driver/physical probes. Shared
      named-layout validation with restore; no new durable owner or schema.
      No automatic closure, shared object pruning, checkpoint release or
      execution authority. Independent host exclusion remains mandatory.
      Grouped offline lifecycle 1/1, Store checkpoint 4/4, Store Sandbox 4/4,
      Host lifecycle 1/1; strict Store/Host/CLI Clippy, durable/minimal
      checks, full CLI build, actual required-approval smoke and scoped
      fmt/diff passed. See CURRENT_HANDOFF for remaining limitations.
      **Production signing broker consumer landed:** separate explicit local
      stdio startup entry selection for one exact configured provider decision,
      current authenticated Actor/Agent and writer epoch. No implicit grant,
      generic Vault invoke or model-facing tool. The original live provider
      guard and immediate Store transaction revalidate current exact grant,
      admission, actor/access generation, Store scope and owning writer epoch
      at actual HMAC use. Shared SDK and host signing implementation; per-call
      reader on the original registry, no second owner. Strict bounded
      grant_rev/message RPC returns only derived tag, no client selectors or
      protected metadata. Revoke/rotation/restart require current authority;
      no durable replay ledger or Process admission change.
      Configured Host broker 1/1, Store Vault 2/2, headless 8/8, source Process
      2/2; strict affected all-feature Clippy, durable library/minimal checks,
      full CLI and startup dependency smoke passed. Expanded durable-only
      binary check blocked by existing non-workspace subagent field error;
      see CURRENT_HANDOFF for qualification and corrections.
      **Provider-authorized Vault entry metadata landed:** existing configured
      signing provider per-entry disclose_entry_ref defaults false; distinct
      from grant attach/use and binding metadata authority. Existing stdio
      list uses original Store Manage/bounded snapshot and actual provider
      read guard, current exact policy, stable manager and grant generation.
      Optional typed entry ref only when approved, default/stale/revoked/
      wrong manager stays redacted; no secret/backend/scope disclosure,
      new RPC/registry/schema or execution admission. Real L5 cgroup v2
      read-only/no effective capabilities; strict closed-descendant Process
      remains unsupported, original journal paths occupied.
      Store Vault 2/2, real Host/stdio lifecycle 1/1, strict Store/CLI Clippy,
      durable library/minimal checks, full CLI/help and scoped fmt/diff
      passed; see CURRENT_HANDOFF for held boundaries.
      **Protected source identity metadata landed:** explicit local stdio
      private approval file selects exact Store scope/actor/stable user/Project
      and named Sandbox binding revisions or immutable checkpoint anchor
      versions. Reread actual policy under held private lease per read;
      original current Project/Agent View + same snapshot/owner, exact
      typed identity only, default unselected/stale redacted. No retention,
      materialization, private descriptor or backing lookup; no new RPC,
      schema or execution grant. Shared bounded approval loader with
      previous Git maintenance. Unavailable driver/objects do not make
      authorized metadata into a materialization proof.
      Grouped offline lifecycle 1/1, actual stdio 2/2, Store checkpoint 4/4,
      Store Sandbox 4/4; strict affected Clippy, durable library/minimal
      checks, full CLI/startup dependency smoke and scoped fmt/diff passed.
      See CURRENT_HANDOFF for scope and remaining limitations.
      **Standalone Git Sandbox derive consumer landed:** explicit offline
      exact same-Project parent/request and independently approved current
      parent rev, complete required Git set, private named-child destination.
      Existing Prepared owner/claim/driver/held publication; exact original
      parent rev/layout checked before recovery reclaim. Recover inspects,
      abandon releases only original unpublished effects, terminal replay
      requires no driver/config; ambiguous/modified candidates stay held.
      No Agent, public checkpoint, grant, model tool, new schema or owner.
      Only ordinary private parent checkouts, independent host exclusion.
      Grouped offline lifecycle 1/1, Store Sandbox 4/4, Host lifecycle 1/1;
      strict affected Clippy, durable library/minimal checks, full CLI
      and required/mode-conflict smoke, scoped fmt/diff passed.
      **Standalone retained-version Git baseline consumer landed:** explicit
      offline exact Project/request and private complete selected required
      anchor set, independent original retention and materialization
      approval. Shared original Prepared constructor, exact baseline/
      parent and layout check before recovery claim, common Git inspector
      and held settlement; no blind retry, new retention/Agent/checkpoint/
      grant or schema. Shared lease-backed pinned named-layout guard for
      restore, derive, baseline and closed-Sandbox maintenance.
      Grouped offline lifecycle 1/1, Store Sandbox 4/4, Host lifecycle 1/1;
      strict affected Clippy, durable library/minimal checks, full CLI
      and required/mode-conflict smoke, scoped fmt/diff passed.
      **Unused-Sandbox Git attachment consumer landed:** exact private host
      approval for incoming retained anchor, original Sandbox CAS revision,
      whole named layout and original retained sibling provenance. Shared
      original Prepared owner and first-source layout claim, exact semantic
      fingerprint before inspection/abandonment, terminal replay under exact
      request without Git/physical layout. Actual approval held through
      failed inspection/cleanup Unknown as well as publication/Rejected.
      No replacement/removal, bound-Agent mutation, grant, schema or RPC.
      Grouped offline lifecycle 1/1, Store Sandbox 4/4, Host lifecycle 1/1;
      strict affected Clippy, durable library/minimal checks, full CLI
      and required/mode-conflict smoke, scoped fmt/diff passed.
      **Unused-Sandbox Git replacement consumer landed:** shared attachment
      approval/owner, explicit original old origin plus complete incoming/
      sibling layout and exact original anchor/CAS fingerprint. Separate
      continuation flag and default-deny host continuation decision;
      original exact request checked before recovery reclaim, inspect-only
      ordinary recovery, intact predecessor required for abandonment, actual
      driver-proven post-release continuation, no blind retry or new owner.
      Terminal replay under original semantic approval without Git/layout.
      Grouped offline lifecycle 1/1, Store Sandbox 4/4, Host lifecycle 1/1;
      strict affected Clippy, durable library/minimal checks, full CLI
      and required/mode-conflict smoke, scoped fmt/diff passed.
      **Unused-Sandbox exact Git source release consumer landed:** existing
      original Applied descriptor and full retained layout under separate
      named-removal approval, original CAS and release claim/reconciliation,
      final empty named parent preserved. Exact immutable release fact
      acknowledges original name/revision, not metadata deletion or
      replacement; replay needs no driver/layout, never touches later
      attachment. Original strict-CAS SDK retained, no new schema/ledger.
      Grouped offline lifecycle 1/1, Store Sandbox 4/4, Host lifecycle 1/1;
      strict affected Clippy, durable library/minimal checks, full CLI
      and required/unsupported-mode smoke, scoped fmt/diff passed.
      **Authenticated Git Sandbox source setter landed:** existing sealed
      stdio sandbox_sources_set, explicit exact local Actor-owner startup
      and private existing attachment/replacement or named-removal approval.
      Only ref/name/typed opaque SourceRef/policy/rev or explicit null;
      no path/version/mode/recovery selectors. Actual host verifies original
      owner, holds reread approval lease and independent layout exclusions,
      original Store/driver owners do all effects. Exact shared materialization
      RPC request namespace, explicit offline original-ID recovery only;
      release retains original CAS/factual replay. No new resource owner,
      schema, ledger or source-bearing execution.
      Grouped actual stdio 3/3, offline lifecycle 1/1, headless 8/8;
      strict CLI Clippy, durable library/minimal checks, full CLI and
      required/recovery-only flag smoke, scoped fmt/diff passed. See handoff
      for corrected fixture ownership and boxed approval variants.
      **Live native source Actor/Turn admission landed:** one owner-local
      exact source scope under actual independent live policy; explicit
      Manage/CAS open, original journal activation, original queue claim
      and Input prepare/accept/dispatch, exact original dispatch proof at
      Turn begin, current context/model/tool admission, original native
      effect guard and factual terminal settlement. Configured Git host
      builds original native Agent and scope; original HostAgentActivation
      runs it. Owner Input without participant evidence corroborated by
      immutable original dispatch/Run anchor and segment, no new ledger.
      Real Git-backed Actor test proves read/write, held/revoked pending
      queue, no ambient activation, fresh restart grant, original queued
      Turn settlement and close. Grouped Agent lifecycle 3/3, Sandbox
      4/4, Host native/Process 2/2; strict affected Clippy and durable/minimal
      all-target checks green. Broader Actor 44/46: legacy queue-revision
      and shared-session Agent permission failures at unchanged sites;
      parent not independently re-run, qualification unresolved (see handoff).
      **Actor qualification corrective checkpoint:** historical pre-native
      binary reproduces both legacy failures. Ordinary Pending queue
      publication advances exact Agent rev once, optional compatibility
      CAS in original transaction; no revision change on replay/refusal,
      no staged Send/construction double increment. Shared fixture
      grants explicit Agent ACL independently of Session participation.
      Own local disclosure seal no longer duplicates inherited history;
      use same actual inherited-base selector for projection/provenance/
      sealing, preserve original immutable grants and exact Turn lookup.
      Final Actor 46/46, History 4/4, Store queue 8/8, staged plan 1/1,
      checkpoint 4/4, Agent lifecycle 3/3, stable child 2/2; strict affected
      Clippy, durable/minimal targets, full all-feature executable and
      actual version smoke, scoped fmt/diff passed. Prior timeout resolved.
      Historical binary reproduction is not an exact parent rebuild.
      **Production native source-root stdio landed:** exact saved local
      Agent, existing private v1 Git approval directory, explicit grant
      CAS and separate held-open CAS, original current provider and
      native-only tool selection. Reuse the actual qualified source
      execution scope/SessionHandle/Actor owner and stdio transport;
      no ambient tool builder or duplicate Runtime, no additional
      resource mutations or automatic event/wake dispatch. Raw prompt
      capability and dispatch disabled at the original Actor transport
      gate. Real executable/private Git/SQLite/loopback provider test
      qualifies read/write and queued continuation across fresh
      approval/regrant at restart. Executable native root 1/1, headless 8/8, prior stdio 3/3,
      Agent lifecycle 3/3; strict CLI Clippy, durable/minimal all
      targets, full executable, actual version/help/required-flag
      smoke and scoped fmt/diff passed.
      **Live native source withdrawal landed:** permanent monotonic
      request closes new actual policy admission immediately, original
      read guards retained through factual effects; async revoke drains.
      Exact configured local stdio owner only, no selector, signals
      current cooperative cancellation via the original verified Actor
      Turn rather than dropping future. Live withdrawal, stop evidence,
      durable grant mutation and reconciliation remain distinct.
      Connection ID/budget gate now precedes concurrent reader effects.
      Actual executable regression covers active provider cancellation,
      duplicate/malformed refusal, pending next Input, original
      unverified attempt and unchanged durable grant/Git state.
      Executable native RPC 1/1, headless 8/8, Actor 46/46,
      Agent lifecycle 3/3, Host native/Process 2/2, prior stdio 3/3,
      Core journal 14/14; strict affected Clippy, durable/minimal
      targets, full executable/version and scoped fmt/diff passed.
      **Pre-tool restart/native artifact recovery landed:** exact
      direct original owner Input/Run without any tool intent can
      reopen exclusive Store and use existing interrupted Turn recovery;
      paid attempt remains unknown, no queue replay. Unclaimed tool
      intent still held. Driver/Sandbox-specific original recovery checks
      exact selection before recorded proof or release replay. Actual
      offline native-source-recover with private approval in original
      artifact root, exact complete named ordinary checkout custody,
      actual registered driver and original artifact records. Independent
      host permanent quiescence/exclusion required; wrong identity
      refuses, exact owned stage only cleaned, no history/hazard rewrite.
      Real executable crash and native artifact recovery regression.
      Actual executable recovery 1/1, Host native/Process 2/2,
      Sandbox 4/4, source barrier 1/1, Actor 46/46, Agent lifecycle
      3/3; strict affected Clippy, durable/minimal targets, full CLI
      version/help, scoped fmt/diff passed. No whole-Run clearance.
      **Whole-Run native reconciliation landed:** original terminal
      attached direct native Git Run, prior exclusive owner/Store scope,
      current exact Manager/Project/Session writer and original Input.
      Every ToolStarted must have its matching complete native claim,
      exact original versioned binding digest and positive release.
      Partial/unknown/unclaimed/unsupported intent refuses. Original
      Run hazard only + exact Input/queue disposition in one owner
      transaction; Inspected is not success/retry, already-settled
      Input supports missed queue ACK. Original payload unlink after
      terminal fact, exact replay idempotent. No source barrier release,
      provider/Turn rewrite, grant, or generic note-based acknowledgement.
      Actual offline native-turn-reconcile; real process crash after
      read/write, partial-proof refusal, per-effect cleanup, exact Run
      reconciliation and next pending Input only.
      Executable recovery 1/1, Agent lifecycle 3/3, Sandbox 4/4,
      Input admission 2/2, Store queue 8/8 and recovery 2/2, Host
      native/Process 2/2, Actor 46/46; strict affected Clippy,
      durable/minimal targets, full executable/version/help,
      scoped fmt/diff passed. Signed `a747e78`; independent locked/offline
      all-feature executable native_source_rpc rerun 1/1 (19.82s).
      **Original native no-start proof landed:** fixed claim-gated native
      route contract in exact registered binding, original source journal
      stamps optional ToolStarted route fact; reject caller-supplied proof.
      Never infer no-start from missing claim alone. Exact original
      marked intent with no contradictory custody/success can attach on
      owner restart and reconcile through the same whole-Run owner;
      actual claims still require original positive release. Unmarked and
      unsupported intents refuse. Report no-start count separately; no
      physical release fabrication, history rewrite or new grant. Real
      Actor task loss after intent acknowledgement before read/write
      worker, actual exclusive Store restart, immutable Turn and queue
      disposition, exact replay and fresh-granted later Input only.
      Agent lifecycle 3/3, executable recovery 1/1, Host native/Process
      2/2, core journal 14/14, router 3/3, SQLite/JSONL provenance 1/1 each;
      strict affected Clippy, durable/minimal checks, actual version/help
      and scoped fmt/diff passed.
      **Exact linked Git native recovery landed:** existing offline effect
      recovery accepts v2 independently approved private standard linked
      worktree backing; v1 ordinary layout unchanged. Canonical root,
      common/worktree admin and objects identity pins, bounded single-link
      mapping/backlink checks before Git discovery, disjoint private
      backing; original driver binding/source stamp still authoritative.
      Hold independent approval and original driver/capability pins
      through settlement, reopen only existing original artifact namespace,
      exact cleanup/release and terminal replay without old backing.
      Actual executable ordinary+linked grouped lifecycle, altered marker/
      wrong ID/substituted backing refusal, original artifact custody and
      both Git indexes preserved, whole-Run and next Input unchanged.
      Executable 1/1 (both layouts), Host native/Process 2/2, strict
      affected Clippy, durable/minimal all-target checks, version/help
      and scoped fmt/diff passed.
      **Exact Process receipt custody and independent recovery fence:**
      source lease binds to actual PipeProcess receipt or captured launch
      failure; no foreign terminal or failure-kind proof. Original
      driver-supplied RAII proof held through release/deferred quiescence,
      factual Process terminal remains independent. Trusted registered
      local Process recovery uses exact original effect/source/site/driver/
      Sandbox selector before any replay or inspection, no new owner or
      ledger. Refusal preserves Unknown, no broad Run clearance. Grouped
      real fixed-child regression covers wrong receipt, actual no-spawn,
      missing driver, proof refusal/held release, lost awaiter and replay.
      Host native/Process 2/2, adapter Process 29/29, aw-process 8/8,
      actual executable recovery 1/1, strict affected Clippy, durable/minimal
      checks, version/help and scoped fmt/diff passed.
      **Source-aware foreground Process Job dispatch:** registered
      physical driver + independent live source decision compose the original
      Agent, source scope and root-free one-node Job runtime. Fixed
      `ProcessSourceV1` route, original journal/source claim/fenced spawn,
      original Job-owned stream writers and terminal, held independent
      proof and post-journal release; no ambient fallback or new owner.
      Actual Actor regression exercises reviewed fixed child and strict
      containment refusal/no-spawn, original stream/result/claim settlement,
      revision and queue preservation, runtime retirement and reopen.
      Actor lifecycle 3/3, adapter 259/259, shared Process 8/8.
      Host native/Process 2/2, executable recovery 1/1, strict affected
      Clippy, durable/minimal checks, version/help and scoped fmt/diff passed.
      **Exact original Process Run/Input/queue reconciliation:** shared
      bounded scan and original logical recovery transaction; native-only
      API/CLI stays narrow. Fixed original local `ProcessSourceV1` admits
      positive claim-gated no-start (never absent-claim alone) and exact
      claimed positive release; actual quiescence must first be consumed
      by the original per-effect owner. Reject legacy/unmarked Process,
      mixed routes and unsupported intents. Real Actor losses at original
      intent ACK and after actual reaped Process, quiescence + ToolFinished
      ACK before release; exact Store restart, release refusal/recovery,
      immutable Turn, hazard/Input/queue Inspected, idempotent replay and
      later pending Input only. Actor lifecycle 3/3 passed.
      Host native/Process 2/2, native executable 1/1, Store Sandbox
      owner 4/4, strict affected Clippy, durable/minimal checks, version/help
      and scoped fmt/diff passed.
      **Mixed direct native/Process source execution:** shared fixed-tool
      adapter composition, one original Agent/registry/approval and Git
      execution fence, one foreground Process constructor, serial source
      tool ceiling; no ambient root or fallback. Exact marked native and
      Process bindings may coexist, with original per-effect custody and
      post-journal release. Shared whole-Run recovery consumes each exact
      release or positive original no-start; native-only API stays narrow.
      Real mixed Actor regression: native read + actual reviewed Process +
      interrupted unclaimed write, original releases preserved, exact
      Store reopen/replay/queue retirement and later pending Input only.
      Refuse missing grant, batch and second shell. Actor lifecycle 3/3,
      adapter 259/259 passed.
      Host native/Process 2/2, Store Sandbox owner 4/4, native executable
      1/1, strict affected Clippy, durable/minimal checks, version/help and
      scoped fmt/diff passed.
      **Foreground native Graph node source custody:** original marked
      constructor, actual sealed RunningNode/JobManager transition identity,
      combined constructor+peer authority, serial root-free Git native Graph.
      Exact per-node source claim/quiescence/terminal release in the original
      owner; full named source set, no ambient fallback or extra ledger.
      Bounded startup/Run reconciliation counts original releases/no-start
      by coordinate, exact positive recorded-proof recovery, immutable history
      and original Input/queue disposition. Grouped Actor loss before claims,
      after actual Graph results, and actual callback loss after physical
      write/positive proof (foreign transition refused). Actor lifecycle 3/3,
      adapter 259/259, binding authority 6/6, Host 2/2, standalone Store 4/4,
      native executable 1/1, strict affected Clippy, durable/minimal checks,
      CLI version/help and scoped fmt/diff passed. Explicit Store batch/durable
      dependency avoids relying on combined feature unification. Wider
      shared Job suite 88/89: unchanged 64-Process-node compact status fixture
      exceeds 8 KiB (8,458 bytes); assertion retained, parent not independently
      executed, correction open. 363 passed, one failed overall.
      **Compact Job status correction + exact native Graph physical
      recovery:** original shared 8 KiB bound preserved with exact compact
      affected-stream lists; direct result and typed receipt unchanged.
      Strengthened original worst-case assertion; shared Job 89/89,
      runner 4/4 passed. One original Store recovery transaction for direct
      and exact claimed Graph node; actual outer records plus exact native
      node recovery view, no fabricated receipts. Shared original Git/
      artifact inspector holds independent pins through positive proof/
      release/revision commit. Missing proof refuses recorded-only recovery;
      fresh claimed no-start denied; exact replay no inspection. Private
      native recovery approval v3 selects exact Graph node; v1/v2 stay direct.
      Real Stage fault + Graph write/Actor loss, wrong selector/physical
      identity refusal and actual owned artifact cleanup, unowned lookalike,
      original Turn/queue and index preserved; Actor lifecycle 3/3,
      adapter 259/259, Host 2/2 passed. Standalone Store
      4/4, actual executable 1/1 (v3 selector refuses direct tool),
      strict affected Clippy, durable/minimal checks, version/help and
      scoped fmt/diff passed. 362 selected tests green. Private offline
      recovery settlement preserves original live node callback boundary.
      **Registered foreground Process Graph:** distinct marked mixed
      constructor, one fixed registered shell route with native peers,
      same root-free original JobRuntime, direct Process still works.
      Exact sealed RunningNode+constructor/peer authority at claim and
      final launch, both grant watches, actual receipt/output owner,
      deferred proof and original node terminal persist release. Reuse
      same native route/approval and exact source driver, complete source
      barrier. Shared exact node view/recovery typed Process inspector,
      original no-start/positive release and one-shell Run reconciliation.
      Grouped real Actor cuts: direct Process then mixed Graph, strict
      containment refusal, actual reaped Process with missing independent
      proof and exact physical recovery, immutable history and queue.
      Actor lifecycle 3/3, adapter 259/259, binding authority 6/6,
      Host 2/2, standalone Store 4/4, shared Job 89/89, runner 4/4,
      actual native executable 1/1, strict affected Clippy,
      durable/minimal, version/help and scoped fmt/diff passed.
      368 selected tests green.
      **Provider-selected derived signing Env projection:** actual
      local encrypted provider and host-only typed fixed selection in
      registered direct/Graph Process route; reviewed driver opt-in,
      sealed runtime identity, original one-shot spawn/source/Actor/
      tool/provider/VaultGrant gate, no key or arbitrary target, no
      unprojected fallback. Real grouped Actor cuts: stale rotation,
      reserved-name collision and valid proof-bearing direct+mixed
      Graph, exact no-start/release/revision, original history and
      later pending Input; wrong registry refused. Actual Process
      authority required at Vault launch. Actor lifecycle 3/3,
      Host 2/2, Vault signing 2/2, Sandbox owner 4/4, adapter 259/259,
      native executable 1/1, strict affected Clippy, durable/minimal,
      actual version/help and scoped fmt/diff passed. 271 tests green.
      **Derived signing File/Socket projection:** Linux sealed anonymous
      non-executable memfd and already-connected one-shot socket with EOF,
      child-only inherited capability through existing SpawnOnce/Process
      owner. Parent CLOEXEC, exact descriptor retirement, no pathname
      artifacts/listener/extra lifetime. Explicit exact projection kind,
      driver opt-in, distinct HMAC domains, all reserved integration
      collision checks inside original provider/source/Actor launch
      fence. Existing Env unchanged. Real Process child consumption,
      refusal/cancel cleanup and grouped Actor direct/Graph file/socket,
      cross-kind/collision refusals, original no-start/releases/history/
      queue/index. Actor lifecycle 3/3, shared Process 9/9,
      Unix platform 14/14, Host 2/2, Vault signing 2/2, Sandbox 4/4,
      adapter 259/259, native executable 1/1, strict affected Clippy,
      durable/minimal and fmt/diff passed. 294 selected tests green.
      Obsolete Socket advertisement assertion updated for Linux only;
      actual cross-kind grant refusal separately qualified.
      **Protected source/Vault disclosure custody:** original source
      claims atomically seal exact immutable source and optional Vault
      fact edges into the existing disclosure DAG, with the independent
      whole-Session stable-actor ceiling before activation and claim.
      Existing Session/Agent/participant/draft owners and prior history
      grant shortcuts enforce it. Exact history forks and Event manifests
      inherit it; broader recipient audiences and legacy transfers/exports
      without manifest support refuse. Actual Vault projection selection
      committed before admission; mismatched or downgraded launch refuses.
      Old unmarked custody remains decodable, not retroactively qualified.
      Actual source Actor/fork and Host no-start tests plus manifest/Event
      authority-owner tests passed. History owner 5/5,
      Actor 3/3, Host Process 2/2, native executable 1/1, strict affected
      Clippy, durable/minimal and scoped fmt/diff passed. Full Store
      272/277: the same five documented legacy failures (closed Agent
      shell subscription, principal/remote-start downgrade, remote-view
      reconnect and downgrade); no new failure identified. 278 distinct
      selected tests green; full Store suite remains not green.
      **Live provider-owned Broker:** explicitly selected Broker grant
      (distinct from one-shot Socket), Linux connected anonymous duplex
      socket and bounded fixed-challenge request/reply in original
      finite Process wait. No listener/task/second lifetime; actual
      launch pins held until retirement, original cancellation probe
      rechecked before response. Non-cloneable original effect live-use
      fence, exact source/lease/ToolBinding/Actor/Store/provider/grant
      held through synchronous response. Shared proof derivation,
      reserved integration collision refusal, no arbitrary message/key
      export. Actual provider and Store revoke cuts, direct+Graph
      consumers, invalid request/cancel cleanup, existing independently
      authorized metadata redaction revalidated. 300 selected locked/offline tests passed;
      strict affected Clippy, durable/minimal all-target and scoped format/diff
      checks passed. Prior five known full-Store failures were not rerun.
      **Explicit source construction RPC:** serialized sandbox_create
      baseline/parent and captured checkpoint create/restore using
      configured independent private approvals and the original durable
      receipt/physical Git owners. Current Project scope, complete
      required sources, private taskless captured restore; no paths
      or authority supplied by RPC. Same original semantic namespace,
      replay before approval, no unresolved retry/rematerialization.
      Offline --agent-rpc-request only with explicit recover/abandon;
      existing CLI namespaces unchanged. Actual Git lifecycle through
      ports and transport duplicate/path/advertisement checks.
      Headless 8/8, native executable 1/1, recovery namespace 1/1,
      actual Git lifecycle 1/1; strict Clippy, durable/minimal,
      CLI help/parse gates and scoped fmt/diff passed. 11 selected tests.
      Prior five legacy Store failures not rerun.
      **Explicit physical retention reconciliation:** separate
      Actor-owner maintenance RPC for exact retired checkpoint and
      original closed Sandbox revision, independent private approval,
      current Project/writer, original source leases/provenance/driver
      release and bounded redacted projection. No automatic deletion.
      Writer observed before approval and rechecked at checkpoint claim;
      closed managed alias retained custody versus passive closed alias,
      existing child/live-anchor gates, canonical and directory-identity
      exclusion of current controller layout. Real Store writer refusal,
      actual managed-alias collision, exact Git maintenance/Unknown
      recovery and headless capability/parameter/duplicate checks.
      13 selected tests passed (headless 8, Store 2, Host Git 1, CLI Git 1,
      native executable 1); strict Clippy, durable/minimal, help/flag
      conflicts, scoped formatting/diff passed. Separate flattened
      retention approval group and fixture lifetime corrections verified.
      Real maintenance stdio subprocess qualification remains pending.
      **Quiescent registry maintenance:** existing staged typed leaves
      and exact registration handles, exclusive registry/Store owner,
      reader and native Arc/Weak user fences. Aggregate exact retained
      binding, checkpoint, managed recovery and unresolved construction
      schema pins; absent/incompatible definitions remain diagnostic/
      recovery-required. Current owner/process/SQL fence and unresolved
      source mutation custody exclude removal/replacement. First cut
      blocks any dependency-bearing SourceDriver replacement; no generic
      semantic compatibility declaration. Vault withdrawal preserves
      attached grants and actual encrypted key custody, with aggregate
      projection diagnostics and exact current authority revalidation.
      Core 102 passed/1 ignored; Store maintenance 1, checkpoint 4,
      Vault 2; Host Git 1, Process 2; Actor 3, native executable 1:
      116 distinct selected tests passed. Strict affected Clippy,
      durable/minimal and scoped fmt/diff passed; five prior historical
      full-Store failures not rerun.
      **Next:** production reviewed physical Process containment/dispatch,
      bound-Agent structural mutation and remaining actual host gates.
      Explicit dependency-bearing replacement compatibility, final atomic
      ExtensionRegistry and protected broader metadata/Views, manifest-
      preserving transfer/export and independent source/provider share policy remain. Raw file/env and arbitrary secret exposure
      remain held; live broker is bounded fixed-challenge only. No arbitrary shell CLI
      or strong Unix backend promoted; nonstandard/overlapping linked
      layouts and unmarked legacy native/Process no-start remain held.
      Separately qualify legacy participant
      Agent ACL/access_generation dispatch. No generic
      shared/forked/participant or non-native execution promotion.
      Complete source-aware Job/Process/extension containment/dispatch, broader Run-hazard reconciliation,
      general multi-source Process policy, other baseline effects, unmarked/ambiguous scratch and
      non-exact partial checkout cleanup, physical authority/production cleanup, bound-Agent mutation
      and other structural removal cases remain. Configured signing and Git approval loaders, local
      shell minimum, single-link native policy, redacted read/list and history/empty-Auto create +
      empty-baseline task-less restore, logical checkpoint retirement and configured signing
      activation/local binding RPCs, provider-authorized Vault entry metadata,
      independent source identity metadata and explicit local signing broker,
      offline Git capture/restore/exact
      recovery/abandonment and narrow offline checkpoint/closed Sandbox
      retention reconciliation, standalone Git derivation and retained-version
      baseline construction/recovery/abandonment and unused-Sandbox
      attachment/recovery/abandonment, replacement/recovery/continuation
      and exact named/final-source release, plus authenticated unused-Sandbox
      Git source setter are landed; do not repeat.
      Remaining Vault production Process dispatch, raw credential projection and broader/interactive broker contracts, broader provider-specific protected metadata/Views, general physical retention authority/Project retention-admin authorization,
      task-bearing/cross-Project restore, broader source capture/restore authority,
      ambiguous/non-exact or changed-binding cleanup and remaining Sandbox/Vault host RPCs held.
      See [November 26 comprehensive handoff](../../docs/AW-DL200-PHASE3-FULL-COMPREHENSIVE-HANDOFF-2026-11-26.md) §5 for next cuts, limitations and acceptance. Schema v60.
      Last independently verified published AW main `0f9807f4`, dotlink main
      `85ceccc1`; this next local checkpoint not yet published.
- [ ] **Phase 4** — Jobs consume the store-local position/cursor/projection helpers with
      their own high-water and ancestor-fenced tree traversal.
- [ ] **Phases 5–6** — compose final typed leaf registries through one staging core;
      dynamic Extensions use the same shared Process owner.
- [ ] **Phase 7** — remove old Event/Session/Job compatibility code and duplicated
      semantics after proof, contract legacy cutover/provenance into normal owners, then
      sync final status/handoffs and run grouped cross-repo qualification. Normative document
      deduplication is an R6 design gate, not deferred runtime work.

**Qualification policy:** One grouped failure-boundary check per affected owner and one
cross-repo integration gate at coherent checkpoints. No fixture explosion, artificial
evidence pinning or repeated qualification of unchanged primitives. R5's original gates
remain binding wherever R6 only refactors mechanics.

## Historical R1–R5 design resolutions

The complete prior checked design checklist (including the original Phase-0 and
seal-gate decisions) is preserved in
[`DL200-R1-R5-RESOLVED-DESIGN-CHECKLIST-2026-11-21.md`](../../docs/DL200-R1-R5-RESOLVED-DESIGN-CHECKLIST-2026-11-21.md).
It is **not** implementation evidence. Follow the actual R6 queue above and
the grouped phase gates in `IMPLEMENTATION.md` instead.

## Tests and verification

- [x] Design work performed on L5 only.
- [x] AW R6 Process runtime is published and grouped-check green: `Occupancy`, `aw-process`,
      weak-Unix Unknown, AW adapter consumption, global bounded drain and flush-on-bound.
- [x] Phase-0B source checkpoint from the prior owner-hardening slice is preserved.
- [x] dotlink shared-Process consumer/projection source cut is published at `16475e4`; all AW
      Git deps pin exactly `7c16708`; old `shell_process`/ManagedProcessGuard owner is gone.
- [x] No AW `.agents/plans/ux/**` content inspected or modified.
- [x] Sandbox/mount/config-v13 implementation remains frozen.
- [x] DL-200 R5 amendment/reseal recorded; R1–R4 retained as historical provenance.
- [x] R6 design written across README/SPEC/IMPLEMENTATION/TODO and explicitly sealed;
      Phase 0 + 0B are published and Phase 1 is underway.
- [x] `IMPLEMENTATION.md` updated for R6; implementation remains separately promoted on
      2026-11-21 and proceeds under sealed R6.
- [x] R6 comprehensive handoff + copy-ready next-agent prompt created under `.agents/docs/`.
- [x] 2026-11-22 handoff refresh records the full Phase-1 implementation ledger through
      `0f3f3eb` (`Wire Agent from refs`), current cross-repo refs, validation, exact pending work and
      copy-ready onboarding prompt; AW `CURRENT_HANDOFF` + DL-200 README point to the refreshed docs.
- [x] 2026-11-23 final Phase-1 native state cut exposes `agent.list/get/edit/admission/access.list/
      access.set` through one `AgentStatePort` over the authoritative Store, extends only the existing
      state-shell/headless regressions, and passes strict all-target Clippy. Fresh SPEC §28 audit closes
      Phase 1 locally; Phase 2 is next and was not started in this checkpoint.
- [x] Phase 0 shared convergence corrective published after the v0.17.7 worker-retirement finding;
      historical v0.17.6 evidence remains provenance for unchanged semantics, while the stable Spawn
      Facility/launch-gate correction is live in AW `20a63a4` and consumed by dotlink `85ceccc`.
- [x] Phase-0 shared Process/release-correction gate — **design SEALED / AW `20a63a4` + DOTLINK `85ceccc` PUBLISHED AND PINNED; real-Bubblewrap + Windows-native evidence explicitly deferred**: one private logical Linux
      Spawn Facility in `aw-process`, with O(1) fixed/add-only process-lifetime Spawn Lanes and
      **N=1 initially**, not one thread per Process. Spawn admission is async + bounded; only
      `Command::spawn` + exact `DirectScope` attach runs on a lane, while `Process: Send` remains an
      O(n) lightweight Tokio-owned lifetime that can migrate across workers. Transfer private
      `Spawned { Child, DirectScope, pid }` with cancellation-safe RAII; closed-before-spawn means
      no effect, lost receiver after spawn cleans the new scope and never retries. Lanes never
      retire/shrink; per-request panic poisons launch admission but leaves lifetime-anchor threads
      alive for existing `PDEATHSIG` children. N>1 is internal/benchmark-driven only (concurrency
      1/8/32/128 × lanes 1/2/4; throughput, queue p50/p99, handshake p50/p99, CPU), never public
      configuration. Also require strict non-reaping main-child `waitid` before cleanup (pidfd
      readiness is wake only), reconcile stop vs physical exit without `StopRecord`-only causal
      attribution, use Windows `CREATE_SUSPENDED | CREATE_NO_WINDOW`, and port post-v0.17.8
      `81ef891` plus v0.17.9 Windows occupancy settling: exact Job accounting is sampled after
      main exit until Empty, error=>Unknown, or nonzero survives the full **uninterrupted** bounded
      settle window=>Live; cancellation/deadline interrupts grace and sweeps immediately with
      Unknown unless Empty was already proven. Async settle lives in `aw-process`, cheap synchronous
      accounting in `aw-platform-win`, with no process-name exemptions/blocking Tokio sleep.

      Also port v0.17.9 stale-launch admission into the sealed Spawn Facility: the runner
      establishes one absolute execution deadline when entering Running; the lane rechecks both
      cancellation and expiry immediately before fork via a private linearizable launch gate.
      Cancelled/expired before `Launching` => no child, no ProcessTerminal/StopRecord/kill claim;
      once `Launching` wins, a real Process follows normal RAII/stop settlement. Spawn-lane queueing
      consumes that same execution deadline; pre-Running product queue time does not. Dotlink main
      is repinned; stale-launch tests are green while real Bubblewrap + Windows remain deferred. No `spawn_blocking`/
      `block_in_place` lifetime shortcut, local dotlink Process owner, launcher-process detour,
      generic spawn/pool framework, or thaw of frozen 017 sandbox/mount work. Local L5 evidence:
      aw-process 7/7; aw-platform-unix 18 executed + 1 explicit cross-UID ignore; aw-tools 126/126;
      adapter Process 27/27; focused foreground/Graph shell smokes green; aw-cli tests type-check;
      affected strict all-target/all-feature Clippy + fmt/diff green. L5 has no Windows target, so
      Windows native/cross execution remains pending rather than inferred.
- [x] Phase-0B replay disclosure: immutable replay/no-rerun is preserved while current
      disclosure is composed at the real owners—AW Session audience + ToolBinding/Actor Envelope,
      then dotlink current issuer trust + prepared filesystem/shell/Job authority. Withheld replay
      is one opaque/minimal non-retryable acknowledgement. No cross-host preflight protocol,
      generic Tool hook or duplicate replay/resource owner was added.
- [x] Phase-0B participant Provider/payer: one full-identity `select_exact` owner is reused at
      fresh policy/subagent/participant admission; Alice retains Session/delegation resource
      ownership while Bob's exact provider/payer identity remains independent, with no owner
      fallback. Participant policy delegates are top-level/current-Submit/non-routed only; Store
      model attempts bind to the child relation identity and lifecycle binds to the resource owner.
- [x] Phase-0B compact replay/lifetime gate: AW policy current rows retain exact replay identity in
      indexed columns and compact consumed detail only post-boundary; grouped store qualification
      proves fresh policy admission after 8,205 unrelated audit rows. Remote Start owner tests 5/5
      and policy-runtime 4/4 are green. Dotlink keeps authorization-id tombstones across receipt TTL,
      uses HashMap lookup + amortized FIFO compaction (no lifetime O(n) scan), excludes payload-free
      tombstones from the active/full 4,096 receipt budget, and consolidated remote_start tests are
      16/16. Strict AW root + dotlink all-target/all-feature Clippy, test-graph checks, fmt/diff are
      green. Publication/repin is complete; real Bubblewrap and Windows-native qualification were
      explicitly deferred by the user and no longer block Phase 1.
- [~] Phase 1/4: StoreScope/StorePos foundation live; remaining work is exclusive Agent-state
      activation + exact indexed lookup, scalable live-authority-rechecked DisclosureManifest, and
      StoreScope-bound/gap-safe/path-reauthorized high-water `jobs_list` cursor pages with swap
      catch-up and race-free revision waits.
- [x] Phase 2: gap-free Event projection progress, authority-scoped EventStore affinity, same-store Event→Agent Input transaction boundary, source-first candidate-oblivious retryable auth-unavailable with external authority fence semantics, exact source-owner delivery cutover rev + legacy accepted-input provenance sidecars, subscription/admission race linearization and explicit cross-store refusal/rebaseline.
- [~] Phase 3: durable DriverKey + artifact-schema/recovery vocabulary, staged SourceDriver leaf, v55 named binding persistence/startup compatibility, Git clean/dirty capture/private retention/inspection/gitlinks and isolated Prepared restore, v56 immutable checkpoint/source storage and trusted history-only replay, v57 indexed construction receipt/Prepared source custody and unresolved dependency resolution, plus Store-local complete-set source mutation barriers, receipt-bound checkpoint capture preparation, exact restart inspection/recovery, evidence-fenced atomic checkpoint publication/replay, receipt-bound non-destructive restore preparation/inspection, atomic held Agent/Sandbox restore publication, v58 independent SandboxGrant evidence/source preflight, typed SandboxDriver/fenced host source-effect handoff, original PipeProcess source-aware host composition, direct ToolStarted/ToolFinished-linked custody/recovery, pinned native single-source route/deferred post-journal settlement, concrete Git materialization resolution, root-free native registration, live native source approval, explicit Actor host selection, quiescent metadata-only binding mutation, checkpoint retirement/retained-anchor reconciliation and source-bearing Sandbox logical close/retained-layout fencing and trusted closed-Sandbox materialization reconciliation and exact managed Git restore-materialization release/original Applied restore provenance and metadata-only fresh baseline restore/empty Auto capture and unpublished capture/restore candidate reconciliation and shared custom initial history ACL construction and captured-source restore initial-task custody/publication and task-only baseline restore/recovery and fenced Git checkpoint capture/restore/retention reconciliation, managed closed-Sandbox retirement, effectful versioned baseline restore host composition, v59 Agent VaultGrant references and staged VaultProvider leaf with actual local signing broker and fenced derived Process proof projection, plus interrupted source-effect custody recovery and worker-owned native/finite Process quiescence are live; remaining work is production source-root activation and broader live source-aware execution/recovery, production approval provisioning, complete source-aware Job/Process dispatch and containment, broader Run-hazard reconciliation and production physical recovery proof acquisition, final-source removal/effectful structural mutation, remaining partial/scratch and production candidate/retention cleanup, effectful fresh baseline materialization, concrete provider fences, full contextual replay/preflight ordering, remaining Vault projections/dispatch and host RPCs (configured signing local activation and redacted list/set landed).
