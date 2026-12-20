# aw-tools-adapter — AW native host integration

Native adapters for AW's existing `aw-agent-core::Tool`. There is **one**
Agent, ToolRegistry, ToolPolicy, TurnMachine and durable intent/receipt journal;
no filesystem library may grant its own model/tool authority.

The transport-neutral filesystem engine is in
crates/aw-tools. AW selects rw+async+durable; the shared default
is synchronous read-only. Durable replay authority belongs to AW's Session/Turn journal;
`aw-tools::JobManager` is bounded live-session state, not a second durable
database. Direct filesystem tools remain synchronous/foreground. Use
`background: true` with `batch` or a prepared shell to expose the live Job.
Use its `ref` with `jobs_list`, `jobs_get`, `jobs_read`, `jobs_ack`, `jobs_send`
or `jobs_cancel`. There is no model restart operation.

Selecting `batch` or a shell installs all six controls. `batch` requires
at least one eligible node. A default catalog with only direct tools such
as `bread` installs neither `batch` nor Jobs controls unless a durable
owner supplies the controls. With `durable_jobs`, `selected_tools` can name
individual controls from `JOB_CONTROL_NAMES` in `ToolMode::Off` without a
producer or filesystem root.

With `rev`, native `jobs_get` compares the Agent (including its Turns), Process
or Graph revision and returns compact status. Use `wait_ms` to bound the wait.
Without `rev`, a finite wait observes root or node settlement. For Agent, Turn
and durable source snapshots, pass `after` instead to compare visible changes.
For output, wait on the stream offset with `jobs_read`.

For native finite control use `JobRuntime::send_finite` or `cancel_finite` with
the original Control context. A successful input receipt reports the revision
reserved for that write or EOF, not a later output or settlement revision.
Cancellation records intent. Never resubmit an uncertain effect automatically.

`LocalToolOptions` is the single trusted runtime configuration boundary for the AW
adapter. `LocalToolLimits` may only narrow the adapter's reviewed defaults and feeds
tool schemas, direct execution, Graph NodePlans/result budgets, shell retention, Job
quotas and job-control rendering. `LocalToolConcurrency` feeds both the Agent scheduler
and nested Graph width; adapter composition is narrow-only against an existing host
`ToolPolicy`, and dynamic Agent scheduler changes are transactional/refused while a
live Job still depends on the previous policy. Session replacement stays on
`InvocationScopeLifecycle`; bounded scheduler updates use the separate
`ToolPolicyLifecycle`, so neither hook becomes a second authority source. These are
runtime/SDK authority inputs, not values restored from persisted application config.

## Shared catalogs

- `LocalToolOptions::with_toolset` applies limits only. The smaller host or
  catalog ceiling wins, as does the smaller page or tail default (including
  a zero-byte status-only tail). Grep uses the catalog's preferred context
  up to the effective maximum.
- `configure_with_toolset` also intersects filesystem availability with
  `ToolsetBuilder::only` and applies custom text. Variables such as
  `${grep.max_context}` resolve at registration against the effective limits,
  without changing the reusable catalog or granting tools.
- Routed and approval-required tools build their declaration once. Catalog
  text changes the registered declaration, not the executor passed to an
  operation router. Availability, approval and routing checks stay live.
- Jobs use the same `aw-control` argument contract for parsing and schema
  generation. The runtime's `JobProfile` supplies defaults and help text.
  List, get and read are Read operations; ACK, send and cancel are Control.

## Native filesystem tools

`native_filesystem` binds the shared `aw-tools` parser, limits and executor
to the existing ToolPolicy and TurnJournal. Local tools lease the configured
root for the blocking worker. Routed declarations have no local root and
cannot fall back if a source host rejects or loses a route.

