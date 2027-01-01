# aw-tools

Transport-neutral tool algorithms extracted from AW and dotlink, ready for
future single-source reuse. The default build is **synchronous and read-only**: no Tokio,
Agent, MCP server, provider, persistent task database, shell, or filesystem
permission grant is needed. AW explicitly enables the async and durable
interfaces; a future dotlink consumer may use sync alone and selectively
enable the other features.

## Feature switches and authority

| Cargo feature | Default | Compiled surface |
| --- | --- | --- |
| read-only | yes | Common filesystem metadata, discovery and binary/text reads |
| rw | no | read-only plus write planning, patch, lifecycle cp/mv/rm |
| full | no | rw plus opt-in async, durable task and sandbox modules |
| read / write / binary / lifecycle | indirect | Fine-grained compiling of tool families |
| async | no | Tokio adapter only, no second execution runtime |
| durable | no | Process facts, task fencing, spool, checkpoints and retention without the batch compiler; host owns the journal |
| sandbox | no | Host-selected isolation plan, no model shell grant |

These are build features ONLY. The runtime host separately authenticates
its effective Off/ReadOnly/ReadWrite/Full permission ceiling and the
original source/site/actor/epoch/effect ToolPolicy and journal. Compiling
full is never a grant to run shell or to access paths.

AW enables rw, async and durable in aw-tools. Its original platform backend
enforces pinned descriptor traversal, cross-process mutation coordination,
staged files, and no-replace publication.

## Filesystem request and result contract

A canonical filesystem schema registry provides 13 orthogonal tools,
including edit(path,edits=[[old,new,all?],...]) with original-snapshot
matching, overlap rejection and one atomic publication. Direct calls and
Graph nodes use `filesystem::request::parse` with the same strict object
shapes. The host handles scheduling hints, not argument aliases.

Shared read::page consumes an already-opened BufRead,
requires a hard operator-supplied byte budget, validates skipped UTF-8,
and produces exact line/byte cursors through long Unicode source lines.
Mid-read I/O faults carry valid data as an explicitly incomplete/error
page. When status and exact data require independent content blocks,
AW currently encodes partial unnumbered results in JSON because the
existing Agent ToolOutput remains text-only.

Shared lifecycle::RemoveOutcome preserves caller input order and
distinguishes complete, known partial and committed cleanup-pending
namespace mutations. Platform backends enforce no-follow identities,
cooperative mutation locks, private staged copies and tombstones.
Build features never widen the original AW Actor/ToolPolicy grant.

The sealed batch graph compiler is available under the opt-in batch/full
feature: compact 1-based tuples, status predicates, backward-only
references and bounded nested-argument validation. It does not execute
effects or register a model-visible batch. That requires replay-safe
per-node journal identities in AW's original TurnJournal. Full current implementation evidence and outstanding platform
runtime gates are in the owned AI-NATIVE-FS-IMPLEMENTATION-2026-10-31.md.


## Final sealed DL-150 v1 and V2 boundary

Grep uses symmetric `context` with optional `before` and `after` overrides.
Offsets count primary hits in content mode and matching files in files/count
mode. A page never splits a hit/context group. Discovery markers
`more offset=N` and `incomplete` may coexist; read paging uses
`more line=N byte=M`. The shared status module separates primary outcome
from paging/coverage modifiers. Patch is strict and `cp(from,to)` copies
complete directory trees without a public recursive knob.
The model can provide advisory shell writes scopes, normalized and
checked by the shared filesystem layer; hints are never grants.

AW's existing CLI/UI and durable child-store use separate naming codecs:
rw/full are user-facing, but existing child SQLite rows remain workspace/
trusted as originally constrained. Future dotlink reuse must provide
its own exact authorization/journal/transport adapter, and may not
silently remove AW's platform filesystem guarantees.


### Verification and shared design checkpoint

Original AW Cargo.lock validation: 41 read-only, 64 rw and 120
full-feature core tests passed. Strict Clippy passes. The pure
batch graph compiler remains opt-in and non-executing; it has
one compact nested-schema-free model definition and no unjournaled
mutation path. Shared status and progress modules supply canonical
outcome/modifier formatting and cumulative known/unknown snapshots.
Separate secured filesystem backend extraction is still required
before replacing dotlink's complete native tool implementation.


### Batch predicate safety and durable-job v2 boundary

With the latest dotlink sealed design (8a3e7bb), .err means only a
known fail or partial result. A genuinely uncertain side effect must
be matched explicitly with .uncertain. The pure batch compiler now
enforces this distinction. V2's shared durable job namespace, shell
runner reattachment and explicit replay-protected job_restart remain
host integrations, not an independent executor inside aw-tools.


