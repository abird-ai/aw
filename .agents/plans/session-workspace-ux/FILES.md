# Files · browse first, follow the work later

[Overview](README.md) · [Machines](MACHINES.md) · [Delivery](TODO.md)

## Before the first message

```text
  shop / ui ▾                                         New conversation

  Files     Git                                 ui / src / Checkout.tsx
  ─────                                         Source    Changes
  ▾ ui                 checkout ▾                ──────
    ▾ src                                        18  export function Checkout() {
      Checkout.tsx                               19    const order = useOrder();
      Payment.tsx                                20    …
    ▸ tests
      README.md                                  Open beside     Pin
  + Add place                                    Start here      Ask about…
```

**The launch directory is a human place before it is an Agent root.**
No fabricated Main, empty Session, placeholder task or tool call. Browsing
must work on first launch without provider credentials, model discovery,
an existing history database or a running Agent.

| User action | Result |
| --- | --- |
| Open a plain directory | Expand its top level lazily. Search, preview and pin source. No empty Git panel or setup prompt. |
| Open a checkout or a subdirectory | Keep the requested directory in focus. Show permitted repository, branch and dirty state as they resolve. No implicit access to parent or sibling paths. |
| Select Git | Inspect status, worktrees, branches, staged and unstaged diffs before any turn. Git failure never blocks independently authorized Files. |
| Add another place | Open a separately authorized folder or repository alongside the first. Keep earlier pins and launch defaults. |
| Close without sending | No new Agent, Session, turn, usage, terminal, subscription or execution grant. Only explicitly chosen presentation preferences may persist. |
| Resume an Agent | Use its saved bindings, not the viewed directory. Keep human pins in place. |

Human navigation never enters the Agent's Touched history. Git reads may run
the existing bounded, non-interactive Git reader; never run a model, Agent
tool, project script, fetch, checkout or index write to populate a view.

**Starting work is a separate transition.**

- Conversation opens an unsent draft with its proposed destination. **Start
  here** proposes the selected *live* folder/worktree and machine for a new
  conversation. A historical branch snapshot isn't a runnable directory.
  Validate eligibility; no silent worktree creation. Opening a different file
  later doesn't move the draft. If a draft already exists, preserve it and
  ask before changing its destination.
- **Ask about…** offers the selected lines/file as a reviewed attachment, not
  the whole tree. Show path, revision, size, recipient and destination before
  disclosure. Recheck version and permission on send; changed selection needs
  review. A read-only remote view is not permission to send bytes elsewhere.
  If unsupported, keep the document open and explain why.
- First explicit Send resolves the selected profile, exact execution binding,
  project instructions, tool policy and normal owner admission. Missing setup
  opens the existing configuration flow and returns to the draft for explicit
  Send. A failed preflight or dismissal doesn't create a blank Session. Admit
  once through the existing owner and journal; unknown submission is inspected,
  not resubmitted. Keep panes, selected branch snapshot, scroll and caret.
- On successful admission reveal work filters and Activity without resetting
  the explorer. Opening a sibling checkout for inspection never changes CWD,
  active tool roots, Sandbox sources, model context or the active Agent.

### One Agent, several places

Keep the usual case to a single location at the composer. Expand **Working
in…** when the task spans more than one place:

```text
  Main · Working in                                      atlas
  ui / checkout        start directory                   read + edit
  api / main           additional source                 read + edit
  design-assets        reference folder                  read
  + Include a place…                              Review access
```

**Add place** in Files is for the person. **Include a place…** proposes a
specific binding for the Agent. Show the effective capability, not just a
checkbox: read, edit, command execution and disclosure are independent.
Keep one starting directory and individually named roots; don't widen to a
common ancestor. A selected file is not a tool grant. An allowed write in
temporary storage appears as observed work, not a new permanent default.

For new work, resolve supported named sources and exact policy at admission.
For ongoing work, use an explicit owner-approved binding transition only if
available; otherwise offer a new linked Session. Never rewrite an active
turn. If a root can only be browsed, say so. Multi-root filesystem primitives
alone don't establish a product grant or confine an unrestricted shell.

## One tree, different questions