| Tool | Purpose |
| --- | --- |
| ls | Immediate directory children; compact kind + basename rows |
| find | Recursive pathname and metadata discovery; glob, regex, kind, depth, time filters |
| grep | Content regex/literal with a path glob prefilter and bounded context |
| read | line/lines/byte UTF-8 cursor paging; numbered=false is exact on complete reads |
| write | Create or replace complete UTF-8 text; returns ok |
| edit | Independent exact substitutions in one file: path + compact [old,new,all?] tuples, all from one snapshot |
| patch | Strict Codex Update/Add hunk grammar; partial publication failures explicit |
| cp | Exact source to new exact destination; complete bounded directory trees by default |
| mv | Same-volume exclusive rename; no overwrite or copy+delete fallback |
| rm | Exact paths; bounded preflight, recursive opt-in and durable exact tombstone cleanup; omitted when the host has only volatile private state |
| bread/bwrite/bedit | Specialized bounded binary inspection, creation and range editing |
| bash/pwsh | Separate explicitly trusted UNSANDBOXED Process grant; optional advisory writes scopes |

Public discovery vocabulary: path, glob, regex, depth, hidden, gitignore,
size, mtime (content modified), ctime (status changed), btime (created),
mode, sort, meta, offset, limit. Hidden=false and gitignore=false by
default; metadata is opt-in. Missing native timestamps are shown as -,
never synthesized. Discovery results are deterministic compact text,
not per-entry JSON envelopes; partial results include explicit footers.
Actual source/target mutation authority is verified by the pinned
backend and existing per-actor ToolPolicy.

Copy stages entire files (64 KiB scratch memory) and directory trees
privately before no-replace publication. Symlinks are copied as links and
never followed. Rename never silently becomes copy+delete. Remove
preflights all requested roots, atomically moves each root to a private
tombstone, and reports known partial commits and post-rename cleanup pending
distinctly from preflight failures.
The original Agent never automatically replays uncertain mutations.

AW's text-only ToolOutput cannot yet provide separate MCP data/status
content blocks. Complete numbered=false reads remain byte-exact; partial
reads return JSON with exact data and line/byte continuation. A read that
obtains useful bytes before an I/O error reports an error-marked prefix.