Sealed dotlink update a156142 defines V2 as canonical Job(Graph[Node])
rather than independent shell/batch durable runners. The shared Graph
compiler stays pure/non-executing and now carries transport-neutral
`NodeTool` identities for native filesystem tools plus host-resolved
bash/pwsh/powershell nodes. Interpreter preparation, authority and real
process execution remain host responsibilities. AW binds these nodes to its
existing journal/`PipeProcess` owner; the Windows shell names remain exact
`pwsh` or `powershell`, never an alias/fallback inferred by the shared crate.


## Differential consumer conformance

`aw-tools` exposes a test-only `conformance` feature for temporary differential
consumers such as dotlink during cutover. It enables only the pure Graph compiler
and host-neutral serde vectors; it does **not** grant authority, open files, start
processes, enable durable jobs, or depend on AW Agent types.

The fixture covers the canonical 13 filesystem requests, exact schema projection,
Graph acceptance/rejection and condition semantics, primary outcome aggregation,
and paging/status markers. Consumers should call `aw_tools::conformance::validate()`
before comparing product behavior, then use `fixture()`, `schemas(...)`, or the
individual vector functions. Filesystem/security differential execution remains a
host test responsibility because only the host owns prepared roots and authority.

A standalone consumer must pin the AW Git revision rather than commit a sibling
path dependency. After the reviewed implementation commit exists, the intended
dev/test dependency shape is:

```toml
[dev-dependencies]
aw-tools = { git = "https://github.com/abird-ai/aw", rev = "<PINNED_AW_REV>", default-features = false, features = ["conformance"] }
aw-tools-fs-unix = { git = "https://github.com/abird-ai/aw", rev = "<PINNED_AW_REV>" }
```

The same revision must be used for `aw-tools` and every secured backend. Local
path patching is acceptable only as an uncommitted differential-development aid.

For multi-root hosts, the secured platform crates expose matching
`scoped_fs::capability` APIs. `CapabilitySet` accepts already-admitted
`GrantSpec`/`PreparedGrant` roots, independent read/write `ExclusionSpec` holes,
and host-owned private-artifact registries. It implements the same
`SecuredFilesystem` trait as a single `Root`, including cross-root copy/move/remove,
absolute or base-relative model paths, final-symlink target re-resolution, and
startup private-artifact reconciliation. Product policy remains outside the shared
crate: the host must supply both lexical/resolved exclusions and must reauthorize
a resolved final-symlink model path before payload access.

`CapabilitySet` deliberately does not model an unrestricted host policy. Unix
unrestricted hosts can prepare `/`; Windows unrestricted hosts should prepare the
drive roots involved in each already-authorized request. Windows UNC/network-share model paths use the canonical `//server/share/...`
spelling and route through the same exact prepared-grant model. This path is covered
by shared grammar tests and Windows cross-compilation; native Windows execution CI
remains a separate platform verification gate.

## Typed repository results

- Use `read::window` for whole lines. If the first line cannot fit, the
  request fails. A later oversized line leaves a complete prefix and
  `has_more`. Unnumbered output preserves CRLF. Skipped and returned lines
  share the binary guard, including rejection of form feed.
- `search::grep_with` borrows a file, count or atomic hit/context group at a
  time. `Continue` accepts it. `Break` stops **before** it; refusing the first
  item is a limit error. Discard partial visits on error. Use `grep` for
  escaped labels and bounded rendered output.
- Resume at `GrepSummary::next_offset`; context lines do not advance it.
  Inspect `incomplete` even without a next offset. `content_bytes` counts
  successful content reads, not all backend I/O.
- `filesystem::discovery::ranked` returns the selected page before formatting.
  Use `filesystem::direct::Output::status` for Graph dependencies, not text
  markers, file names or error strings.

## Page sizes

Set defaults and maxima once on the host's `Toolset`. Use the same
catalog for `filesystem_descriptor` and `parse_filesystem` (feature `rw`):

```rust
use aw_tools::{filesystem::schema::{PageLimits, PageSize}, toolset::Toolset};

let tools = Toolset::builder()
    .pages(PageLimits {
        find: PageSize { default: 50, max: 500 },
        ..PageLimits::default()
    })
    .build()?;
```

- `ls` starts at 4,096 rows; `find` and `grep` at 200. Each defaults to
  its own maximum. Hosts can set each maximum up to 4,096. An omitted size
  shrinks to the configured maximum; an explicit oversized request fails.
- `PageLimits::read_lines` defaults to 4,096, bounded by
  `SchemaCaps::read_line_limit`. `direct::Limits::binary_default_window`
  defaults to 24 KiB, bounded by the selected `bread` format's byte cap.
- Scan, time and rendered byte budgets can end a page earlier. Resume at
  the returned cursor, not the requested page size.
