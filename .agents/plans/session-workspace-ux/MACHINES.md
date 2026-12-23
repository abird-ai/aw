# Across machines · one Workspace, explicit destinations

[Overview](README.md) · [Files](FILES.md) · [Activity](ACTIVITY.md) ·
[Delivery](TODO.md)

**Make the connection invisible, not the destination.** Don't ask someone to
navigate a network to find their work. Do tell them where an action goes,
where a result came from and when knowledge is incomplete.

## What the user sees

| Situation | Smallest clear presentation |
| --- | --- |
| Working only on this local host | No machine picker in the reading column. Location available in details. |
| Viewing one remote Workspace | One persistent `On: builder ▾` in the header. No repeated badges on every line. |
| A local conversation inspects a remote file | `orders.rs · builder` on the document. Composer still says `Message Main · atlas`. |
| An Agent works across hosts | `atlas + 2 ▾` on the Session. Name the machine at each boundary: Agent row, place, job, handoff or exception. |
| Two copies of the same path | Always show both machine and checkout. Expand for exact Workspace, source, path, ref and version. |
| A consequential action | Name recipient, machine and resource at the point of action. A remote or mismatched destination may not truncate away. |
| Some information is unavailable | Localized explanation and next action. No global blocking spinner, red banner for healthy peers or stale green status. |

In a browser, **here** means the serving AW owner when authorized, not the
laptop running the browser. Prefer a concrete machine name when that difference
matters. Transport routes, endpoint addresses and peer IDs belong in Details.

## Find a session, not a server

```text
  Sessions                                                    + New
  All workspaces ▾     All machines ▾       Search sessions…

  Needs you
    Release candidate          Approve publish step          builder

  Active
  ▾ Checkout redesign          3 agents · 4 changes          atlas + 1
    ● Main                     Reviewing changes            atlas
    ├─ ● Frontend              Editing Summary.tsx          atlas
    └─ ◐ Tests                 Waiting for cargo test       builder
    SDK cleanup                Running checks               studio

  Recent
    API design                 Yesterday                    atlas
```

- Open the library in the current Domain. Offer current Workspace, all
  authorized Workspaces, machine, state, recent and pinned filters. Across
  Domains require explicit scope selection; don't infer visibility from
  membership, pairing, shared names or a connection. Search only visible work.
- A machine filter matches ownership or known participation; indicate a match
  through a child or job. Filtering the library never changes a Workspace
  lens, hides the rest of an opened family or selects where a prompt will run.
- Show a family once when its authorized lineage is available. A delegated
  child may also be found directly in its owning Workspace. Resolve both
  references to one exact child. If the parent isn't visible, show an
  independently authorized child without leaking its parent. No duplicate
  counts or invented linkage for two similar titles.
- Opening a row loads available local content immediately and resolves peers
  independently. Preserve selection as pages arrive. Summaries are authorized
  projections, not a background fetch of every transcript and worktree.
  If a peer cannot answer, mark coverage incomplete, not **0 sessions**.
- From a family, select a remote child just like a local one. Keep the return
  breadcrumb and pinned documents. **Open owning Workspace** is a separate
  navigation action; no need to switch Workspaces to inspect the child.

## Three controls that must not be confused

| Control | Changes | Never changes |
| --- | --- | --- |
| **All machines / Filter** | Rows included in the current query | Execution, bindings, other panes |
| **On: …** | Workspace lens: unpinned followers and proposed defaults for *new* work | Existing draft destination, Agent, job, PTY or pin |
| **Run on / Message / Start here** | A named new operation or recipient after admission | Ownership or history of existing work |

The scope chip in a Session (e.g. `atlas + 1`) shows **where this work is**.
It opens the participation sheet below. It isn't the **On** picker. In a
single-host Workspace these controls reduce to one location affordance with
labelled actions. Don't expose three selectors permanently.

```text
  Checkout redesign · Where work is happening

  atlas       Main, Frontend      ui / checkout · 2 files        Open ›
                                  api / main · 1 file
  builder     Tests               cargo test · 1m 32s             Open ›
                                  Temporary · 1 file

  Show only builder         Browse on builder         View all activity
```

Select a row to inspect just that work in place. **Show only** filters the
current projection, with a removable chip. **Browse on** moves Workspace
followers. Neither commandeers the composer. The header reflects participating
machines, not every connected machine; count only disclosable locations.