[Filesystem requests](../../.agents/docs/TOOLS.md#filesystem-conventions)
have one grammar. A direct read may carry a boolean `parallel` hint only
when the schema advertises it. Graph nodes may not. `JobRuntime` runs the
shared Graph with the host's prepared tools and shell interpreters. Only
stored data retains the `workspace` and `trusted` mode spellings.

## Authorization and scheduling

- off (default): no tools.
- read-only: ls, find, grep, read, bread.
- rw: read-only plus write, edit,
  patch, cp, mv, rm, bwrite, bedit.
- full: rw plus an explicitly selected
  UNSANDBOXED host native bash or PowerShell.
- `--tools-allow` intersects, never widens, those tool sets. Jobs operations
  do not grant node execution or `process.input`. Child agents retain their
  original narrower read/read-write-edit subsets.
- AW's TurnMachine admits concurrent calls **only** for adjacent, explicitly
  model-selected `parallel:true` reads or already-granted trusted Process
  calls. Writes remain barriers. No execution in tool metadata or discoverers.
- `LocalToolConcurrency` is the one host-owned concurrency snapshot for both
  top-level Agent scheduling and nested Graph execution. Runtime SDK narrowing
  is transactional and is refused while live Jobs still depend on the old
  ceiling.
- `LocalToolLimits` owns AW's product defaults and may only narrow them. Shared
  `aw-tools` exposes larger engine-safety maxima so other hosts such as dotlink
  can choose their own bounded transfer/result policy without forking semantics.
  `pages` sets the [page defaults and maxima](../aw-tools/README.md#page-sizes)
  for direct and Graph calls. AW caps `ls` at 4,096 rows and `find`/`grep`
  at 200. `binary_default_window` starts at 24 KiB; `bread` allows up to
  64 KiB for complete media or 24 KiB for base64/hex. Other defaults:
  48 KiB text/patch/encoded-binary input, 96 KiB semantic native results,
  48 KiB per shell stream and a 512 MiB aggregate live-Job spool budget.
  `grep_work.output_bytes` (512 B–96 KiB) can tighten the general result
  ceiling. Direct calls also respect the invocation budget. Graphs reserve
  the configured node budget independently of the outer batch response.
  Spool preflight uses the largest eligible node reservation across a full
  Graph. Bash requiring approval is direct-only: its output must fit once,
  not once per Graph node.

With `--tools-mode read-only --tools-allow ask_user`, the Agent can ask a free-text question and offer suggested answers. An optional question returns its pending call ID immediately. When the caller supplies `wait_for`, it names the next decision that requires an answer. The original call waits while previously started Jobs continue. The host delivers `question_call_id` and `answer` once via a same-Turn input.

SDK hosts can scope a `question::QuestionResponder` to the original drive with `question::with_responder`. Resolve its wait only after the host accepts the reply for the exact invocation, Turn and tool call. The tool and Turn deadlines continue to apply. [Native tools](../../.agents/docs/TOOLS.md#inline-questions)

## Filesystem guarantees

- Descriptor-pinned, component-by-component, no-follow reads/writes. Ordinary
  user hard links are valid content; atomic replacement changes only the named
  entry, while private control/recovery files keep single-link integrity. Linux uses `openat2` with
  `RESOLVE_BENEATH|RESOLVE_NO_SYMLINKS|RESOLVE_NO_XDEV`; no fallback that
  silently drops required resolution guarantees.
- File content is validated as UTF-8 with no binary control bytes for
  `read`/`grep`/`write`/`edit`/`patch`. Arbitrary bytes use binary tools.
- Shared bounded globally ranked discovery; compact footers distinguish
  incomplete scans (budget, walk, gitignore) from normal pagination.
  Detailed reasons remain in host-internal accounting. The shared work budget caps
  actual file bytes and scan time, and the 4,096-file candidate set avoids
  retaining a vector of every match. Opt-in Gitignore/hidden filtering is
  bounded by both per-file and aggregate work ceilings.
- Snapshot checks for edits, optional SHA-256 on `bedit`, sibling staging
  and per-file atomic install. `write` and `bwrite` never require an
  equality read or accept conditional-write arguments. Existing Unix file
  owner/mode and supported ACLs/xattrs are preserved; setuid/setgid files and
  Linux `security.capability` require separate privileged host operations.
  Linux create-only publication uses atomic no-replace rename, never a
  link-then-unlink sequence that could publish a doubly linked file.
  Windows existing-target DACL is supplied at CreateFileW time before any
  staging bytes are written, avoiding a transient permissive ACL.
- Aborted stages remove temporary files. Empty parent directory cleanup uses
  recorded file identity to avoid removing a directory already replaced by
  another actor. Non-cooperating same-user processes can still race directory
  name resolution; no filesystem capability model is claimed to sandbox them.
- Unix mutations use the same sorted ancestor-intention/nearest-parent
  exclusive advisory `flock` convention as dotlink; Windows mutations use
  the same canonical-path-derived named kernel mutex convention. Read tools
  never acquire the mutation mutex. External programs ignoring the protocol
  can still race, and a multi-file commit is **not** a transaction.
- Cancellation, tool timeout, failed staging, and uncertain Process/write
  effects remain subject to AW's durable journal and inspection/no-replay.
  Shared planning/receipt code reserves aggregate memory and serializes a
  truthful bounded result before any commit. Changed-file receipts are
  preflighted; multi-file publication is still not a transaction.
- Windows native Process children are started suspended, assigned to an
  invocation-owned Job Object, and only then resumed. Killing/dropping a
  Process cleans its job rather than signalling a possibly reused PID.
  AW Git/terminal launch paths are unaffected by this added managed mode.
- Both PipeProcess reader tasks hold shared spool-writer leases. Terminal
  capture seals new writers and requires quiescence before a complete result.
  Inert ProcessOutputCursor offers exact head/tail pages, never fills lost
  middle bytes and ACKs only the contiguous prefix actually delivered.
- Trusted hosts may opt into PipeProcess::spawn_with_host_spools, passing
  pre-opened distinct stdout/stderr files and a shared bounded session quota.
  The host-only FencedProcessSpools adapter rechecks exact actor/source
  epoch/site/session/branch/call/effect and generation before output/ACK.
  Every terminal transition requires both spool writers to be quiescent.
  ShellNode streams and native results now attach to the one shared
  `aw-tools::JobManager`; no second process supervisor or persistent Graph
  database is installed.
- The Agent's shared output-budget projection and final model-visible tool
  message preserve parseable JSON, including for structured errors and
  truncated output. Human notices are appended only to plain-text results.
- `grep` returns complete rows or context groups. If the first cannot fit,
  narrow the query or use `read`; otherwise resume at `more offset=N`.
  `read` returns the next line and byte cursor, not the last line shown.
- Shared walker excludes exact AW and dotlink staging/tombstone names, not
  ordinary user files with similar names. Shell argument validators enforce
  the same limits advertised in their JSON schemas; Windows advertises the
  canonical prepared executable as exactly `pwsh` or `powershell`, never `bash`
  and never a silent alias/fallback.

## Transport and platform boundaries

Dotlink's `bread(format=mcp)` returns true MCP typed image/audio/blob
`ContentBlock`. AW's native `ToolOutput` is presently **text-only**, so
the same `format=mcp` input returns a complete-file, bounded, base64-encoded
JSON envelope with `transport:"encoded_json"`, a source SHA-256 and
signature-derived MIME classification. Spoofed extensions are not trusted;
unrecognized or potentially active content stays a resource. The signature
is not a codec-security attestation. True typed output requires an
explicitly designed Agent/provider media adapter; never bypass tool grants.

Dotlink's Bubblewrap shell is a separately sandboxed *machine execution
facility*. AW retains its existing explicitly trusted, **unsandboxed**
host-selected Process boundary. The shared sandbox feature has a separately
host-approved FD-pinned Linux Bubblewrap plan and RAII child, but no
model-facing grant, automatic job durability, or trusted-shell replacement.
Native l5 runtime mount verification failed with Operation not permitted; the
Linux builder is code-tested, not runtime-certified.

Windows GNU cross-compilation of `aw-platform-win` and `aw-tools`,
including test targets, is verified against AW's original pinned Cargo.lock
using the available matching Windows standard library. Native Windows and macOS runtime
hardening tests remain separate gates: cross-compilation cannot attest ACL,
job-object or filesystem recovery behavior. Full Windows CLI cross-compilation
requires a MinGW C compiler for the bundled SQLite dependency.

See [current tool contract](../../.agents/docs/TOOLS.md) and
[tool-port plan](../../.agents/plans/dotlink-tool-port/README.md).

### Process and search correctness (2026-10-31)

At spawn each retained pipe gets one sink: a host spool with a reader
lease, or a Job writer with its own generation. Each bounded blocking
writer batches 64 KiB chunks through a four-item queue. A foreground
Process without spooling allocates no additional batch or queue.

Host-supplied spool files are checked for readable/writable access,
single-link identity and distinct stream identity on Unix and Windows.
Failure/Uncertain settlement requires stopped writers, not successful
persistence; Completed additionally requires successful output sync.
Truncation is irreversible for that stream, with quota reclaimed on
drop or explicit compaction. ToolPolicy and TurnJournal are unchanged.

Grep now reports skipped oversized files as incomplete and retains
matching lines when verbose context will not fit the output cap.

### Host TaskOps integration (TS-N11..N20)

BoundProcessTaskHost exposes bounded, exact-source host Inspect/List/Page/
ACK and a host-supplied cancellation callback. It neither registers
model-facing job tools nor creates a second executor or registry. Fenced
Process transitions use the original host's journal-first CAS callback;
non-journaled production transition shortcuts were removed. Liveness
callbacks are invoked outside task-fence mutexes to avoid reentrancy
deadlocks, while every actual output/ACK is generation-fenced.

## Shared operations and Jobs

Canonical AW write/edit/copy/mv use aw-tools operations under
the original Root's pinned filesystem locks and staged publication. `rm` uses the
same shared operation only when the configured Root has a durable private-artifact
Store; memory-only sessions and platforms without verified private mutation-state
custody simply do not advertise `rm` rather than weakening crash recovery. Volatile
roots can still stage ordinary mutations safely during the live process, but cannot
promise restart cleanup of an in-flight Stage/Backup after process death; callers
requiring crash-clean mutation artifacts must provide durable private state.
AW handles grants, journaled invocation and provider-facing errors.

The canonical `JobManager` is now bound to AW through one live `JobRuntime`.
Model-facing `batch`, the six `jobs_*` tools and
direct trusted shells all use that same runtime, the original ToolPolicy/live
binding generations, outer TurnJournal replay fence, and existing `PipeProcess`
custody. Per-node Graph state remains intentionally live-session-only rather
than a second persistent workflow database.
