Author: OpenAI, with @pvl
Owner: @pvl

# AW · The session workspace

**Open a folder to look around. Start a conversation when you're ready.
Follow the work wherever it goes.**

A Workspace is a body of work, not a checkout. A Session gives work a story;
an Agent does it. Files and Activity make that work inspectable. None of them
requires the user to understand the topology of the machines involved.

This is the product and interaction plan for native AW and the browser, not a
claim of shipping support or authorization to change runtime or storage formats.
[Delivery, dependencies and checks](TODO.md) · [Files and Git](FILES.md) ·
[Agents and Activity](ACTIVITY.md) · [Across machines](MACHINES.md).

## The experience in one minute

1. In `shop/ui`, open `aw w`. No model configured. Browse files, open a
   worktree and compare a branch. No chat, setup wizard or empty history item.
2. Pin a patch. Choose **Start here** on the checkout you want. Draft a request;
   nothing is sent until you send it. The patch stays open. No file was attached.
3. Main edits UI and API repositories. Tests creates a fixture in a temporary
   directory on `builder`. The collapsed Files row shows a count of changed
   files. Expand it to see where and by whom. Nothing moves under the pointer.
4. **Waiting for Tests · builder** opens the actual dependency. Peek at the
   command output, inspect the fixture, jump to the edit, then open Tests'
   conversation. Message Tests if authorized. Back restores your exact place.
5. The connection to `builder` drops. Local work continues. AW says what it
   cannot verify. Reconnect to the same work; never create another run.
6. Review only the Agent edits, then compare the whole dirty checkout. Return
   to the quiet conversation without closing your views or stopping a process.

## One shell, three questions

| Surface | Question | Primary affordance |
| --- | --- | --- |
| Conversation | What are we doing? | Read, ask, steer, interrupt |
| Files | What are we working with? | Browse, inspect source, review changes |
| Activity | What is happening or waiting? | Inspect a dependency, job, tool or event |

Sessions is a collapsible library and family tree, not a fourth dashboard.
**Now** is one line into Activity. Git enriches Files. Review is an arrangement
of existing views. Terminals, context, settings and help remain first-class
destinations in the palette and panes, not mandatory primary tabs.

### At rest

```text
  shop / ui                                         Files   Git   F1

  ╭────────────────────────────────────────────────────────────────╮
  │ Ask about your work…                                           │
  ╰────────────────────────────────────────────────────────────────╯
```

- Bare interactive `aw` stays conversation-first. The empty composer offers
  Files and Git directly, also through the palette. Either enters Workspace
  with the requested view focused; `/minimal` returns on the same Host.
- `aw workspace` / `aw w` with a directory and no prompt, resume or explicit
  layout opens **Files → All files**, focused on that directory. No forced
  onboarding. Respect explicit prompt, resume, named Workspace and layout
  choices. Don't reinterpret a positional prompt as a path.
- An explicitly opened browser Workspace uses the same empty state and its
  owner-admitted roots, not the browser computer's paths. No permitted root?
  Offer **Open a place** or **Request access** where available, not a fake
  empty folder. No new listener or implicit connection on native startup.