### Watch one Agent cross a machine boundary

A remote tool call isn't necessarily delegation. Main can stay on `atlas`
while an admitted command runs on `builder`. Show the change right where the
work appears, without switching the user's tree, terminal or input target:

```text
  Main · atlas
  ▸ Edited src/orders.rs                                     +12 −3
  ▸ Ran checks on builder                            api · 1m 32s
    ✓ 48 passed                                      View output ›

  Message Main · atlas…
```

During the run **Now** reads `Main · testing on builder`. Expand the call to
see caller, executor, actual source/revision and result. Group consecutive
calls at the same place, but keep the host on an isolated row, search result
or copied reference when disclosable. After completion the quiet composer
returns; the call retains its provenance. Only a real delegation creates a
child in Sessions. If a remote tool isn't supported, don't impersonate it by
running locally, silently spawning a second Agent or forwarding a shell.

## Bring another machine into view

1. **Add place → On another machine** lists owner-admitted sources with their
   permitted surfaces, e.g. `builder · Files, Git · read only`. Previously
   authorized places should take a single selection to open.
2. For a new connection, use the existing explicit owner pairing/admission
   path. Verify the intended peer and Workspace, requested rights and duration.
   Where setup is owner-only, explain the next owner action. No discovery scan,
   implicit listener or browser prompt for a machine secret.
3. Choose a permitted Workspace and root/worktree, not an arbitrary remote
   absolute path. Show the resulting place alongside local ones. No Session,
   remote shell, code transfer or remote Agent is created by opening it.
4. **Pin** keeps the document across lens changes. **Remove from view** closes
   a presentation, not a grant. **Disconnect**, **Revoke access** and **Stop
   work** are different actions with separate ownership and effects.

A second machine should not force the user to create a Fleet. A person may
browse three independent admitted folders, have a delegated child on another
host, or intentionally maintain a cross-host Workspace. These are different
operations presented through the same Files, Activity and Session views.

## What a cross-host Workspace looks like

```text
  Engineering / Shop ▾                      On: All members ▾
  Files    Git                              2 available · 1 unbound

  ▾ atlas        ui               feature/checkout    2 changed
    ▾ src
      Checkout.tsx
  ▾ builder      api              main                1 changed
    ▾ src
      orders.rs
  ▸ studio       No folder bound                       Bind…

  Pinned:  config.toml · atlas          config.toml · builder
```

- **Hosted Workspace:** one Workspace authority, possibly several explicitly
  opened human places. An Agent can act only through its captured source and
  execution bindings. A remote reader does not create a writable mount.
- **Delegation:** Main in Shop delegates Tests to `builder`. Where supported,
  the remote node resolves a stable PeerWorkspace and owns Tests' Session.
  Shop retains its exact `RemoteSessionRef`. The UI follows the relationship,
  not a copied transcript. A handoff shows the task, target and approved
  inputs; only explicitly returnable results come back. Never assume identical
  files, histories, provider accounts or credentials on the two machines.
- **Fleet Workspace:** one virtual Workspace with one authoritative history
  per Session. In Workspace settings select an existing authorized Fleet;
  review each member's exact Workspace/root mapping, default placement and
  capability. Example: `atlas → /work/shop/ui`, `builder → /srv/shop/api`,
  `studio → Unbound`. Save via the existing authority, where supported. Never
  guess mappings by path suffix, repo URL or nearest available member.
- **All members** gives machine-rooted Files and a compact Git list of
  checkout, branch, HEAD, status and freshness per member. Drilling down to
  **On: builder** switches only followers to that binding. Back restores
  expansion. The same relative path may be open twice beside a pinned Review.
  A cross-host comparison requires independent permission for both inputs and
  the comparison surface; it is not a copy, sync, merge or checkout.
- **Session Files** normally groups by place with machine labels, unlike the
  all-member inventory. It follows the family, including authorized temporary
  paths on participating machines. The activity timeline links directly to
  those files even if a different Workspace lens is selected.

## How work actually moves

**New conversation** in an aggregate view proposes one concrete eligible
destination or asks the user to choose. Never interpret **All members** as a
broadcast. Show the proposed destination on the draft. A Fleet-owned Session
stays in the Fleet Workspace even for one-member placement; a hosted remote
Session remains in its owning Workspace. Don't present a view-only member as
an executable destination.

