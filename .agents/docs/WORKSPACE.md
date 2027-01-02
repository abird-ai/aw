# Native Agent and Workspace

## Native surfaces

- `aw`: headerless fullscreen Agent. The shell owns its scrollback, aw owns
  the conversation and each child terminal owns its own grid. See
  [terminal modes and exit behavior](CLI.md#native-terminal-modes).
- Bare `aw w` / `aw workspace` focuses **Files → All files** in the launch
  directory. File previews need neither a model nor a working provider key.
  Browsing and an empty Resume picker leave missing SQLite history absent.
  Explicit prompts, resume targets, named Workspaces and layout files keep
  their launch behavior.
- **Enter** opens a folder or previews a file or Git change. A wide sidebar
  keeps focus. A folded sidebar shows the preview; a delayed Git result only
  takes focus if its row is still selected. **Esc** from an unpinned, unzoomed
  preview focuses the matching navigator in its container without clearing
  filters. **Pin** keeps the document open without attaching it to a message
  or changing the Agent's root.
- Before the first turn, press `s` or click **Start here** in Files or Git
  Changes to focus the unsent draft in the local launch folder. The folder
  must match the Agent’s current execution binding. **Start here** checks
  the physical folder and, for Git, the checkout. A fresh local Agent
  rechecks the folder before startup. If it was replaced at the same path,
  reopen the Workspace. Other checkouts, remote roots and historical
  comparisons remain browse-only. This action creates no attachment or
  Session.
- `Alt+W` focuses the main view. Choose **Conversation** to draft. Without a
  model, Send opens Connections and keeps the text unsent. After connecting,
  review the draft and send again.
- `/workspace` or `/tui workspace` opens the multi-pane surface on the same
  Host. `/files`, `/git`, `/activity` and `/dashboard` go directly to a view.
  `/minimal` returns to the configured Agent presentation.
- **Dashboard → Overview** keeps the composer and transcript beside current
  or latest turn tools and the [Agent's progress report](#agent-progress).
  Small screens stack the summary and progress bar above the transcript.
  **F1 → >Now** opens the foreground inspector. In Activity, press
  **w** or click **Now** to switch between Now and history. **Esc**
  returns to the originating tab if it still shows the same view.
  Now keeps up to 32 calls, preferring running calls. A local Job operation
  or a child's first Turn can show a wait only while its admitted operation
  is pending. A requested timeout alone isn't evidence of waiting.
  Check the Agent’s tool mode and site here. Local **Working in** and
  a separate tool root (when different) describe the Agent, not the
  focused Files folder, the shell’s current directory or a grant.
  History covers up to 64 recent turns / 128 recorded tools on this branch.
- In **Activity**, press **f** or click the filter to switch between All and
  Problems. A completed turn can include a failed, denied or interrupted tool.
  Use **↑/↓** then **Enter**, or click a turn number or recorded tool status.
  Conversation opens at the prompt or matching tool heading. If the heading
  is missing or ambiguous, it opens the turn instead. Hidden output stays
  hidden. **Esc** returns to the selected row; **i** returns to the composer.
  Inspection never changes the writer or draft or acknowledges an effect.
- In **All**, **Problems** or a file's Activity, select a turn or tool
  and press **b**, or click **Jobs for Turn …**. Only **All** defaults to
  the last turn. The idle local SQLite owner checks published Process or
  Graph roots for the **whole turn**, not just that file or tool. A Batch
  node can appear in file history without a published root.
  While the owner is busy, Activity stays readable but no Job check is
  queued. Select the intended turn and press **b** once the owner is idle.
  **↑/↓** scroll the eight-root page. **n** or **Next page** asks
  the same owner for the next page when available. **b** checks the first
  page again; **Enter** opens the turn. An unknown outcome can be settled
  or outstanding. **Depends on** shows the Graph rule, for example
  `1: ok or (2: fail and 3: terminal)`. The numbers identify nodes.
  **Complete** means ok or unchanged with neither more nor incomplete;
  **terminal** accepts any settled result. A join waits for all its inputs,
  even across **or**. **Awaiting results from** lists only unfinished
  inputs at the last check. A met or unmet condition is the owner's
  predicate result, not proof of launch, skip or permission.
  Process records distinguish exit, stop and observed output bytes.
  Owner retention counters may be unavailable; they never imply EOF.
  **Esc** from Jobs restores the filter, selected turn or tool and scroll
  position in the same history. No log read, ACK, cancellation or model call.
  Unavailable means the check failed, not that the turn had no Jobs.
- On Linux, Activity shows resolved paths below matching local `ls`, `read`,
  `edit` and `write` calls after a Workspace prompt. Successful Batch nodes
  include the Job and node number, even when another node failed. Click
  a path to follow its parent tool in Conversation. Keyboard navigation
  stops once per tool. Activity shows up to 128 file observations.
- In the matching Linux Files folder, **f** switches between **All files**
  and **Touched**. **/** filters the observed paths without searching
  the disk. **Enter** previews a file or lists the selected directory
  in All files. Listing a directory doesn't count as reading its children.
  Touched shows the latest operation, age and Actor per path, not a diff.
- With Explorer focused, **Alt+1** opens Sessions, **Alt+2** Files and
  **Alt+3** Git. Returning to the same Files pane keeps completed
  filters and selections. Switching away discards pending Files results.
  Press **c** to retry an interrupted comparison. Reconnecting the reader
  or restoring a layout resets its navigation state.
- In that same Files pane, **c** opens or rechecks **Changed**. The
  background reader checks up to 32 observed edits against the file bytes
  at inspection time, not against Git or a cached preview. **Changed**
  matches a continuous edit chain and differs from its first preimage.
  **Other** means mixed or different bytes. **Edited ?** means the
  difference is unavailable, not that a file was created or deleted.
  If the check is partial, select an **Edited ?** row and press **c**.
  The selected edit gets the first of the 32 reads. Another file may
  become unchecked. The selection follows the file if it still appears.
  Restored files stay in Touched. **f** returns there; **t** returns to
  All files. **Refresh** in a File tab reloads its preview.
- With an observed file focused, press **a** or click **Activity** to see
  just its calls. Select a tool with **↑** or **↓** and press **Enter** to
  see it in Conversation. **Esc** returns to Activity, then to the same
  file. **f** leaves the file filter and shows all recent Activity.
  For a small exact edit, **Replace** and **With** show the recorded
  text pairs, not a full-file diff. A Batch shows only the matching node.
  Each observed edit or write compares the held preview with that
  call's before and after bytes. **Before unknown** is not evidence of
  file creation. This compares the full text loaded for the preview,
  even if only the first 8192 lines are displayed. It never reopens the
  path. Return to the file and press **Ctrl+R** for a new preview, or use
  **Changed** for a separate check of the working set.
  A File banner compares the held preview to the same Changed check.
  File observations need the original Agent, branch and local Files reader.
  A resumed Agent can match an already open additional folder at its exact
  root. A parent folder, a matching path on another machine or a reconnected
  reader cannot substitute. No shell effects, late background work or
  restored history.
- In Git → Changes, **Enter** opens the selected diff. When the same path
  has both staged and unstaged changes, **o** opens the other diff. **H**
  previews the corresponding file at HEAD when available. Neither changes
  the index or working tree.
- In a focused Git diff, **[** and **]** go to the previous and next hunk.
  The counter wraps and tracks the selected hunk even if several fit on
  screen. The buttons and F1 commands use the same selection. **+ / −**
  count displayed additions and removals; **Partial** means the Review
  is truncated. Press **r** or click **Reviewed** to mark that exact
  snapshot locally. This neither stages a change nor approves a tool.
- **Dashboard → Code review** arranges the group's existing Conversation,
  Diff and terminal views. No separate Review tab, automatic layout change
  or shell launch. Empty slots lead to Git or the terminal picker.
- `Ctrl+K R` toggles this preset; `Ctrl+K A/D/T` selects a tile. `Ctrl+K Z`
  maximizes/restores. In a focused terminal use `F1` instead of child chords.
  Drag dividers or search for Resize in the palette. Open a preview to pin
  that same document. Restore returns to the previous focus.
- The wide preset keeps Conversation left and Diff above Terminal right. At 105×32 the
  sidebar stays and tabs switch folded companions. At 80×24 only the focused
  pane is shown (`Alt+E` sidebar, `Alt+W` main). Geometry adapts to available
  cells; folding doesn't close tabs, overwrite split ratios, or zero-size PTYs.
- **Sessions** (`/sessions` on SQLite, or `F1 → Sessions`) shows the tree.
  **Enter** on a title folds it. Choose **Main** or a fork to activate it;
  `o` on a branch opens a read-only view. Even a single branch has its
  own row. Child agents nest under their parents. Search reveals matches
  without discarding folds. Use **+ New**, `/` to filter, `t` to switch
  Tree/List or `r` for recent tabs.
- Above Conversation, **Subagents** lists the direct parent and children
  of the active Session. **Inspect Main** opens a read-only branch; **Esc**
  returns to the original draft. Only **Resume Main** requests a writer
  switch. Narrow panes drop Resume first. Use Sessions for other branches.
- **F1 → &** searches the current Agent, its direct parent and visible
  descendants in the saved local Session list. Narrow by title or ID;
  results stop at 24. Recorded child status is not live Job state. The
  search does not follow archived, autonomous or missing intermediaries.
  Use **Ctrl+O** on an Agent or Session result to inspect read-only even
  while the writer is busy. In a saved local read-only tab, press **&**
  to search from that Agent instead. **Esc** walks back through inspections
  to the original view and draft. **Enter** still requests focus or activation.
- **Command Center** (`/center`, Workspace `Ctrl+K C`) is global, not a
  per-conversation Dashboard. **Tab** switches Sessions, Automations and
  Machines; **←/→** changes views; **Esc** returns to the same workspace.
  Use **List** or **Board** to see current work and saved sessions.
  **/** or **Ctrl+F** filters by title, folder or branch, including forks.
  **Enter** applies the filter; **Esc** cancels editing or clears a filter.
  The filter follows List, Board and Watch. Automations → History searches
  only automation sessions. With a card selected, **Enter** focuses the
  current conversation or opens another read-only; `r` requests a writer
  switch subject to draft and owner checks. A child's **Run recorded** label
  reports the saved state, not evidence of a live Job.
- **Branch drafts** stay in this native Workspace only. Resume, New, Switch
  and Fork keep up to four inactive saved-branch editors, including caret
  and undo. Search **draft** in Command Center to find the current and
  parked editors by label, without searching their contents. Resume the
  exact branch to continue; inspecting it never reveals its unsent text.
  **Esc** from a branch inspected from Conversation returns to the original
  draft if its owner and branch still match. Unsaved or rejected input
  must be resolved before changing branches. Finish or clear other drafts
  before leaving Workspace for the Agent or connection setup. **Quit and
  Discard All Drafts** also discards inactive drafts.
- With a remote Agents reader, press `m` in Command Center → Sessions.
  **Filter sessions by machine** lists local work and eligible sources,
  separately from opening Files/Git in Machines. Choose a source to read
  its recent branches. **/** searches titles and branches; **F5** rechecks
  access. **Enter** inspects a branch without moving the writer or terminal.
  When inspecting from the composer via Command Center or F1, **Esc**
  retraces the inspected tabs to the draft. Read-only tabs stay pinned.
- **Watch** remembers exact branches across restarts. **Space** or ☆ toggles
  the branch shown on a card. To watch a different fork without activating
  it, select its row in **Sessions** and press `w`. ★ marks watched rows.
  Open Command Center and press **←** from List to see Watch; **Space**
  removes the selected branch. Only visible regular sessions count. Archiving
  hides a star; restoring brings it back. A missing fork never falls back to
  Main. Native config stores up to 128 `[[workspace_watch]]` entries (Store,
  actor, Session and branch IDs only). Watching grants no access and starts
  no work.
- The header separates the focused **View** from **Agent tools**. A
  single shared local root keeps the normal project title. With multiple
  machines or distinct roots, compare the displayed folder or checkout
  with the Agent's configured tool site. A pinned Review follows its own
  checkout, not the current Git navigator. A terminal shows its launch
  directory; the PTY footer identifies the shell and site.
- Click **Remote view ▾** to inspect that exact view in Machines. A remote
  Agent tab identifies its machine, not a guessed checkout. An unavailable
  remote view shows no old path or active shortcut. On short screens the
  location replaces the project title rather than reducing the pane height.
- **Machines** (`/machines`) groups views by configured target, not by
  display name. **↑/↓** or click a machine name to select it. **←/→**
  chooses a view; **Enter** or click a view label to open it. **Esc**
  returns without opening a view. Local **Files** and **Git** use the
  launch folder, not the last remote source or another worktree.
- Remote cards show the time left and only offer granted **Files**, **Git**
  and **Agents** readers. Numbers distinguish same-name grants, not durable
  IDs. Expired grants have no actions. Opening a reader rechecks access
  without changing Agent execution, the draft or terminal placement.
- Select a machine to inspect permissions. **Not granted** means the view
  is outside this grant; **Not checked** means no request yet. **←/→**
  selects a granted view for a recovery hint. The last check or read and
  its age follow that grant and view across inline switches in this process.
  A past success does not imply current connectivity or fresh content.
  Browsing never probes, retries or renews a grant. In the command palette,
  use **@ Files** to search a remote folder. General queries stay local.
- **↩** returns to an open remote view. Press **←** from the first reader
  to reach the last shortcut, then **Enter**, or click the shortcut.
  Folder and Git return to the original navigator; File, Review and Agent
  select the existing tab in its own group. Only fresh views are offered.
  A closed, replaced or stale view never falls back to opening a new one.
  Returning does not request a refresh; visible Agent views resume their
  normal refresh cadence.
- **Archive** is separate: `F1 → Archive` or `a` in Sessions. `Space` selects
  rows. `Delete` archives in Sessions and restores in Archive. **‹ Back**
  returns to the original list and filter. Archives are excluded from
  ordinary session suggestions and searches.
- Prompts have an accent marker; answers use hanging bullets. Tool rows retain
  factual status, bounded details and text labels. The shared neutral editor
  grows to five wrapped rows. The stock footer gives up secondary fields before
  clipping essential state. `/theme light|dark|auto` changes presentation only.

Presentation settings are shared and persisted in `[ui]`: **theme** (`system`/`auto` by default, or explicit `light` / `dark`), TUI mode, standalone-Agent editor/output padding, separate Workspace editor/output padding, autocomplete maximum, typed `status_lines` with independent left/right item groups and explicit `above-composer` / `below-composer` / `fullscreen-status` placement, performance-extension enablement, optional TTFT/waterfall, visible thinking activity, and tool-call detail. Native `system` mode leaves terminal foreground/background ownership with `Color::Reset`; semantic surfaces use terminal/ANSI colors rather than guessed fixed RGB. `COLORFGBG` is a best-effort light/dark hint for paired editor colors and syntax. Status items include Agent, Model, Provider, Effort, SessionTps, Directory, Branch, Tools, Session and State; defaults and custom rows use the same renderer. Exact historical default shapes migrate, arbitrary custom left/right layouts do not. `/think instant|low|med|high|xhigh|max` changes typed provider-native reasoning effort for subsequent calls; provider-private reasoning remains hidden and only safe activity/timing projection is shown.

While a turn is live, **F6** toggles thinking activity and **F7** toggles typed tool details. Owned Agent Inline and Fullscreen reproject the current frame immediately. Scrollback stops emitting new detail immediately and changes its live reserved-viewport projection to compact hidden labels; already-committed terminal scrollback is never retroactively erased. These toggles never cancel or alter model/tool execution. Ctrl-C remains cooperative cancellation. Provider-private reasoning is never exposed: Thinking is a safe activity/timing projection only. When no visible delta exists and therefore TTFT is unavailable, the settled UI uses measured turn elapsed time for the safe Thinking duration instead of silently omitting the Thinking row.

Conversation projection treats `Turn.answer` as the authoritative visible assistant result and `context_messages` as a richer trace. Intermediate assistant/tool trace is rendered in order, but if a restored/partial trace does not contain the terminal assistant answer, inline and fullscreen append the bounded/sanitized authoritative `Turn.answer` exactly once. A non-completed turn with no visible answer renders its bounded safe error/status instead of leaving an unexplained blank gap; a supposedly completed turn with no visible assistant result renders an explicit warning. This is presentation recovery only and never fabricates provider output.

## Workspace implementation ownership

Workspace keeps one authoritative `Ui` state machine, but the implementation is partitioned by responsibility rather than concentrated in one monolithic reducer:

```text
src/workspace/ui.rs                  application façade, view-model types, construction,
                                     core layout/navigation state, typed projections, tests
src/workspace/ui/chrome.rs           navigation, single sidebar and contextual controls
src/workspace/ui/chrome/dashboard.rs conversation overview and preset switch
src/workspace/ui/center.rs           global sessions, schedules, history and machines
src/workspace/ui/commands.rs         resolved human command execution
src/workspace/ui/interaction.rs      keyboard/mouse/search/palette/composer/viewport interaction
src/workspace/ui/async_work.rs       bounded Files/search/highlight/background coordination
src/workspace/ui/render.rs           visible-row projection, drawing and exact hit geometry
```

These are child implementation modules of the same Rust `Ui` type, not parallel controllers. They reuse the existing owner, shared `tui::composer::Interaction`, palette/session/tab seams and bounded background executor. No partition owns an independent state store, worker pool, slash registry, Agent engine, provider dispatch path or authorization boundary.

The split is guarded by `cargo test --locked -p aw-workspace`, which checks method ownership and prevents the heavy command/input/async/render reducers from drifting back into the façade. Historical Workspace source checkers inspect the logical source set across the façade and these four partitions so their behavioral assertions remain valid after the move.

See [accepted history](../archive/2026-q4/plans/phases-0-68-source-checkpoint-2026-10-18.md).

## Layout and surfaces

Files/Git/Sessions remain the only navigator kinds. The current default orders them **Sessions / Files / Git**, uses a 22.5% Explorer split, and keeps Agent + Activity in the initial content group. Files and Sessions both expose Tree/List projection; Session tree mode nests every durable branch/fork beneath its Session, while Files loads directories lazily as the user expands them. Git exposes Changes/Worktrees/Branches and Tree/List projection for changes; change groups such as Staged/Unstaged/Untracked/Conflicts can be folded independently. Opening an existing worktree changes only that Git pane's human review context. Every content group accepts Conversation, read-only AgentView, SessionTree, Activity, File, Diff, Terminal, Settings and Help. `aw-workspace::Target` stores bounded opaque IDs for review/terminal references, not an executable command, provider key, root grant or live process. File and Diff each have a separate compatible unpinned preview slot; neither can replace a terminal/conversation/pinned view.

Moving a tab preserves its ID/resource. Hiding/closing terminal tabs does not terminate the process. Layout load restores structure, but unknown old resource IDs are unavailable; it never silently launches a shell or stages a diff. Existing private root-bound opt-in layout save/load, eight-pane/32-tab/two-navigators-per-kind constraints and responsive focused-pane fallback remain.

## Finding automated work

- **Automations** (`/automations`) → **Rules** lists the current user's
  pipeline schedules, grouped by upcoming/paused. **F5** refreshes.
  Select a rule and press **Enter** or click the card to review **Pause**
  or **Resume**. **Y** confirms a fully visible review; **Esc** cancels.
  The owner checks the exact actor, Store, restore generation, rule ID,
  generation and due time. A conflict refreshes the list without retrying.
- Pausing does not cancel admitted work. Resuming keeps a future deadline
  or waits one interval after a missed deadline. Neither action reads the
  pipeline input or starts a scheduler. Cadence, overlap, binding and input
  are fixed at definition; use [`aw schedule define`](CLI.md#phase-67-governed-schedules)
  for a different rule.
- **History**, **Sessions → #automation**, `F1 → #automation` or
  `F1 → Automation history` shows automated sessions.
  Add search terms after the tag. The standalone `/resume` picker accepts
  the same filter. Ordinary lists and searches omit these results.
- This is a derived library tag, not a new session type. It includes the
  existing autonomous-operation group and, with pipelines, the caller's
  [scheduled work](CLI.md#phase-67-governed-schedules) when the first
  journaled turn is linked to an actual scheduled Agent step. A later
  scheduled turn, notification or matching title does not establish origin.
- The original session, branches, authorized history and retained tool
  results remain in place. This does not add raw terminal capture, expand
  retention, or change explicit ID lookup or `aw session list`.

## Read-only Agent views

In Sessions, select a saved branch and press `o`, or choose **Open read-only
Agent view** in the Workspace palette. **Ctrl+O** inspects the selected
Session or Agent result. Enter keeps its existing activation behavior. A read-only tab has no composer: opening, splitting, moving or closing
it preserves the current Agent and its draft/caret. Existing group actions let
two differently targeted views sit side by side, with independent scroll,
follow-end, find and selection state. Opening the same target in the same group
selects its existing tab; another group may hold a separate view of it.

A saved view pins exact Store, Session and branch IDs; titles and branch names
are labels. The local reader checks saved-history access and exact Agent
View. Tabs use that Agent's title, not the shared history label in the
resume picker. [Title commands](CLI.md#rename-a-local-agent) retain the
displayed selection and revision. Reading grants no execution. An
exact current-Agent pin can follow its existing live projection after a fresh
access check. Other pins use the strict Store transcript reader and respect
active/unreconciled owner-run fences. Readable uncertain committed history stays
labelled for inspection; viewing never acknowledges or replays it.

Press **p** in an inactive local Agent tab to check Inputs and retries.
The Session owner can see pending or unfinished deliveries, recent
unanswered deliveries and the first recorded retry wait. These are
short-lived observations, not current execution permission. The check
neither activates the Agent nor changes the writer or draft. It never
reads queued text or adds the result to Find, copy or the transcript.

Views show a bounded recent transcript, with explicit markers when older or
oversized content is omitted. Complete immutable records remain available through
Session history/export. Background reads use the bounded UI executor, independently
of the Agent command queue. Requests carry view/resource identities and unique
request IDs; closing or retargeting discards replies. Refresh rechecks authority
even when the branch head is unchanged. Denied, removed, expired or mismatched
Store content cannot remain available through render, find or copy caches.

Unsaved current Agents can browse an existing configured local SQLite State
without creating a Session. Browsing and later activation reuse one Host-owned
Store and its exclusive owner.lock. Remote and JSONL read-only pins remain
unavailable in this slice; there is no fallback to a different authority/backend.

Native saved layout v4 migrates consistent v1/v2/v3 layouts in memory, retaining
IDs, pins, geometry and root binding. Legacy File targets bind only to the
already-authorized launch folder; containers add no migration panes. Legacy Git navigators join existing group ownership without changing Files bindings. A required new container identity fails atomically if its allocator is exhausted. Existing Conversation tabs continue to
follow the current Agent. Mixed/unsupported versions fail before installation;
atomic publication, no-follow reads and the 64 KiB limit remain. SQLite v33 and
JSONL v1 are unchanged. Browser containers are memory-only and described in
[Browser workspace](BROWSER-WORKSPACE.md); docking remains planned.

## Scoped Files folders

Choose **Open Files folder…** in the Workspace palette, or enter
`files-open PATH`, to browse another local folder. It opens a Files navigator
and its document group in the same Workspace. A file preview stays with the
invoking folder's group and preserves Explorer focus. File and Diff preview
slots remain separate; moving or splitting a file view preserves its exact
folder and relative path, viewport and Find state.

Folders have independent identities, so two `src/lib.rs` tabs from different
folders show their own content and search results. When document titles collide,
tabs across groups, Recent tabs and **F1 → ! Windows** add the distinguishing
folder or checkout, plus machine for remote copies. For example,
`lib.rs · api/src` and `lib.rs · web/src`. A number distinguishes copies when
space or identical labels leave them ambiguous. Unique names stay short.
Unavailable remote documents reveal no saved path or title in these pickers.

Focus a document and use **F1 → Reveal**:

- **Reveal in Files** (`files-reveal`) selects the file in its original
  folder, clearing that navigator's filter. It expands cached parents or
  lists the immediate parent if the tree hasn't been loaded.
- **Reveal in Git** (`git-reveal`) selects the Review's original change
  (including Staged vs Unstaged) or compared branch. A remote Review requires
  its original live inventory and item; Reveal never guesses by name.

Choose **‹ Back to document**, **F1 → Back to document** (`back-document`),
or press **Alt+Left** in the revealed navigator
to return to the original tab, including its Find state and scroll position.
The link expires on focus change, replacement, closure, or loss of access.
**Alt+W** still focuses the navigator's usual document group.

Moving a tab doesn't change its destination. If the original local navigator
closed or switched checkouts, Reveal can open a separate pane using the
document's retained access. It never reconnects a folder or changes Agent tools.

Folder captions put the name first and retain the full location.
Opening or reconnecting a Files folder never
changes the current Agent, its draft/caret, execution directory or tool grants.
Human folders also survive switching to Agent and back, even if an Agent was
resumed in a different directory.

After restarting, saved additional folders show their saved caption as
unavailable until explicitly reconnected. Focus that Files navigator or a file
tab and choose **Reconnect Files folder…** (`files-reconnect PATH`). A moved file
tab reconnects its own folder. Saved captions and paths never open folders or
grant access. The original launch binding can reconnect only to its original
folder.

Reads, filtering and highlighting use retained filesystem capabilities and the
existing bounded background executor. Closing, restoring or reconnecting rejects
old replies; reconnect clears old content and derived selection/Find state.
Unused additional capabilities are released after their last container or file
view closes. Existing pane/tab/navigator limits remain.

On Windows, scoped directory handles prevent folder/ancestor rename or deletion
while retained; ordinary file edits remain possible. Windows-target compilation
and actual Windows execution are separate verification gates.

## Local Git and terminal shell

- **+ Terminal ▾** or **F1 → `>terminal-start`**: open a session terminal,
  a host terminal, a clean session terminal, or Terminal settings.
  **Ctrl+Shift+\`** uses saved defaults where the terminal reports the chord.
  **Ctrl+\`** toggles focus or shows choices; it never spawns a process.
- In native `/settings`, search **terminal**. Defaults: **Session** target,
  **Auto (user shell)**, **User configuration**, **Session** directory,
  confirm **Leaving sandbox**. Choose **Always** to confirm all host launches.
  A sandbox exit always requires a separate **Y**. **Esc** cancels.
- **Terminal shell**: an absolute executable, no arguments. **Enter** saves;
  **Ctrl+U**, **Enter** restores Auto. Unix Auto uses `$SHELL`, the account
  shell, then the Bash fallback. A pinned sandbox always uses its own Bash.
- [SSH terminals](TERMINALS.md#ssh-terminals) use a separate private profile
  for the execution site. Confirm the displayed destination with **Y**.
  A remote view alone is never permission to open a shell.
- Preferences (`[ui].terminal_shell`, `[ui.terminal]`) apply to new native
  terminals, not running processes, Agent tools, browser terminals or
  persistent broker launches. [Boundaries and startup](TERMINALS.md#ownership-and-explicit-launch).
- Git checks `AW_GIT`; Agent Bash checks `--tools-bash` / `AW_BASH`.
  Both use packaged defaults or known system paths including
  `/run/current-system/sw/bin` on NixOS. No project or `PATH` search.
  Invalid explicit pins fail rather than falling back. Rejected requests
  show the error in Conversation and preserve the input without retrying.

## Scoped Git repositories

In Worktrees and Branches, `*` marks the selected checkout or current
branch. Local branches show their short names; `remote:` marks remote-tracking
refs, not a change of machine. Filter by the short name or full Git ref.

When the launch directory is the checkout root, **Git → Branches** offers
`v` to browse the selected commit or `H` for HEAD. Enter still compares
a branch. Inside the [read-only tree](GIT.md), Enter opens a directory
or text file; arrows and Page Up/Down scroll source, Home resets and
Esc goes back. `refresh` keeps the commit pinned. Use `V` for the latest
tree when the ref moves. This changes neither the checkout nor your draft.

Choose **Open Git repository…** (`git-open PATH`) to add a Git navigator and
its document group. Preview stays with the originating container and preserves
Explorer focus even if another pane becomes focused while Git is working.
Containers can share navigator placement while retaining independent Files and
per-navigator Git bindings. Choosing an existing worktree changes only that Git
navigator; another Git navigator, Files and the Agent keep their roots.

Host retains opened contexts across presentation changes. After restarting,
saved external contexts remain unavailable until the focused Git navigator uses
**Reconnect Git repository…** (`git-reconnect PATH`). Saved IDs and captions do
not grant access or reconstruct cached patches.

A moved or still-open Diff keeps its exact original reviewed checkout. Explicit
stage/unstage applies only that fresh snapshot's index, through the existing
serialized owner. Reconnect, final-reference closure and layout restore reject
stale queued admission. External writers remain independent; unknown outcomes
require inspection, with no automatic retry. [Git details](GIT.md).

## Services and scope

```text
inline interface <-> native renderer
                         |
                  one owner command queue
                         |
                  existing Agent + journal
                         |
                  current accounts/tools

human file views -> lazy rooted read worker
human Git views  -> lazy bounded Git worker -> real Git
index mutations -> serialized native owner -> exact cached apply
terminal tabs   -> explicit retained PTY pool -> shell + emulator
```

Neither human file/Git views nor terminal output become model context automatically. Review comments are copied into an unsent same-root composer only on `send-review`. Provider/account/payer/model decisions remain tied to admitted prompts, not view movement.

Each Git pane independently selects Changes/Worktrees/Branches, remembers subview filter/selection, and toggles List/Tree without changing the selected underlying record. Enter on an existing worktree changes that pane's review scope; Enter on a branch compares objects. The current agent and human Files root remain fixed. Multi-worktree Agent owner switching/concurrent agents are not implemented by adding these views.

Git indexes are manually writable through explicit `stage`/`unstage` on a freshly verified snapshot. These commands serialize with the native owner, but external shells/PTYS are independent. A result can be stale/unsupported/uncertain; the UI does not auto-retry. [Git details](GIT.md).

A terminal has its own explicit creation root and real child. It keeps running while hidden or while returning to inline, until explicitly stopped or the application owner exits. Ordinary terminal keys are not intercepted as composer/model actions. Use the [terminal menu](#local-git-and-terminal-shell) for an explicit launch. [Terminal details](TERMINALS.md).

## Interaction

`Ctrl+Shift+P` or `F1` opens the searchable, context-sensitive Workspace command palette; `:` opens it from navigation mode. The typed namespaces are **`> Actions`**, **`! Windows`**, **`@ Files`**, **`# Sessions`**, **`& Agents`**, **`$ Terminals`**, and **`/ Commands`**. `/ Commands` is exactly the same canonical slash registry used by the Agent composer; canonical slash commands are deliberately omitted from `> Actions` rather than duplicated. Up/Down wraps in both palette and slash menus, and aliases such as `/clone`, `/side`, and `/open` canonicalize without dropping inline arguments. Current slash additions include `/think`, `/theme`, `/settings`, `/title-generate`, `/btw`/`/side`, and `/resume`/`/open`; no-argument `/resume` opens the Session picker/palette. `Ctrl+P/N` are prompt-history keys inside the Agent composer; the Workspace palette accepts the traditional collapsed Ctrl+P terminal fallback only in navigation mode. Metadata-rich Ctrl+Shift+P and F1 remain global, but plain Ctrl+P is never stolen while the embedded Agent composer or a child PTY owns input. `Alt+E` moves focus to Explorer and `Alt+W` to the main content group; Alt+1..9 remains contextual. `Ctrl+Shift+E` / `Ctrl+Shift+G`, terminal toggle, tab cycling, split/refresh/maximize/save-layout shortcuts remain. In Agent, `Esc` leaves editing and `i` re-enters the composer. F6/F7 change presentation only, never execution.

Open [Connections](CLI.md#manage-connections) from `/connections`, `F1` or
Settings. Workspace waits for the owner to settle before handing off the
terminal and keeps the draft and running terminals. Editing a saved profile
does not change the active Agent.

The embedded Workspace Agent and standalone Scrollback/Inline/Fullscreen share `tui::composer::Interaction` for slash completion, history/scratch restoration, multiline motion, Settings and editor mutation. They pass matching commands or argument values to `tui::composer::draw_slash`; the visible window follows the selection. Workspace completes models from the owner’s offline projection and Sessions and branches from the existing navigator data. Clicking a suggestion only edits the draft. Workspace prompt recall filters before collapsing adjacent duplicates and retaining up to 128 matching inputs.

**F1 → Prompts** opens a filtered Activity view. Choose **User messages**,
**My messages**, **User turns**, **Automation**, **Other Agents**, **Unknown
origin** or **All inputs**. Type `>Prompts plugin:ralph` for an exact tag.
The latest 64 matching inputs have Turn links; **Enter** reveals the full
Conversation. **User turns** includes reply and Tool previews only for
wholly human Turns. The filter also applies to **Ctrl+P** / **Ctrl+N** in
the composer. Use `/prompts human TEXT` to search before limiting the
preview page. Text narrows results, not recall. In Activity, **f** clears
the filter.

Workspace composer submissions are human. On reopen or fork, SQLite
restores [private origin and tags](STATE.md#private-input-attribution) only
when the authorized history matches the idle branch exactly, including
inherited Turns. An incorporated steer or interrupt has its own source.
Missing evidence means **Unknown**. This includes command-line startup
text, imports and reloaded JSONL. Filtering never edits history, changes
model context or grants access.

### Queue and recover follow-ups

Use the visible **Conversation** composer of the saved local SQLite Agent.
Enter Input commands on one line. Receipts appear outside model history.

- Ordinary Enter during a Turn keeps the unsent draft. `/queue KEY TEXT`
  publishes a future Input without running it. `/steer KEY TEXT` and
  `/interrupt KEY TEXT` target only the live Turn. Wait for the receipt;
  a failed command or newer edit stays in the composer. See [keys, limits
  and control receipts](CLI.md#inspect-and-queue-work-on-the-current-agent).
- When idle, `/pending` lists Queue IDs and revisions in mailbox order,
  plus delivery and inspection status. Use the full ID and current revision,
  not the key. [Revision controls](CLI.md#manage-a-pending-follow-up) apply
  to your own follow-ups sent individually to this Agent, not Turn-bound
  browser inputs.
- On `Pending` items, `/pending edit ID REV TEXT` replaces text literally;
  `/pending move ID REV before|after ANCHOR ANCHOR_REV` moves an item
  relative to another eligible one. Both advance only the changed item's
  revision. After a conflict, recheck both revisions. Moving preserves
  attribution; editing loses it, even for identical text.
- `/pending pull ID REV` removes an unclaimed `Pending` item and returns
  its text to the composer. `/pending drop ID REV` (or `/pending discard ID REV`)
  deletes it without returning text.
- After owner loss, check the [delivery requirements](CLI.md#recover-an-interrupted-queue-delivery)
  in the next exclusive owner that fenced the claimant, before closing it.
  Use `/pending recover ID REV` only **before dispatch or a Run**.
  For an `Accepted` item, `/pending reconcile ID REV` can close a missed
  settlement without returning a draft or running anything. Only a verified
  answer or a proven failure before provider dispatch qualifies. The latter
  stays unanswered in history. Inspect uncertain outcomes instead.
- **Pull and recover by ID** require a private audience, an empty composer
  and an empty recovery buffer. Both save an encrypted, unsent Agent draft
  in the same commit. After a lost reply, `/pending saved ID REV` uses
  the original Queue ID and revision. The [staged copy](CLI.md#edit-staged-agent-inputs)
  is separate from local edits; check it before sending other drafts.
  If you type while waiting, your newer draft stays in place. Clear
  it, then choose **F1 → Recover Rejected or Pulled Draft**. This restores
  the local copy without reading the Queue again. The composer automatically
  quotes a leading slash as `//` to prevent command execution. Ordinary
  prompt templates still apply. Omit the extra slash in `/pending edit`
  or `/queue` text. Commands start in column one. Requeue with a fresh key.
- `/pending show KEY` checks the original publication. For your private
  queue, `/pending delivery KEY` follows the content across moves but not
  edits. `/pending run KEY ID` cannot run an edit or move.
  Use `/pending run-id ID REV` to run **one**
  exact eligible revision on the bound model. Neither skips earlier eligible
  work. Check delivery by ID in `/pending`; delivery alone isn't an answer.
- `/pending hold` and `/pending resume` change future admission only.
  `/pending stop TURN` disarms a retry wait, not a running Turn. Check
  `/pending` for waits and [budget blocks](CLI.md#limit-chat-starts-in-a-saved-session).
  The native CLI limits journaled chat starts, not tokens or dollars.
  Neither a due time nor budget renewal starts work. In the standalone Agent
  terminal, use `/status` for effective settings and `/pending retry TURN`
  to [fork for one due retry](CLI.md#scheduled-opening-step-retries).
  Each retry attempt can start multiple billable requests.

### View and terminal controls

Inline and Scrollback grow from the first row they own, scrolling shell output up rather than overwriting it. They reuse cleared rows when the menu reopens. Inserting permanent output resets that boundary.

Git commands: `git changes|worktrees|branches`, `git list|tree`, `filter TEXT`, `refresh`; navigate with arrows/j/k and Enter. `t` toggles Tree/List in Files, Sessions and **Git Changes only**. Worktrees and Branches do not show a meaningless List/Tree control. Sessions has labeled Tree/List controls; Files and Git use Unicode symbols. Folder/session/change-group Enter folds or expands the corresponding tree. Worktrees are discovered from real Git metadata and selecting one switches only that Git navigator context. `comment ROW TEXT`, `send-review`, `reviewed`, `hunk-next`, `hunk-prev`, `stage`, `unstage` operate on the active snapshot.

Files List mode is a directory browser, not a flattened tree: Enter on a directory descends into it, nested directories show `../` first to return to the parent, and switching Tree → List keeps the current directory. File preview clicks keep Explorer focus while activating the unpinned preview tab. Sessions expose **User / Autonomous / Archived** scopes plus Tree/List projection. Delete in User/Autonomous archives the selected visible Session(s) for the current stable user; Delete in Archived restores them. This is local presentation state in append-only `session.view.changed` events with explicit `sync_scope=local`, not Session deletion or security-audit authority. A multi-select archive/restore is one bounded atomic store transaction: every target is authorized before any view event is committed, so the user action cannot partially apply. The active Agent cannot archive itself; filtering clears multi-select and archive targets are intersected with visible rows; a visible child of an archived parent is promoted to a top-level root; List branch filtering resumes the branch that actually matched. Legacy owner-only `session.hidden/restored` state is a compatibility fallback only for that historical owner. The compact two-line list shows title/state then age/turn count/branch with running/completed indicators. An unsent conversation appears as a local draft without persisting it. Mouse hit regions derive from rendered geometry; content tabs use target-specific colors, `●` only for actual dirty/pending state, double-click close for non-terminals, and `Ctrl+W` remains the keyboard close.

Read-only File tabs use lazy **Syntect** syntax highlighting after the bounded file has already been loaded by the explicit workspace file reader. The workspace augments Syntect defaults with embedded TOML and Nix grammars; filename/content detection maps `Cargo.lock` to TOML, `flake.lock` and valid JSON-shaped unknown lock/data files to JSON, and `.nix` to Nix. Diff views reuse the same syntax projection for code while retaining Git semantic add/remove backgrounds and colored metadata. Syntect selects a matching light/dark theme from the effective UI theme, and already-open file caches are re-highlighted immediately when the user changes the theme. Highlighting has no filesystem/model/provider authority, is cached/projected from already-loaded human data, and falls back to sanitized plain text when no useful syntax/theme match exists.

Fullscreen panes share thin dividers instead of stacked borders. The composer
and slash menu share their geometry with the hit map. Settings opens in a
Workspace tab; standalone Agent uses an overlay.

Mouse-wheel scrolling works over content panes and Explorer rows. In
navigation mode, **/** or **Ctrl+F** searches the focused view. In the
composer **Ctrl+F** still moves the caret; an embedded terminal keeps its keys.
**F1 → Find in Focused View** also works from the Agent composer.

- Explorer filters the Sessions, Files or Git list. Files uses the bounded,
  rooted `WorkspaceFiles::search`, including collapsed or unvisited directories.
- In text views, type or paste a query. **Enter** labels matching rows
  (`[a]`, `[s]`, …); use a label or **n** / **N** for next / previous.
- In Conversation, **Esc** while editing Find restores the prior viewport
  and input mode. Matches follow rendered rows through reflow and live
  updates without moving the reader. Changing branches clears the current
  Agent's Find state, not the independent pins.

Search text stays out of the Agent draft and model context.

Terminal commands: `terminal-start`, `terminal-start-session`, `terminal-start-host`, `terminal-start-clean`, `terminal-start-settings`, `terminals`, `terminal-open ID_OR_NUMBER`, `terminal-stop`, `terminal-forget [ID]`, `terminal-scroll OFFSET`, `terminal-live`. The group focused by a terminal receives ordinary key/paste events. Ctrl+C, Ctrl+W, Ctrl+\\, Esc, Tab, Enter and shell/editor chords stay with the child; only the small documented global workspace chords (palette/help, terminal toggle, tab cycling and direct navigator focus) are intercepted. Stop does not rewind command effects. `cancel-agent` and terminal Ctrl+C are deliberately different.

The original `split`, `add-nav`, `move-pane`, `move-tab`, `focus`, `resize`, `maximize`, `pin`, layout-save/load, session management, recovery and draft controls remain. Restoring or moving views cannot grant tools, change actor, or authorize a context transfer.

## Lifecycle, limits and source boundary

Input/paint never run blocking Git or PTY launch. Git stdout/stderr/row count/time and review caches are bounded. A watch channel coalesces terminal changes; a reactor drains hidden output. The terminal view renders current cells rather than forwarding child escape sequences to aw's terminal. This is a design/implementation direction, not a tested Rust integration or measured latency claim.

Returning to Agent keeps the same settled Agent/Host and retained PTYs. Quit actions are context-sensitive: ordinary `quit` appears only when no unsent/recovery text or live terminals need confirmation; `quit-discard` confirms unsent text, `quit-terminals` confirms terminal termination, and `quit-all` is shown only when both confirmations are required. A host/raw-mode cleanup guard restores the physical terminal on ordinary returns/errors; abrupt process death cannot be repaired by Drop. Disowned child processes may require external inspection.

Git comments/markers and terminal histories are memory-only. The current SQLite schema is v33. Phase 38 introduced v21 shared-prompt draft state, Phase 39 added bounded pipeline state at v22, the unnumbered post-Phase-39 repair restored legacy coordination shape at v23, Phase 40 added separate routing/affinity receipts at v24, Phase 41 adds bounded child-Session relations at v25, Phase 42 adds isolated child execution bindings at v26, Phase 43 adds durable root delegation envelopes/budget accounting at v27, Phase 44 adds bounded recursive lineage at v28, Phase 45 adds governed child-routing receipts at v29, and Phase 46 adds bounded team-template/run/join receipts at v30, Phase 49 adds planner operation/task/join receipts at v31, and Phase 50 adds guardian review/approval/release receipts at v32; none of these makes workspace layout/Git/PTY state model context. Manual index/PTY activity is not part of the native model-tool durable journal. The post-Phase37 design adaptation adds a local SecretStore-backed **Sign in with ChatGPT** provider path through OpenAI Responses; it does not make OAuth credentials part of workspace layout state and does not turn the Chat Completions adapter into a subscription adapter. Broader shared workspace geometry/files/PTY control, current-directory shell integration and remote personal-inference expansion remain separate concerns.

## Agent progress

- Native: `/dashboard` → **Summary** or **F1 → Session progress**. In
  Activity, **p** switches between Progress and All. Select the report's
  turn with **↑** then **Enter** to see the source. **Esc** returns.
- Read-only native Agent tabs include the report's turn, summary preview
  and progress bar in the transcript header when a complete report fits
  in the bounded history (up to 16 turns / 64 KiB). Clipped answers never
  supply a report. The preview expires with the view.
- [Browser](BROWSER-WORKSPACE.md): **Agent → Dashboard**. Select the turn
  number to see the original answer on the current or pinned branch.
- **Draft progress request** in F1 (native) or the dashboard's instructions
  (browser) inserts an editable example in an empty, idle composer. Edit
  it to describe what to track. Use the normal account/model and Send
  controls. There is no timer or automatic send.
- For a different model, use the browser's explicit
  [branch summary](BROWSER-WORKSPACE.md#branch-summaries). Review the
  evidence before sending. This result is separate from the Agent's
  replies and never changes its history.
- End the public reply with these two Markdown sections. Each update
  replaces the whole report, not individual tasks:

```md
## Summary
The change is implemented. The Windows check is still pending.

## Todo
- [x] Add the regression test
- [ ] Verify on Windows
```

The latest matching completed answer on this branch supplies both sections.
Use a flat list of 1–128 items, one per line. The view checks up to 64
recent turns and 256 KiB of completed answers, skipping turns that require
reconciliation. Fenced examples, prompts, streaming fragments and tool
output do not count. The source turn remains visible when later replies
lack a report. The bar counts checked items, not verified work, elapsed
time or overall completion. No separate task database or checkpoint.

## Validation

Use the single pinned-shell [product gate](BUILD-STATUS.md#validate-the-current-candidate).
Record executed commands, tested commits and unfinished acceptance in the
[Workspace plan](../plans/workspace-views/TODO.md). Rust TestBackend assertions,
real terminal execution, cross-target compilation and native platform execution
remain separate results; none substitutes for another. Native checks do not
establish browser acceptance, docking or external release gates.

## Phase 6 browser counterpart

The native behavior/limits above remain intact. The current browser root is now a SolidJS application using the same existing authenticated owner APIs and human file/Git surface host. Its primary layout is intentionally simpler than the historical three-region Phase-6 shell: a narrow Sessions/Files/Git explorer plus an Agent/content area and bottom composer, with Abird design tokens and the official Round Trip mark. Native and browser layout schemas are still not synchronized. One current Agent owner remains. Browser Git is read-only, while native guarded index updates remain native; retained historical browser surface modules remain compatibility/reference code while advanced surfaces are migrated into the Solid shell.

[Browser workspace](BROWSER-WORKSPACE.md) defines actual controls, site restrictions, terminal lease/polling and memory-only view persistence. [Surface SDK](SURFACES.md) supplies the I/O boundary without adding HTTP/UI to the native pure-layout crate. This is not a remote attach feature, and CLI/web still cannot concurrently own the same state directory.


## Phase 7 ownership note

The new `aw serve` can share an existing Agent/store with an inline native `aw attach` client and the browser. It does not yet make this fullscreen native renderer a remote client. Continue using the local `--workspace` path for native panels; do not start it against a store already held by serve. One current conversation remains in the shared owner, while read-only branch Inspect is independently targeted. Provider/user-device delegation and multi-worktree Agent contexts are later.

[Local owner](LOCAL-OWNER.md).

## Phase 10 context flow in the native workspace

Palette `context-action {JSON}` invokes the shared typed controller at an idle command boundary; `context` opens the bounded ContextFlow result view in the existing group. The action set covers permitted sources/branches/targets, prepare, manual/generate/status, apply/recovery and source-owner read sharing. The richer browser has a selector form; a fully graphical native multi-source picker is not claimed here.

Context imports/compactions render as attributed blocks at their projection positions. Source changes/revocation are not a reason to silently attach to another target or use another account. The same model/tool owner, cancellation, draft controls and explicit execution binding remain; no new navigator kind or second agent is created. [Typed commands](CONTEXT-FLOW-IMPLEMENTATION.md).

## Machine and Fleet target lens — design amendment

Workspace layout and resource identity remain independent from execution placement. Add an `ActiveTarget` to the workspace shell: Local, Machine, or Fleet. Navigators/content tabs may `FollowActiveTarget`, pin a specific machine/workspace, or show a Fleet aggregate. Switching target rebinds followers and defaults for new resources; it never silently moves a running session, terminal, or pinned tab.

A virtual FleetWorkspace is stored on the main host and maps a fleet to member MachineWorkspaces. In fleet scope, Files/Git/Sessions/logs/metrics are machine-labelled aggregate projections; a new terminal still requires a specific member unless the user explicitly chooses a high-risk broadcast action. Selecting one machine in the same workspace makes the UI behave as if aw were local on that machine through the MachineLink.

See [FLEETS](FLEETS.md).

## Phase 38 collaboration boundary

Phase 38 introduced SQLite v21 because shared prompt draft state became separate durable state; Phase 39 added bounded pipelines at v22; the unnumbered coordination-shape repair is v23; Phase 40 schema is v24 for routing/affinity receipts and Phase 41 schema is v25 for bounded subagent child-Session relations and Phase 42 schema is v26 for isolated managed-worktree execution bindings and Phase 43 schema is v27 for root delegation/budget accounting and Phase 44 schema is v28 for bounded recursive subagent lineage and Phase 45 schema is v29 for governed child-routing receipts and current Phase 46 schema is v30 for bounded multi-model team topology/join receipts. This does not make Files/Git/PTY/layout resources collaborative or model context. Phase 38's first product surface is the authenticated team browser composer. The native inline/fullscreen TUI remains unchanged and does not yet join a live shared-draft room.

The UI-neutral `aw-collab`/store contract is deliberately reusable by a later native TUI surface: plain prompt text, explicit target/generation, exact Send and ephemeral relative-presence semantics. Adding that surface later must not broaden model/tool/account authority or turn workspace geometry/terminal input/source files into the draft document.


## Phase 41 Agent families / subagents

The native `agent` tool requires explicit `--subagents` and a durable
single-user SQLite owner. Looking at an existing Session does not enable
that tool, delegate work or send a draft.

The Sessions tree and the rail above Conversation show recorded Session
relationships. Rail actions use the exact saved ID of a visible User
Session's Main branch, never a fallback fork. This is not necessarily the
branch that delegated the child. Missing targets and stale controls cannot
activate a Session. The branch reader checks View independently of Resume.


## Phase 42 isolated child markers

Tool-enabled children remain ordinary nested Sessions. The tree and rail
show recorded tool mode and isolation, not a new file grant. Inspecting
a managed checkout in Git Worktrees doesn't rebind an Agent.


## Phase 43 delegation budget projection

The Subagents rail consumes the same durable delegation root as the child runtime. When a current parent/child belongs to a Phase-43 root, its title includes a compact summary such as `Subagents active 2/32 · active 1/4 · calls 3/64`. These are host/accounting counters only and are not injected into model context. `aw subagent budget SESSION_OR_CHILD_SESSION` exposes the fuller root object. Depth remains fixed at 1 and no recursive Session tree is created by Phase 43.


## Phase 44 recursive Agent families

Sessions Tree nests descendants by durable `parent_session` relation.
The rail shows only the current Session's direct relatives and the shared
root budget, not a flattened family tree or a live Job count.

Default max depth 1 preserves the previous Phase-43 UI shape. Recursive lineage and managed paths remain host/UI metadata and are not injected into model context.


## Phase 45 child-routing observability

Child routing does not change the Agent-family navigation model. `aw subagent list` / `show` include the durable allocation object, which exposes routing operation ID, target ID, selection source and selected InvocationIdentity; `aw subagent budget` exposes the root's pinned child routing revision and shared counters. The current fullscreen sidecar continues to show relation state/tool-isolation and shared root-budget counters rather than inventing a routed-model badge. Routing metadata remains host/UI state and is not injected into model context automatically.


## Phase 46 team candidates in the existing Agent tree

Phase 46 deliberately adds no new navigator. Team candidates are ordinary child Sessions, so the existing recursive Sessions Tree and Agent-family sidecar already expose their lifecycle, tool isolation, routing and shared-root budget context. `aw team-template` manages immutable topology definitions; the root parent turn's `team` tool result carries the joined evidence and team-run ID. A richer Team/Pipeline/Logs content view is deferred to the later observability phase.


## Phase 47 command palette, hit geometry and clipboard feedback

The command palette uses title-case categories with natural prefixes: `> Actions`, `@ Files`, `# Sessions`, `% Windows`, `$ Terminals`. Typing a prefix or clicking its category activates the same parsed filter; clicking the active category returns to all-category search. No prefix searches all categories.

Explorer Sessions / Files / Git and main content tabs derive mouse hit rectangles from their actual rendered labels. When width is insufficient they stack vertically one-per-line rather than clipping. Existing User / Autonomous and Git Changes / Worktrees / Branches segmented controls retain the same responsive behavior. List hit indices use the actual `ListState` visible offset, so scrolled Files/Sessions/Git rows remain clickable at the item actually shown.

Scrollable main content, Explorer lists, Git lists and command-palette results show a minimal right-edge `│` track / `┃` proportional thumb only when content overflows. The scrollbar is render-only and persists no authority/state.

The empty fullscreen Agent composer remains exactly its top separator plus one editable row. Placeholder text degrades cleanly from the full contextual hint to `Ask anything…  / commands` and finally `Ask anything…` as width shrinks.

Read-only main content supports mouse drag selection and bounded OSC-52 copy. Selection is visible, Unicode/cell-width aware and viewport-bounded. Mouse release copies the selected text; Ctrl+C copies an active selection before falling back to the preexisting Agent-cancel/draft-clear behavior. Terminals, composer editing, palette controls, Settings and Explorer action rows keep their existing mouse/input semantics.


## Phase 48 saved-Agent switching and composer visibility

Selecting a durable Agent from Sessions, the command palette or `/resume` now reactivates that Session using **its saved binding** rather than trying to apply the currently selected Agent's directory/tool-root binding to it. This is not a Session migration: the original saved root/system prompt/profile/model/destination fingerprint remain authoritative. The owner rebuilds the local Agent/tool registry against that saved binding and only commits the UI switch if reconstruction succeeds. A changed/missing destination/profile fails visibly and leaves the previous Agent active.

After a successful switch the snapshot refreshes Session/title/branch plus root, tool mode, profile and model so Explorer/status surfaces no longer display the previous Agent's root. Ordinary explicit Session open under a caller-supplied different root remains denied by `check_binding`.

The empty fullscreen composer continues to use the Phase-47 adaptive single-line hint, but its semantic muted style no longer adds `DIM`. This specifically avoids terminals/themes where only the cursor-covered leading `A` remained visibly apparent.


## Historical Phase 49 planner visibility

Phase 49 did not add a separate mandatory planner pane. Planned workers were ordinary child Sessions and appeared through the existing Session/Agent projection. The unified Jobs + Agent hard cutover removes the model-facing `plan` route; planner/task/join receipts remain host/state history and are not injected into current model context. The current Agent remains the one publisher of the parent continuation.

Dependencies are displayed/recorded as task topology only; Phase 49 does not create child-to-child transcript sharing. A dependent child receives predecessor task IDs in its bounded task prompt but not predecessor answer text. Future coordination/peer-message UI requires a separate phase.


## Phase 51 native Agent transcript/fullscreen convergence (visual provenance; popup/physical mode details superseded by Phases 54, 57 and 58)

Phase 51 changes presentation/input only; SQLite remains **v32** and every Phase-50 provider/tool/routing/review authority boundary remains unchanged. Inline and fullscreen now decode the same semantic native palette: unboxed Pi-like user prompts, ordinary assistant foreground, muted italic Thinking activity, and full-width tool strips where **tool success** is muted green, failure/denial/interruption is muted red, and running/neutral state is muted gray. Tool output remains bounded and terminal-sanitized; F6/F7 remain projection-only controls.

Slash completion now shares the same semantic menu typography in both presentations. At Phase 51, Inline kept the popup below its two-rule composer while Fullscreen placed it above; current Agent presentations place slash completion above the composer consistently, using a neutral menu surface with bold command usage, muted description text and a deterministic accent-backed selected row in the Codex-like style rather than generic reverse video. The workspace command palette uses the same selected-row accent while keeping its richer category/search layout. The existing Codex-like fullscreen status projection is unchanged.

Presentation switching is explicit and lossless. `/inline` and `/minimal` set the live/persisted TUI mode to Inline **before** the alternate screen is left, so the next ordinary prompt cannot immediately reopen fullscreen. `/fullscreen` and `/workspace` explicitly enter the fullscreen alternate screen. Fullscreen no longer performs a second `terminal.clear()` after entering that fresh buffer; the first Ratatui draw owns the complete frame, reducing visible clear/flicker without weakening alternate-screen restoration. Inline never enters the alternate screen and never clears terminal-wide scrollback. The actual PTY workspace smoke asserts both directions: fullscreen → inline → next turn stays inline, and only the later explicit `/workspace` emits a new alternate-screen entry.


## Phase 52 safe native Markdown answer rendering

Phase 52 keeps SQLite at **v32** and changes only settled assistant presentation. Inline finalized scrollback and fullscreen Agent history now use one bounded native Markdown renderer for headings, bold/emphasis, inline code, lists, quotes, horizontal rules, fenced code blocks and textual links. User prompts, tool commands/results, Thinking/status/performance rows, files/diffs and terminal content remain outside the Markdown path. Live partial model output intentionally remains sanitized plain text until settlement, so incomplete Markdown is never reparsed on every token.

The renderer is terminal-native and effect-free: input first passes the existing display sanitizer, raw HTML is shown literally, link destinations are visible text only, no OSC-8 hyperlink is emitted, no ANSI/OSC/DCS/APC/PM from model text reaches the terminal, and rendering performs no filesystem/network/process action. Fenced code uses a restrained neutral full-width strip rather than executable terminal escape handling or heavyweight syntax highlighting. Width accounting uses Unicode graphemes/cell widths and expands tabs to bounded visible cells.

Fullscreen find/search/copy row geometry is derived from the exact same styled Markdown rows that are painted. Internal assistant markers are decoded before the selectable text projection and never enter clipboard text. Authoritative `Turn.answer` fallback uses the same renderer, while Phase-51 tool strips and presentation switching remain unchanged. Full CommonMark, tables, footnotes, images, HTML rendering, OSC-8 links, browser Markdown convergence and partial-token incremental Markdown remain explicit future work.


## Phase 53 shared native fenced-code syntax highlighting

Phase 53 remains native presentation-only on SQLite **v32**. Default/full builds now syntax-highlight **settled assistant fenced code** using the same lazy Syntect syntax/theme registry already used by human file/diff previews. The pure catalog/theme/highlight core lives in the shared TUI layer; the workspace file/diff wrapper keeps only file/Git presentation semantics, eliminating the duplicate-registry risk.

Fence language tokens are bounded local display metadata. Common aliases such as Rust, JavaScript/TypeScript, Python, shell, JSON, TOML, Nix, YAML and Markdown map only to the compiled Syntect catalog; there is no repository sniffing, grammar download, file lookup or command execution. Unknown/malformed/oversized tokens fall back to the Phase-52 neutral code strip without losing code text. Syntax foreground/font modifiers sit on the existing full-width neutral code background and follow effective System/Light/Dark syntax themes.

Syntect remains behind the existing `workspace` feature. Tiny no-workspace/stateless builds keep the Phase-52 neutral code-fence fallback and do not gain the syntax-highlighting dependency. Live partial model output remains plain/sanitized until settlement, and tools/prompts/status/file authority boundaries are unchanged.


## Phase 54 Agent/Workspace mode separation and terminal ownership — historical numbered substrate

> Historical checkpoint note: this section records the Phase-54 implementation as it existed then. The current Inline primary-screen/history model is the one documented at the top of this file and in `POST-PHASE58-UX-COMMAND-HARDENING-2026-10-07.md`; later unnumbered hardening supersedes conflicting physical-terminal details below.

Phase 54 keeps SQLite at **v32** and changes native application/presentation ownership only. The default native application is **Agent**, not Workspace. `aw` and `aw --mode=agent` run the Agent application; `aw --mode=workspace`, `aw workspace`, and `aw w` open the richer multi-pane Workspace application. `aw workspace open NAME` and the existing Workspace resource subcommands remain valid.

At this historical checkpoint Agent defaulted to **inline**. See the [current contract](#native-surfaces) above.

- **scrollback** keeps terminal-owned history and one persistent Ratatui inline viewport for the entire Agent lifetime. Prompt editing, slash completion, streaming and turn settlement reuse that same presenter; settled prompt/answer rows are inserted above it once.
- **inline** at Phase 54 owned the complete visible **primary** terminal screen without entering the alternate screen and pushed the prior visible shell screen into scrollback. This specific reservation model is historical: current Inline uses the dynamic `Viewport::Inline`/CPR model described at the top of this file, with a bounded fixed-bottom compatibility fallback only when CPR is unavailable.
- **fullscreen** is the same Agent renderer/state on the alternate screen. It is no longer an alias for the Workspace application.
- **workspace** remains the richer Explorer/Agent/Activity/Files/Git/Diff/terminal application and is selected as an application mode. `/workspace` explicitly hands the current Agent/Session into it; `/agent` returns. `/inline`, `/scrollback`, and `/fullscreen` switch only Agent presentation.

The ordinary Agent loop owns exactly one persistent `AgentPresenter` across prompt → popup → provider stream → tool stream → settlement → next prompt. There are no separate per-call `read_prompt` and `stream_turn` Ratatui terminals. Recoverable provider errors/cancellation are projected inside an owned Agent frame; slash/status commands that intentionally write physical terminal output first release presentation ownership and reconstruct it deterministically afterward.

The Phase-54 PTY regression originally proved owned Inline/Fullscreen separation. Phase 58 supersedes its fixed-Scrollback-viewport assumption: one aw Scrollback presenter persists while the internal Ratatui scratch viewport may re-anchor only when its required row count changes. A supplemental tmux visible-screen capture additionally proves that pre-aw shell output remains in scrollback, the slash menu stays attached to the lower composer before/after resize, settled prompts are not duplicated, and reopening `/` after a turn preserves the transcript instead of overwriting top rows.

Native scrollbar semantics are also unified: `┃` is the **active/thumb/current viewport** and always uses the brighter accent; `│` is the **inactive track** and uses the dim/faint gray. Individual panes no longer choose track/thumb ordering themselves.

Phase 51 remains the visual styling foundation while Phase 54 supersedes its old physical ownership/application-mode coupling.


## Phase 55 terminal lifecycle and shared Agent chrome

Phase 55 keeps SQLite at **v32** and changes native terminal/presentation behavior only. Agent Scrollback/Inline/Fullscreen, Workspace and onboarding now acquire the same generation-safe `TerminalSession` lifecycle guard. The guard centrally owns raw mode, cursor visibility, bracketed paste, mouse capture, alternate-screen state and primary-screen exit positioning. Normal Drop/error paths, the process panic hook and catchable Unix SIGHUP/SIGTERM/SIGQUIT shutdown all converge on one idempotent best-effort restore path. SIGINT is deliberately not intercepted so Ctrl+C remains an application key while raw mode is active. SIGKILL, host power loss and unrecoverable process abort remain impossible to repair in-process and are not claimed.

Idle Agent Ctrl+C now matches the visible help: the first press clears/arms a one-second quit window and displays `Ctrl+C again to quit`; the second idle/empty press inside that window returns a typed `Quit` outcome through the Agent run loop so presenter Drop restores the terminal before process exit. A delayed second press simply re-arms. Live-turn Ctrl+C remains cooperative cancellation. Actual PTY proof covers Scrollback/Inline/Fullscreen, SIGTERM, panic-after-terminal-entry, and a shell continuing on the same PTY after `/quit` with `icanon` + `echo` restored.

Owned Inline reconciles its physical size before every frame, and composer/status geometry is pinned to the physical bottom; terminal growth/shrink no longer leaves an unused band beneath the status rows.

Workspace chrome is intentionally quieter: navigator/content tabs no longer show numeric `[N]` prefixes and the left pane no longer has a redundant `Explorer` title. Alt+1..9 shortcuts still select by position. Scrollbar semantics remain Phase-54 bright thumb / dim track.

Phase 61/66 extend the same Skills projection without changing Workspace ownership: registered/installed skills remain inert until explicitly selected for the Agent run, and portable bundles remain instruction-only local resources. Phase 67 schedules operate through durable pipeline/store authority and do not add a second Workspace executor. Phases 64/65 filesystem-indexing/LSP work were intentionally skipped.

Agent-only and Workspace Agent-tab content call the same `tui::agent_chrome` projection for startup header, user prompts, Thinking, tools, settled/live assistant text, Markdown/syntax rendering and composer placeholder semantics. Agent-only uses the **Full** Pi-like header (`aw v…`, compact help, `[Context]`, `[Skills]`); Workspace uses the **Embedded** form, which omits only redundant outer product/help lines. **Phase 59 makes Context/Skills provenance typed and runtime-authored; Phase 60 activates Skills with explicit named resources.** `[Context]` reports the actual system-prompt origin/size, explicit instruction-file source names/sizes, and durable import/compaction metadata. `[Skills]` reports only successfully admitted repeatable `--skill NAME=PATH` selections as `NAME · PATH · N B`. Skill contents are sent only as explicit system instructions; local paths remain local provenance. No renderer/project/config-directory scans for skills. Inline/Workspace cache identity already includes the resource summary; Scrollback emits resources-only updates when provenance changes.


## Phase 56 non-blocking UI work graph and fast scrolling

Phase 56 keeps SQLite at **v32** and changes human Workspace scheduling/caching/viewport presentation only. The UI event/render thread is now treated as a reducer: terminal input mutates local intent, typed blocking/CPU work is submitted through one bounded shared `workspace::background::Executor`, result/progress events update caches, and paint reads those caches. Files list/read/search, Git inventory/review/worktree selection, file/diff syntax highlighting, persisted layout load/save, local terminal launch, large-view find and settled Workspace-Agent rich transcript projection all use that architecture. The Agent/model/durable owner worker remains a separate serialized authority and is never routed through the human UI pool.

The shared executor uses a small fixed worker set and bounded queue with `try_send`; queue-full returns immediately with a retryable UI error instead of blocking input. Worker panics are isolated into typed failure completions. Files and Git no longer own private worker threads. Layout restore is scheduled after the first Workspace frame, so startup paint is not blocked on disk. Trusted shell **launch** is backgrounded; ongoing PTY input/resize/terminate are already bounded driver messages and snapshots are in-memory parser state. Git stage/unstage intentionally remains on the serialized owner worker because it is a repository mutation/effect, not a human read-only preview.

Syntax is progressive. A file read publishes sanitized plain rows immediately, then the shared Syntect worker emits bounded 128-line chunks keyed by generation/theme/path. Diff highlighting follows the same cache/chunk path. Replacing a generation drops its cache and actively sets the worker cancellation token; stale generation/theme chunks are ignored. Theme changes invalidate to plain rows immediately and schedule new progressive work. Workspace Agent fenced-code highlighting also no longer runs Syntect in paint: the shared Agent chrome renders identical plain Markdown geometry immediately and the event loop schedules a rich background projection keyed by settled-turn identity, UI config and width. Text/search/copy geometry therefore does not move when syntax styling arrives.

Scrolling is local and immediate. `workspace::viewport::Viewport` replaces sentinel/integer offsets for main read-only views, uses a six-row wheel step, page movement based on visible height, saturating bounds, and follow-end semantics for Agent/Activity. Files/Diffs additionally allow bounded tail overscroll (up to roughly one third of the viewport, capped) so EOF does not pin the final source line to the bottom. Search/jump uses default three-row scrolloff when room exists. Overscroll rows are renderer blanks only: no fake source rows enter search/copy/line identity or scrollbar source positions. Explorer/Git/palette/terminal wheel handling uses the same fast local step where compatible and never submits background work.

Large File/Diff paint now projects only the visible requested slice. Git status is already background-parsed/sorted and the UI no longer redundantly re-sorts up to 4096 changes on each paint. Background-result storms are bounded by channels and the existing ~16 ms dirty-frame cadence; results mark dirty but never draw directly.


## Phase 57 natural-flow Agent layout and Scrollback exit — historical numbered substrate

> Historical checkpoint note: Phase 57 introduced natural-flow geometry. Current status rows, Inline overflow semantics, prompt bands, archive behavior and shared composer interaction are defined by the 2026-10-07 unnumbered hardening above.

Phase 57 keeps SQLite at **v32** and changes Agent layout/terminal handoff only. **Inline** and **Scrollback** no longer pin the composer/status stack to the physical terminal bottom merely because the terminal is tall. One pure flow-layout projection measures actual wrapped transcript/live rows plus transient status/notice/menu/composer rows. When that total is shorter than the terminal, the active Agent chrome grows downward naturally from the transcript/header and unused rows remain **below** the composer. Once content naturally fills the terminal, transcript projection scrolls while the composer stays at the physical bottom. Agent **Fullscreen** intentionally keeps the full-screen-owned geometry from Phase 54.

At the Phase-57 checkpoint the default status hierarchy was one compact `AboveComposer` row plus a dedicated FullscreenStatus row. That default is historical. Current defaults use the typed two-row left/right composition documented at the top of this file: directory + Agent identity opposite tools/state, then trustworthy run-average TPS opposite model/provider/effort. Both the older three-row default and the Phase-57/58 default migrate exactly; arbitrary custom left/right layouts are preserved. Legacy singular `status_line=[...]` remains accepted as one compatibility `above-composer` row.

Scrollback still uses one Ratatui `Viewport::Inline` scratch region for transient editing/settings/menu/live state, while settled prompt/turn rows are inserted into terminal-owned history. Phase 57 top-aligns all visible scratch content so the fixed reservation no longer creates a visible gap between committed history and the composer; unused reservation rows are below the composer. On every Scrollback presenter release the current inline viewport origin is captured from the last completed Ratatui frame, the scratch viewport is cleared with Ratatui's Inline clear semantics, and the cursor is placed at that exact origin before the shared `TerminalSession` restores modes. `/quit` first commits `› /quit` above the scratch viewport, then collapses it. Double-Ctrl+C collapses without inventing a prompt. The shell therefore resumes immediately after committed aw output with no stale composer/status rows underneath it.

The Phase-57 tmux proof covers short Inline natural flow, notice-above-composer ordering, long-content saturation/bottom pinning, compact Scrollback startup, settled Scrollback forward flow, and `/quit` commit + clean resumed shell. Phase-55 terminal lifecycle restoration and Phase-56 non-blocking UI/scroll architecture remain unchanged.


## Phase 58 dynamic Scrollback scratch viewport — historical numbered substrate

> Historical checkpoint note: Phase 58 remains the immutable numbered terminal substrate. Current default status-row counts and later Inline history ownership are superseded by the unnumbered 2026-10-07 contract; the Phase-58 Scrollback saturation/reanchor/no-replay principles remain authoritative.

Phase 58 keeps SQLite at **v32** and changes Scrollback presentation only. It supersedes one physical detail from Phase 57: Scrollback no longer keeps a fixed-height Ratatui `Viewport::Inline` scratch reservation. The aw-level Scrollback presenter/session remains persistent, but its internal Ratatui scratch terminal is rebuilt only when the actual active row requirement changes because Ratatui 0.30 exposes no public setter for an existing Inline viewport's configured height.

`scratch_required_rows(...)` measures the real transient UI: live Thinking/tool rows, Above/BelowComposer status rows, one notice row when present, slash-popup rows, and composer/settings/keymap rows. Idle default Scrollback therefore reserves only **4 rows** on a normal terminal (one compact AboveComposer status row plus the three-row composer with separators), not 18. Slash completion, live output, notices, keymap and Settings expand the scratch region only by their actual visible rows and it shrinks again when they close/settle. Settled prompt/turn output still uses Ratatui `insert_before` and becomes ordinary terminal-owned history exactly once.

The presenter observes the real current viewport rectangle. Before committed output naturally reaches the terminal bottom, a scratch-height change stays anchored immediately after committed history. Once `viewport.area.bottom() >= terminal_height`, saturation becomes sticky for that presenter. Later scratch-height changes and physical terminal resizes reanchor the compact viewport against the physical bottom, so a subsequent short/error turn cannot jump the composer back toward the middle. No blank fixed reservation exists above or below the active UI.

Ratatui's public API requires constructing a new internal `Terminal`/`Viewport::Inline(height)` when the configured height changes, which may issue a cursor-position query. This is an implementation detail inside one persistent aw presenter/session. The PTY contract therefore allows reanchor/CPR only when row count actually changes; ordinary redraw/navigation at a stable height must not create another anchor.

Phase-57 clean exit remains unchanged: `/quit` is committed into terminal history, transient scratch rows are cleared/collapsed, the cursor returns to the actual viewport origin and Phase-55 `TerminalSession` restores terminal modes before the shell resumes. The 50-row Phase-58 tmux proof shows natural unsaturated startup, real-content advancement to bottom saturation, sticky bottom placement for a later HTTP-error turn, and clean saturated `/quit` shell handoff.

## Post-Phase-58 native UX and terminal hardening — 2026-10-06 historical unnumbered snapshot

> Superseded where it conflicts with the 2026-10-07 contract at the top of this file and in `POST-PHASE58-UX-COMMAND-HARDENING-2026-10-07.md`. It remains useful provenance for the first editor/prompt/tab/terminal cleanup.

This unnumbered hardening keeps source `0.15.0` and SQLite **v32**. It does not define Phase 59. It supersedes only the current presentation/input details below; the durable authority/ownership model and the Phase-58 saturation contract remain intact.

The shared `aw-editor` / `tui::editor` path now accepts the familiar shell/readline word and line editing set in every Agent composer and compatible single-line input: Ctrl/Alt+Left/Right and Alt+B/F move by word; Ctrl+W and Alt+Backspace delete the previous word; Alt+D and Alt+Delete delete the next word; Ctrl+A/E/B/F, Ctrl+U/K, Ctrl+D/H, Home/End and ordinary character deletion retain their familiar meanings. Shift+Enter joins Alt+Enter and Ctrl+J as a composer newline chord. Actual tmux input is tested, not just synthetic `KeyEvent`s.

Current Pi source was used as the geometry/reference check. Pi's editor renders a top border, the visible editor line(s), and a bottom border, with horizontal `paddingX` only; a one-line editor is therefore three terminal rows. aw already matched that geometry, so no extra vertical composer padding was added and the existing vertically centered placeholder/cursor placement is retained. Pi's user-message component applies horizontal and vertical Markdown padding inside a full-width themed user-message background; aw now mirrors the visual distinction with a full-width muted-blue user-prompt band and no `›` marker.

Live model work no longer consumes a separate `Thinking…` row immediately above the composer. The composer's top rule carries one tiny shared three-box activity animation (`▪▫▫` cycling) and, when width permits, elapsed wall time aligned at the right. Provider-private reasoning remains hidden. F6 still controls the safe settled Thinking/timing projection; F7 still controls typed tool detail. The same three-box primitive marks running Agents in the Sessions list.

This checkpoint first moved the default back to two rows. The current 2026-10-07 form keeps two rows but is fully typed/composable: left/right groups share one renderer for defaults and custom rows; Agent, Provider, Effort and SessionTps are first-class items; TPS is admitted only for trustworthy single-invocation/no-tool timing; and both historical default shapes migrate exactly.

Padding is now presentation-specific: `editor_padding_x` / `output_padding` belong to standalone Agent modes, while `workspace_editor_padding_x` / `workspace_output_padding` independently control the embedded Workspace Agent/content geometry. Native Settings exposes all four; config/API validation keeps each bounded to `0..=3`. Workspace defaults to one cell of horizontal breathing room while standalone Agent remains zero by default.

This checkpoint introduced the two-line Sessions List and multi-select UX. Its original global visibility tombstone has since been replaced by the current **per-user archive view**: `session.view.changed` semantic events preserve immutable Session history, members do not inherit another user's archive preference, Archived scope restores Sessions, active-Agent and filtered-selection safety are enforced, and visible children of archived parents remain discoverable.

Content tabs now use one `draw_group_tab_strip()` seam that both paints labels and emits mouse hit rectangles from the exact same geometry. This removes the historical drift where Help/Explorer-style labels could only be activated by clicking slightly to their left. Escape on an active Help tab closes that Help view as advertised.

Terminal cleanup is stricter. Scrollback clears the old physical scratch footprint with `Clear(FromCursorDown)` before rebuilding an Inline viewport on resize, preventing stale old-size rows from surviving above/below the new viewport. Owned-primary Inline publishes the first transient row after settled transcript content to the centralized `TerminalSession`; restore clears from that row down and resumes the invoking shell there instead of forcing the cursor to the physical bottom. This removes the terminal-height blank gap after short/resized Inline sessions while preserving settled transcript/history. The post-Phase-58 tmux smoke exercises real modifier editing, repeated Inline/Scrollback resizes, duplicate-artifact detection, and clean shell resumption.