```text
  Files      Git                         Main + descendants ▾   All places ▾
  Changed 4         Touched 36          All files
  ─────────

  ▾ ui                                               atlas
    ▾ checkout          feature/checkout               +18 −4
      ▾ src
        M Checkout.tsx                                 Main
        A Summary.tsx                                  Frontend
    ▸ main              main                           existing changes
    ▸ experiment        detached · a9c23e1
  ▾ api                   main                         atlas
    M src/orders.rs                                    Main
  ▾ Temporary                                          builder
    ▾ aw-fixtures
      A order.json                                     Tests
  ▸ Other reads
  + Add place
```

- **All files** is the default before work. It traverses the authorized live
  trees, not just known paths. Directory panels and repository panels retain
  independent bindings. A permitted observed leaf may be visible without the
  right to list its siblings. Never invent a complete empty directory.
- **Touched** shows observed successful reads, listings and mutations with
  latest actor, operation and time. A directory listing counts as a directory
  access, not a read of every child. Failed attempts belong in Activity.
- **Changed** opens from the work badge. Count each exact file with an
  attributable outstanding change once per location, including additions,
  deletions and proven renames. A file edited then restored leaves this count,
  not its history. Separate **Other changes** (existing, mixed, external or
  unknown) and label incomplete coverage. When only a write is known show
  **Edited · difference unavailable**, not zero or invented line totals.
- **Git → Changes** is the independent current repository inventory, including
  pre-existing dirt. Both Git groups for a staged-then-edited file stay
  reachable. Never sum those groups as Agent edits.
- Preserve user-selected filter, tree/list mode, expansion, selected file
  and ancestors across switches. If the selection falls outside the filter,
  keep its document open with **Reveal in All files**. A filtered-empty state
  offers **Show all**. No surprise jumps on an incoming edit.

### What appears automatically

1. Start with launch and explicitly opened places. Add only permitted facts
   from typed successful operations, including individual batch steps and
   authorized descendant Agents. Link the actual source, Agent, turn, call,
   path and operation; distinguish observing a directory from modifying it.
2. Match the most specific verified location. Group overlapping presentations
   of the same exact resource without unioning their permissions. Never merge
   hosts, checkouts or grants by path string, URL or display name. Keep lossless
   path identity separate from escaped text. Respect nested repositories and
   submodules only when independently resolved.
3. A file such as `/tmp/aw-fixtures/order.json` appears under **Temporary** as
   minimal permitted ancestry, not as an invitation to list `/tmp`. Fold
   dependencies, generated output and incidental reads by default; never hide
   an attributable edit inside a reads-only group. Allow pin, reveal and
   collapse. No automatic recursive watching or widening the read root.
4. For a new path outside human read authority, show only permitted metadata
   and an explicit access action when supported. Withhold even the name,
   ancestor and count if not disclosable. Receiving an observation does not
   grant browse, execute, export, attach or control.
5. A shell command string, a cwd, timestamps and a directory watch **do not
   prove** which files a process read or who changed them. Show confirmed
   effects if an authorized executor reports them. Otherwise use scoped
   refresh/invalidation and label unattributed changes or gaps. No machine-wide
   tracing. Incomplete subprocess visibility must be apparent to the user.

## Git is optional enrichment

```text
  checkout · feature/checkout ▾
    Worktrees                          Branches
    ✓ checkout     feature/checkout    release/2.0       View  Compare…
      main         main                origin/main       View  Compare…
      experiment   detached
    View checkout   Open files         Compare against…
```

- Collapse the worktree level for a single checkout. Expand to show permitted
  existing worktrees, actual branch or detached HEAD, dirty summary and active
  Agent markers. Label unavailable, stale or unsupported entries; do not
  manufacture filesystem access from Git metadata.
- **View checkout** changes the invoking Git pane only. **Open files** resolves
  a separately authorized Files binding. A branch already checked out offers
  that live worktree as well as its committed version.
- **View branch** resolves the listed ref to an exact commit for a read-only
  tree and bounded blob reads. **Compare** shows the chosen bases. A moved ref
  offers **View latest**; never silently replace a pin. No fake working tree
  dirt for a commit. Empty/unborn repositories still allow file browsing.