- Grep context cannot exceed any of the schema, profile or search engine
  ceilings. `parse_filesystem` also honors a tighter `request::Limits.schema`.
  For a fixed host, set those bounds on the catalog as well so the descriptor
  advertises the same limits.

For Jobs, `Toolset::describe_operation` preserves tighter host bounds and
smaller tail or read defaults in the supplied schema. It uses those values
in both built-in help and custom text variables. The host must enforce the
same limits at execution; describing an operation grants no access.

For standalone Jobs, `job-wire` adds `JobProfile::{limits, finite}`;
`batch,durable` provide pinned `JobManager::resolve_read` and staged delivery.
See [embedding finite Jobs](../../.agents/docs/SDK.md#embed-finite-jobs-without-an-agent).
Read waits need `async`, not a transport or an Agent.

## Shared engine boundary

The shared filesystem operations module owns canonical write, snapshot
edit, copy, move and remove. Each operation acquires the original
SecuredFilesystem lock and delegates publication to the one pinned
Unix/Windows backend; AW no longer duplicates lifecycle orchestration.

On admitted UTF-8, `read::select` returns a `TextWindow`. Its `line_spans`
iterator borrows each raw line (including terminator) and logical payload.
Byte offsets are window-relative. File admission and accounting stay upstream.

For disclosure checks on a parsed mutation, call `Request::check_mutation`
with the prepared backend and `request::MutationScope::AsRequested`. This
shares execution's resolved access and extent checks but acquires no mutation
lock, reads no payload and grants no authority. Canonical copy already
includes subtrees. A reviewed preimage may need additional read authority;
always keep the execution checks.

Host policy may further narrow the shared engine without changing its semantics.
AW does this through `LocalToolOptions::{limits,concurrency}`: schema/input ceilings,
direct/Graph result budgets, shell stream retention, Job quotas and scheduler width
all come from one validated trusted runtime snapshot. Existing `ToolPolicy` scheduler
ceilings compose narrow-only, dynamic Agent parallelism updates are transactional, and
internal Graph scheduling can never bypass `--tools-parallel off` or a host's tighter
read/shell ceiling. Product configuration may narrow these values within the canonical semantic
minima but cannot widen the shared 64 MiB per-stream/read/mutation and 8 GiB
aggregate Job-spool safety maxima.

Direct host presentation budgets are deliberately separate from NodePlan semantic
budgets. A host adapter should render/page an ordinary direct call to the actual
per-invocation delivery ceiling before the effect/result leaves the tool. Graph
nodes keep the semantic ceiling captured at Job preparation; later transport or
context pressure may only page/hand off retained output.

A `private_artifact::Store` that reports volatile custody may own transient
stage/backup records only for the current process; it cannot promise restart cleanup
after process loss. Hosts that require crash-clean Stage/Backup recovery must supply
a durable Store. `Registry::reserve` rejects `Tombstone` on a volatile store, so
recursive/exact remove always requires durable custody. Durable Stage creation first
reserves an OS-random exact name, then creates the restrictive namespace entry,
finalizes its no-follow object identity, and only then writes payload bytes. Recovery
cleans a provisional name only when its platform pre-finalization shape is still
consistent with an empty private Stage; a same-name ordinary replacement is never
silently treated as owned payload. Windows Stage/Backup/Tombstone namespaces use the
same OS-random exact-name discipline. Backends reserve every requested tombstone
before the first namespace detach and revalidate the source identity immediately
before each rename.

For hosts with wall-clock retention, `JobManager::expire_terminal(id)` deliberately
contains no clock: the product owns the deadline and may expire a quiescent terminal
Job (including unacknowledged payloads) once its policy says the Job is no longer
visible. Live/in-flight or shared-replay-owned Jobs fail closed with `Busy`. ShellNode
stdout/stderr may use either the memory-backed atomic attachment used by AW or
`attach_shell_output_files(...)` with host-opened secure spool files; result ownership,
quota, paging, ACK and terminal metadata remain identical.

The shared `JobManager` owns canonical live-session Graph lifecycle, immutable
NodePlans, deterministic conflict admission, retained result/stream paging and
ACK ownership. It still does not own a model, journal, process launcher or
cross-process workflow database. AW projects it through one model-facing
`JobRuntime`; other hosts may bind the same manager to their own authority and
transport replay boundary.

Shared constants are engine-safety maxima rather than AW product defaults. The
canonical renderer and raw retained-output pager permit up to 64 MiB pages,
Graph request JSON is bounded at 64 MiB/64 nodes, and aggregate Job spool policy
may be configured up to 8 GiB. AW deliberately chooses smaller defaults in its
adapter; these larger bounds exist so a consumer such as dotlink can use the same
implementation without semantic narrowing or duplicated render/spool logic.