- No Agent yet: Conversation is a draft, Files is fully useful, Activity has no
  fictitious idle run. Entering, leaving, searching and pinning need no Session.
  [First-send boundary](FILES.md#before-the-first-message).

### In motion

```text
  shop ▾   Checkout redesign › Main                            atlas + 1 ▾

  Sessions          +   Conversation       Files  4       Activity  2
  ─────────────────     ────────────
  ▾ Checkout redesign   You
    ● Main              Update checkout and test the API.
    ├─ ● Frontend
    └─ ◐ Tests · builder
                        Main
                        The API now accepts the new total. Frontend is
  ▸ Release notes       updating the form while Tests runs the suite.
  ▸ SDK upgrade
                        ▸ Edited 2 files      +32 −8
                        ▸ Delegated to Tests                         builder

                        ◐ Waiting for Tests · builder · 1m 32s        View ›
                        ╭──────────────────────────────────────────────────╮
                        │ Message Main · atlas…                            │
                        ╰──────────────────────────────────────────────────╯
                          Model · Context                         Interrupt
```

- One title, one breadcrumb, one explicit input destination. Hide the local
  machine, single root, empty counts and redundant labels when unambiguous.
  A remote destination must remain identifiable even when the sidebar folds.
- Files counts distinct changed files in the stated scope, not hunks or tool
  calls. Activity counts distinct open work items, not every process, waiting
  Agent and Event describing the same Job. Selecting a badge opens its exact
  filtered set. Never imply a complete zero during loading or partial visibility.
- Keep a stable reading anchor. Live output follows only at the end or on
  **Follow**. Offscreen updates collect behind **New activity**. No jumping to
  the last file an Agent touched, automatic tab creation or focus theft.

### Going deeper

```text
  Sessions          Conversation · Main            Checkout.tsx · Frontend
  ─────────────     ───────────────────────────    Source   Changes   Activity
  ▾ Checkout        …                              ──────────────────────────
    ● Main          ▸ Edited Checkout.tsx          − return <Legacy … />;
    ├─ ● Frontend                                  + return <Summary … />;
    └─ ◐ Tests
                                                   cargo test · builder
                                                   ──────────────────────────
                    ◐ Waiting for Tests            orders::refund … ok
                    Message Main · atlas…          payment::retry …
```

| Gesture | Behaviour |
| --- | --- |
| Open | Navigate in the originating group; Back restores the previous view. |
| Peek | Temporary read-only preview. Escape returns to the invoking row. |
| Pin | Keep that exact document, Agent or Job; opening another cannot replace it. |
| Follow | Opt a view into following a specific subject or Workspace location. |
| Act | A named operation against the displayed target; never a side effect of inspection. |

Use existing File and Review preview slots, tab IDs, split limits and focus
rules. A pin fixes identity, not time: a live file can update; an immutable
Review cannot. Moving a view doesn't retarget it. Closing one never cancels
work. Preserve find, scroll, selected line/hunk, expanded ancestors, filters,
draft and caret per view or recipient while authorized. Revalidate on return;
a dead reference stays unavailable, never opens a namesake.

**F1 / command palette** finds authorized objects and actions together. Search
`Checkout` → file, Session, branch; `agent:Tests`, `job:running`,
`machine:builder` narrow results. Show kind, owner or place only as needed to
disambiguate. Search current authorized indexes first; wider remote search is
explicit, bounded and cancellable. Don't index secrets or surface stale matches.
Expose the same verbs via keyboard, pointer and touch; keep existing Sessions
activation vs read-only shortcuts and Review chords. No new shortcut layer
that intercepts terminal input.

## Presentation rules

- Wide: collapsible tree, reading column, optional inspector or split. At
  105×32 fold companions into tabs; at 80×24 keep one focused pane. On a
  narrow browser use a navigation stack and Back. Folding preserves ratios,
  pinned identity and running PTYs. No shell on opening an empty Review slot.
- Use type, indentation and whitespace before boxes. One accent for selection;
  text + shape for working, waiting, attention, unavailable and done. Reserve
  warnings for actual intervention. Relative times expand to exact timestamps.
- Prioritize recipient, destination, pending approval and uncertainty over
  decorative counts at small widths. Stable focus order, visible focus,
  accessible names and equivalent no-colour and reduced-motion presentation.
  Announce state transitions, not each token, timer tick or log line.
- Distinguish loading, empty, unavailable, denied, stale, partial and unknown.
  Each offers the next valid action, or an honest explanation. No model setup
  error in place of a file, and no empty success in place of a missing host.

## Architectural boundaries

- Keep [Domain → Workspace → Session](../../docs/DOMAIN-MODEL.md). Project is
  the existing Workspace-backed view. A Place is a presentation grouping of
  authorized locations, not a policy owner. An Agent family follows delegation,
  not Git branches, history forks, process trees or Sandbox derivation.
- Compose the existing [Workspace](../../docs/WORKSPACE.md) and
  [browser](../../docs/BROWSER-WORKSPACE.md) on their current owners. Share
  object identities, actions, availability, counts and projection semantics;
  render natively on each surface. No second runtime, scheduler, permission
  database, global transcript or global timeline.
- Keep human inspection, Agent execution, context disclosure and authority to
  control separate. A label, saved path, layout, event, deep link or selected
  machine is never a grant. Review exact bindings at effect admission.
- Reuse bounded workers and immutable owner snapshots. Requests carry exact
  source, binding, view identity, generation and deadline. Discard late results;
  retire protected-derived state on loss of access. Never block input on Git,
  a directory walk, a peer, or model setup.
- Preserve supported saved layouts and familiar entry points. Group Files/Git
  visually without collapsing their capabilities. Full Workspace is not a new
  dependency of minimal, stateless, compatibility or core-only builds.