**Continue elsewhere…** creates a new linked Session with an explicit review
of origin, destination, allowed context and disclosures. No silent migration
or automatic copying of local edits. If a test needs the new checkout on a
different machine, show which source/version the job will actually use.
Without a verified transfer or matching version say **Different revision** or
**Not verified**. Offer permitted handoff actions only; never imply tests on
another checkout validated the current patch.

**Run on several…** is a distinct, explicitly scoped operation, where supported:

```text
  Run checks · 2 selected                       Require all selected
  ✓ atlas       ui @ 4ac…                       ready
  ✓ builder     api @ 87d…                      ready
    studio      unbound                         unavailable
                                      Cancel    Run on 2 machines
```

- Preview exact members, bindings, operation and completion policy. Resolve
  selectors before admission. Recheck capability, membership revision, target
  version and execution lease for each; a changed selection needs review.
  Pin the admitted set. Later Fleet changes affect future proposals only.
- One parent conversation, one operation with per-member attempts and
  outcomes. A machine run is not a conversation unless delegation actually
  created one. Show `1 passed · 1 unknown` with drill-down; don't claim global
  success, atomicity or rollback. An unavailable member never silently drops
  out of a required set. No implicit retry, rerouting or live broadcast shell.
- Keep tool host, execution owner, inference executor, account, payer and
  custody separate. A file on `builder` doesn't move inference there. A
  terminal or preview must identify its actual machine and capability. Never
  treat a peer's localhost as the browser's or launch a PTY on failure.

## A dropped link is not a stopped Agent

| Observation | Surface | Recovery |
| --- | --- | --- |
| Inventory still loading | Stable placeholder in that group; local content works | Bounded per-source load; cancel superseded requests |
| Transport failed or freshness elapsed | **Unavailable · last checked …** if disclosable; hide protected content and controls | Explicit refresh of the same target within valid authority |
| Grant expired, denied, revoked or source replaced | Retire affected view/derived data; generic label when necessary | New authorized selection, never a namesake or Local fallback |
| Action submitted, reply lost | **Outcome unknown · Inspect** on that exact operation | Resolve owner receipt/status; no new send, cancel or run |
| One member failed or results are missing | Member-specific outcome and partial parent | Inspect each remaining result; no fabricated completion |
| Matching source restored | Resume only freshly authorized reads, retain valid view identity | Reconcile bounded cursors/gaps before live status; no effect replay |

Use the existing protected-reader deadlines, measured from request submission
and capped by grant expiry. Stale or denied data includes labels, rows, search,
selection, cached patches, derived counts, preview text and tooltips. Late
replies cannot restore it. A retained Review refreshes its exact snapshot,
not a new diff. Keep unrelated drafts, PTYs and authorized sources intact.
Clear protected draft attachments on loss of authority; never redirect drafts.
The navigation shell may survive, not a private offline transcript cache.

## Implementation boundary

- Follow [Domain model](../../docs/DOMAIN-MODEL.md), [Fleets](../../docs/FLEETS.md),
  [AwNet](../../docs/AWNET.md) and [qualified remote reader semantics](../workspace-views/REMOTE-DEVICE-TRUST.md).
  Use stable machine/source, Domain, Workspace, Store, Session and branch
  identities as applicable, plus exact binding/authority generations. Opaque
  browser handles, not caller-provided paths, secrets, routes or ambient grants.
- Reuse `aw-store` Workspace/target, Fleet operation and remote-reference
  owners and `src/awnet/` registry, reader, session, control and dispatch
  adapters. A reference with unresolved remote IDs remains pending. Deduplicate
  resolved identities, not aliases. Bound fan-out; slow peers cannot stall UI.
- Existing protected reads and some typed control paths are **not** a complete
  interactive Fleet Workspace. Native startup currently refuses the aggregate
  Workspace. Replace the refusal only for a supported, tested read path;
  independently admit each control. Never bypass it with a local root.
- Jobs, Events and subscriptions remain source-owned. Keep per-store order,
  cursors and explicit gaps. A remote job can be displayed beside a local
  Agent without supporting cross-store wake or control. No new transport,
  distributed transaction, replica, grant or durable format is implied here.