- **Switch checkout…** and **New worktree…** are explicitly separate proposed
  effects, not part of selecting or comparing branches. Offer only with a
  qualified mutation owner. Show host, checkout, current and requested refs,
  participating Agents and blockers. Refuse dirty/conflicted, occupied,
  unverified or in-use targets; revalidate before effect. No automatic stash,
  force, reset or retry. If unsupported, keep read-only navigation useful.
- Keep existing stage/unstage as exact fresh whole-file index actions where
  supported. Never offer them against an attributed edit, an arbitrary
  comparison or a read-only remote Review. Preserve existing command routes.

## One document, three perspectives

```text
  ui / checkout / src / Checkout.tsx                         atlas
  Source     Changes     Activity
             ───────
  This edit ▾        Main · turn 4                         As edited ▾
  − return <Legacy total={total} />;
  + return <Summary order={order} />;

  Earlier changes exist                           View full Git diff ›
```

- **Source**: latest authorized content, captured version or committed blob,
  always labelled. Preserve position switching sides; if no corresponding
  line exists, navigate to the containing hunk. Missing/deleted is not empty.
- **Changes**: offer only evidenced bases. This edit; this turn; since Session
  start; since last reviewed; Git HEAD ↔ index, index ↔ working tree, HEAD ↔
  working tree; commit comparison. Show old/new endpoints. If only a
  before-first-edit version exists, call it **Since first edit**, not **Since
  Session start**. Review markers bind exact versions, never just a path.
- **Activity**: ordered accesses, edits, moves and deletions, linked to the
  exact tool, job and conversation turn. A file from another Agent opens that
  Agent for inspection, not a new input recipient. Deleted temporary files
  retain only legitimately captured history.
- Example: 50 dirty lines predate Main. Main changes 3; a human then changes
  the same line. **This edit** shows Main's before/after pair, **Source**
  shows the current file, **Git** includes everything. Mark overlap as mixed;
  don't subtract line counts or reconstruct a fictional Agent-only end state.

### Version evidence and cost

Prefer already-authorized versions or immutable tool edit facts. Where absent,
capture bounded pre/post versions at the owning write boundary **only** under
an explicit observation/retention policy. Correlate exact preconditions,
operation result and observed version; a race or missing endpoint degrades to
a fact with uncertain net effect. Never silently keep a copy of every file read.

The Linux launch reader and standalone browser share `WorkspaceFiles::inspect_paths`
and `Edit::compare`. The native **c** check covers only observed local edits,
not arbitrary dirt. Up to 32 version reads per check; inaccessible, missing
or over-budget endpoints cannot establish a net change. When the read cap
leaves edits unchecked, mark the result partial. Native Recheck gives the
selected edit the first slot, then checks the remaining paths in order.
Don't combine versions from successive checks. A new observation invalidates
the prior check. No file contents enter the observation history.

Native file Activity compares each successful observed mutation against
the source preview's own version, not the last Changed check. The Files
worker reads once and prepares the display and version together. Refresh,
eviction and reader loss retire them together. A failed or remote preview
doesn't supply a local version. Show equality to the preimage, postimage,
both or neither; never manufacture a patch, infer who changed it later
or call an old preview the current disk state.

For an exact local edit, show independent old/new pairs from the
matched ToolRecord, not a reconstruction. Require a unique settled
call, the exact path and distinct known endpoints. For Batch use only
the observed one-based node, even under a failed parent. Omit details
beyond eight pairs or 2048 combined UTF-8 bytes per call or node.
Writes and ambiguous records never supply replacement text.

Start with bounded owner-memory review data and existing durable references.
Coalesce changed-path refresh, page long histories, fetch contents on demand
and invalidate derived data on loss of authority. Mark oversized, binary,
truncated, evicted and unobserved versions honestly. Resuming history does not
recover an uncaptured baseline. Longer-lived content retention, new journal
fields or format changes require a separate approved contract with expiry,
disclosure and deletion rules.

Implementation anchors: [Git contract](../../docs/GIT.md),
[scoped views](../workspace-views/README.md), [tools](../../docs/TOOLS.md),
[SDK](../../docs/SDK.md). Both native and browser views reuse
`aw_git::Repository::snapshot` and its bounded directory and blob reads,
not renderer shell commands. Native inspection is transient and restricted
to the exact launch checkout; comparison and live Files remain separate.
