# Session workspace UX

Base: `00747a71661ca34af8ae991746b2d650352893a6`

[Design](README.md) · [Files and Git](FILES.md) · [Agents and Activity](ACTIVITY.md)
· [Across machines](MACHINES.md)

## Committed

### `3894a53b`, `ab5302c6` — Native Settings

- [x] Group related rows only when they fit. Keep selection, mouse targets,
  values, help and shortcuts inside the same bounded form. Checked scrolling,
  ignored gaps, the five-size native gallery and the saved-shell PTY.
  Wait for the editor's save hint, not a word split by differential repaint.

### `2a65c061` — Local edit and family review

- [x] Show bounded exact replacement pairs and held preview comparisons
  in native file Activity. Keep the failed Batch parent, matched node,
  selected Turn and Job page distinct. No second path read or file archive.
- [x] Reach visible descendants in the Agents palette. Inspect a Session
  or Agent with Ctrl+O while busy and return to the original draft.
  No activation from inspection, no implied wait or inherited grant.

### `b59f50b3` — Idle-only Job inspection

- [x] Keep Activity readable without offering or queuing Job checks while
  the owner is pending, busy or failed. Require explicit inspection on return.

### `767d1104` — Bounded edit checks

- [x] Prioritize the selected mutation on native Recheck. Report partial
  coverage when the shared reader skips verification at the read limit.

### `8e3c75b0` — Launch Files navigation

- [x] Keep completed Files filters and selections across Git and Sessions
  in the same launch pane. Discard interrupted work and obsolete replies.

### `384e796a` — Filtered Activity

- [x] Check published Jobs for a selected File or Problems row's Turn.
  Restore the filter, tool selection and scroll position on Back.

### `715e44cb` — Same-path review

- [x] Check launch edits and the next draft across independent
  worktree, repository and temporary folder previews on Linux.

### `71e2aab3` — Local Job pages

- [x] Page published roots through the same owner, scroll the metadata
  and restart at the first page without accumulating earlier results.

### `f99cbb37` — Dirty launch repository

- [x] Separate an observed edit's restoration from staged and unstaged Git
  changes. Preserve the failed Batch parent and successful node link.

### `69d59e98` — Native family rail

- [x] Separate Main inspection and Resume for visible direct relatives.
  Keep the active draft in place during inspection.

### `e4894a27` — Activity return

- [x] Restore the original tool or Turn and viewport after Jobs. Keep
  wrapped Job references intact on narrow terminals.

### `fda85f97` — Local Jobs by Turn

- [x] Inspect the selected Turn's published finite roots in native Activity.
  Keep unavailable, empty, partial and unknown status distinct.

### `c4242733` — Changed selection

- [x] Keep the selected edit when another row leaves or returns on recheck.

### `d3b06556` — Remote Agent reads on two loopback nodes

- [x] Check distinct-member View withdrawal and grant expiry on native
  and Chrome. Keep Local draft, File and PTY independent of the reader.

### `fbd0fe10` — Cold open and first message

- [x] Confirm the unsent draft and pin survive cancelled setup and a
  loopback profile save. Check both saved roots after the first Turn.

### `26b3390e` — Mixed Batch edit

- [x] Check Changed, Touched and the original Job node through restoration
  without converting the parent failure into a success.

### `17ef436e` — Native Changed

- [x] Check observed Linux launch edits on request in **Changed**. Keep
  mixed and unavailable comparisons distinct from proven changes; restored
  paths remain in Touched. No worktree-wide attribution or stored copies.

### `1b2eb4f4` — Native File → Activity

- [x] Linux launch reader: open a file's observed calls, jump to the parent
  tool in Conversation and return to the source tab without sending input.

### `5e4d8855` — Native Touched

- [x] Linux launch reader: switch between Touched and All files. Filter
  observed paths locally and link Activity details to the parent tool.

### `20f42f2d` — Browse before setup

- Keep empty Resume and browsing independent of State creation. Check the
  launch folder at Start here and first use, and apply creation policy.

### `f7b65f22` — Native committed source

- Browse a pinned branch or HEAD in the launch checkout without changing
  live Files, Review, the index or the draft.

### `eaf4f5b9` — Local file Activity

- Link observed direct calls and successful Batch nodes to their exact
  parent in native Activity and standalone browser Files.

### `2c4863f6` — Native first send

- [x] Linux first send (2026-12-27): bare `aw w` used invalid zero
  scheduler limits outside Clap. Share the serial defaults with MCP.
  At 80×24, pin a file before setup, retain the draft through Connections,
  submit once to loopback, then open a second preview and return to the
  pin. No file contents sent or Session database created during browsing.
  All 17 PTYs and eight CLI/MCP checks passed, plus strict CLI Clippy.
  This covers the local first-send path, not the full startup audit.

### `af5ced43` — Native Session tree guidance

- Keep guidance visible in narrow and monochrome terminals.

### `919f227a` — Browser owner restart

- Keep saved tool records separate from current file evidence and exercise
  touch navigation back to the same Changed row.

### `f39bedf3` — Native Activity links

- Open an exact recorded tool in Conversation. Keep the originating row
  on return; ambiguous or absent headings fall back to the turn.

### `c4f40d57` — Native Git labels

- Show local and remote-tracking names first without changing selection
  or losing full-ref filtering.

### `2e784f12` — Cold Git and concurrent review

- Reopen a missing local preview through its original reader. Cover dirty
  subdirectories, linked worktree comparison, rename, replacement and deletion.

### `662259db` — Native and browser Session workspace

- [Native](../../docs/WORKSPACE.md#native-surfaces): browse-first `aw w`,
  Sessions, Command Center (including Automations and Machines), Overview,
  Activity, pinned views and Code review. Start in `src/workspace/ui/`.
- [Browser](../../docs/BROWSER-WORKSPACE.md#workspace-navigation): searchable
  session and delegation tree, Command Center List/Board, Watch, Automations,
  Machines, read-only inspection and return, Files/Git and Review. Overview
  includes named dashboards, checklist layouts and separately reviewed model
  summaries. Family Activity follows recorded delegation; current tools are
  live, but a saved run is not proof of a live Job or dependency.
- [Browser branch drafts](../../docs/BROWSER-WORKSPACE.md#read-only-agent-tabs)
  in `web/src/{main.jsx,branch-drafts.js,command-center.jsx,workspace-explorer.jsx}`.
  Resume/New Agent preserves text, selection, scroll and files or answer schema
  for saved private branches after owner confirmation. Up to 16 inactive drafts
  in tab memory only. Native keeps four inactive saved-branch editors in the
  running Workspace, keyed by Store, actor, Session and branch. No shared
  prompt publication or draft persistence. See `src/workspace/ui/drafts.rs`.
- [Find a Session across machines](MACHINES.md#find-a-session-not-a-server):
  browser Command Center → Sessions → Filter; native `Ctrl+K C`, `m`.
  One explicit Agents reader, recent branches only, with separate unavailable
  and empty states. Inspect opens an exact source pin; Esc can return to the
  invoking draft. No writer, execution, **On** or terminal selection.
- Native **Start here** opens only the unsent draft at the current local
  launch binding. Neither browser nor native can propose an arbitrary
  worktree or machine. A saved child run isn't proof of live work.

## Uncommitted

**Roadmap resumed by request; acceptance open.** [Handoff](../../docs/AW-LIVE-HARNESS-NEXT-AGENT-2026-12-10.md).
The checklist describes whole journeys. An open item can have working parts;
check the live tree before implementing. Keep the product usable at each step.

**Still open:** file attribution beyond an exact local reader and active drive,
Job coverage beyond direct local finite roots, non-foreground dependencies,
durable family evidence, cross-host membership and end-to-end checks. The browser
foreground snapshot is not a Job reader. Local file Activity needs the
standalone owner, not a paired Agent browser. Review missing owner contracts
before enabling any F action. Obtain visual and workflow acceptance on both
surfaces before closing this plan.

### Foreground work and local inspection

- [x] Native Now and History, observed foreground waits, typed node and
  Process facts, available retention and exact returns. Idle Jobs remain
  separate from the Agent's own authorized calls.
- [x] Show a pending Graph's actual condition in native Jobs. Distinguish
  the compiled rule (including grouped alternatives), missing results
  and met/unmet predicates at the owner's revision. No inference of a
  live Agent wait, grant, launch or skip.
- [x] Inspect local descendants by generation without switching the writer.
  Find saved editors by the Draft label, not their contents. F1 remote
  inspection and Command Center share the same nested Back path. Now
  returns only to a matching view; layout restore clears both histories.
- [x] Compare a held preview to the same Changed check. Attribute a resumed
  Agent's edits to an already open, exact additional root. Git review can
  switch staged/unstaged diffs and inspect HEAD without retargeting Files.
- [x] Browser Now → active command → Back. If the call has settled, follow
  only a unique matching Turn and call. A new run is not a substitute.

### Owner review

- Walk the local journeys in `target/debug/aw` on a disposable project.
  Native: `aw w` → Files → Git → Worktrees; inspect Activity on a saved
  Session and return with Esc. Check 105×32, 80×24 and `NO_COLOR=1`.
  Browser: explicit local Workspace owner → Files → Changed → Changes →
  Back at wide and phone widths. Check inspection vs Resume and draft focus.
- Confirm visual and workflow acceptance or list changes. This does not
  authorize effects or close unqualified journeys. Decide whether to scope
  the first acceptance to existing owner-backed operations. Live Job and
  wait controls, Fleet fan-out and cross-host effects require their own
  authority and verification. Do not infer those from working read paths.

### A · Open a directory without starting a conversation

- [x] Preserve quiet `aw`; expose Files and Git in the empty state. Open
  `aw w` directly on All files when appropriate. Respect explicit run/resume
  and saved-layout choices. Keep optional browser entry owner-admitted.
- [x] Audit startup and first-send boundaries in `src/main_full.rs`,
  `src/workspace/owner.rs` and `src/web.rs`. Defer mandatory onboarding and
  execution-only work on browse entry. Reuse the unsaved Host, scoped readers
  and exclusive Store; neither initialize absent history for browsing nor
  downgrade authorization to make the first screen work.
  Native absent State stays absent; the standalone browser still uses
  an exclusive Store without creating a Session. See the cold-open checks.
- [ ] Lazy launch-directory tree, search, source, status, worktrees, comparison,
  pins and independent root selection. Add **Start here** with explicit
  destination and unsent draft; protect failed setup, cancellation and resume.
  Offer **Ask about…** only with a reviewed, authorized disclosure path.
- [ ] Ship this as a useful browse-only workflow before requiring any Agent
  observation or new remote execution capability.

### B · Compose one workspace

- [ ] Use `crates/aw-workspace/src/layout.rs` and current native `Ui`,
  palette, surface and browser owners. Map Conversation / Files / Activity,
  Session library, family tree, Now and Review onto existing views. Preserve
  Files/Git independence, shortcuts, terminal custody and old layout behavior.
- [ ] Define shared target, scope, availability and action semantics for
  existing view types. Separate Open / Peek / Pin / Follow / Act; restore
  focus, filters, selection and scroll on Back. Keep current Agent and
  one labelled composer independent of inspection.
- [ ] Scope family summaries, delegated-child views and per-target drafts.
  Expose current authorized activation, input, interrupt and cancellation
  paths. Distinguish a missing capability from a busy or uncertain owner.
- [ ] Integrate scoped object search and contextual commands with keyboard,
  pointer, touch, responsive folding and accessibility. No alternate palette,
  second view runtime or new persistence format for presentation alone.

### C · Make the working set reviewable

- [ ] Extend typed file observations beyond the local launch reader to
  authorized additional places, descendants and remote sources. Preserve
  exact place, version, Agent, turn and call; mark unavailable evidence.
- [ ] Add **Working in…** for existing and proposed named Agent sources.
  Distinguish additional execution bindings from human places and context
  attachments. Follow the active owner contract; no common-ancestor grants.
- [ ] Complete Changed / Touched / All files and independent Git inventory.
  Handle overlapping roots, multiple repositories/worktrees, ordinary and
  temporary folders, held pins, authorized external leaves and revocation.
- [x] Browse committed trees and text through bounded `aw-git` snapshots.
  Keep comparison, immutable Review and live working tree/index separate.
  Native inspection is transient, at the exact local launch checkout only.
- [ ] Deliver Source / Changes / Activity with evidence-backed edit comparisons,
  retained-version policy and links back to tool calls. Distinguish attributable,
  pre-existing, mixed, external, reverted and unknown edits. No guessed diffs.

### D · Explain live work

- [ ] Project actual jobs, graph nodes, processes, invocations, waits,
  schedules, watches, Events and Agent inputs from their existing owners.
  Keep stable cross-links, separate clocks/cursors, bounded log reads,
  redaction and partial states. No acknowledgment on inspection.
- [ ] Implement prioritized Now line, expandable dependency summary,
  Activity Now / History, timing, details, output and supported action flows.
  Route process input, Agent input, cancellation and approvals independently.
- [ ] Implement **When … → …** inspection and authorized creation/management
  where supported. Distinguish source settlement, recurrence, subscription,
  pending delivery, accepted input, execution and final settlement.

### E · Make multiple machines feel like one workspace

- [ ] Start with the existing protected readers in `src/awnet/`,
  `src/workspace/remote.rs` and browser surfaces. Unify discovery, direct
  remote browse before chat, authorized Session library, exact family links
  and participation sheet. Keep unsupported remote data visibly incomplete.
- [ ] Separate library filters, Workspace **On** followers, pinned objects
  and proposed execution placement. Add machine-aware drill-down and
  cross-host Files/Git inventory with bounded independent source loading.
- [ ] Resolve hosted, peer and virtual Fleet bindings through `aw-store`
  resources. Add an admitted aggregate read path before enabling the Fleet
  Workspace entry currently refused by the CLI. Support differing paths,
  unbound members, member revisions, same-name collisions and per-source loss.
- [ ] Integrate machine-specific Job summaries and Agent control only through
  verified owner adapters. Show limited capabilities explicitly. Exercise
  source replacement, withdrawal, partition, late replies and reconciliation
  without a second writer, hidden migration, inferred success or effect replay.

### F · Complete effectful workflows behind their own gates

- [ ] Review with the relevant owner before adding any missing authority,
  remote command, storage, layout or wire contract. Preserve established
  CAS/writer epochs, journaling, disclosure, recovery and feature cuts.
  No schema, JSONL, public API or protocol change is authorized by this plan.
- [ ] Qualify checkout switching and new-worktree actions separately from
  branch browsing. Require exact admission and explicit intent. Do not reuse
  managed child checkout machinery as an unrestricted human mutation API.
- [ ] Qualify remote child messaging, live controls, multi-target stop and
  continue-elsewhere independently from remote read access. Require explicit
  origin and authorized context transfer. Distinguish source availability
  from permission to execute or disclose.
- [ ] Qualify Fleet placement, per-member runs and result inspection with
  pinned membership/bindings and explicit policy. No inferred fan-out,
  cross-store wake, merged filesystem, automatic synchronization or rollback.
- [ ] Keep unavailable workflows disabled with explanations until qualified.
  Record missing owner capabilities as open work, not a pass for read-only UI.
  Update owning CLI, Workspace, Git, browser and runtime docs with actual
  supported behavior and limitations when implementation lands.

## Tests and verification

- [x] A1 Linux, locked/offline `cargo test --lib --bins` for Agent Core,
  Providers, Store, Tools and CLI: 1,985 passed, five ignored. After
  preserving the Rust coordinate pairs alongside native rules, 69 focused
  CLI, Tools and adapter tests passed. Workspace format, strict all-target
  Clippy and Full build passed.
- [x] Final `tests/native_tui_pty.py` selection: 10/10. Five Activity Job
  cases including a FIFO-held Graph → pending Read → settlement. Verified
  the original Job ID after repaint, no private output in UI or model.
  Also checked Files/Git independence, worktrees at 80×24, committed
  source, mixed edits and monochrome focus. No automatic follow or ACK.
- [x] Installed A1 Full `b057f1ea`, Chrome/Xvfb
  [coding fixture](../../docs/BROWSER-WORKSPACE.md#use-aw-for-daily-coding):
  Now → exact running command → Back. After restart, Files → Changed →
  Changes → Back focused the same row at 390×780 with touch emulation.
  Git changes stayed visible; no reconstructed attribution or terminal
  launch. Not owner acceptance or physical phone testing.

**Foreground and navigation · Linux x86_64**

- Workspace and CLI taxonomy: 257 passed, one measurement ignored.
  Workspace-only build passed with dead-code warnings; Full strict Clippy
  and 28 PTYs passed. F1 → Now showed a FIFO-held `jobs_get` settlement
  wait only while pending. No process output reached the model or inspector.
- 245 Node tests passed. Chrome/Xvfb followed the running Bash call past
  an earlier failure, returned to that call and completed the coding,
  approval, Files and concurrent review journeys. Not owner UX acceptance.

**Local review · `2a65c061` · Linux x86_64**

- `cargo test --locked --offline -j 2 -p aw-cli --bin aw workspace::`:
  252 passed, one measurement ignored. Two real View-only branches on
  a projected family: inspect child and grandchild, hide the intermediate
  Session and disarm the result, return to the busy writer's draft.
  Not a live delegation, child control or dependency test.
- `AW_TEST_BINARY="$AW_BIN" python3 -B tests/native_tui_pty.py -v`:
  28/28. A mixed Batch showed only the successful node's replacements.
  External change, held preview, Ctrl+R, Job check and independent Git
  comparisons passed. The first assertion expected literal spaces;
  accept cursor movement between words on differential repaint.
- Combined development pass before the final Workspace follow-up:
  `cargo test --locked --offline -j 2 -p aw-cli --lib --bin aw --test
  http_providers -p aw-tools-adapter -p aw-providers -p aw-tools-fs-unix
  -p aw-platform-unix`: 1,461 passed including three focused reruns,
  four ignored. Restored the missing pinned Bash and `/usr/bin/env`
  inside the disposable runner for those three tests.
- Final affected sources: formatting and strict Clippy passed.
  `cargo check -p aw-cli --no-default-features --features workspace --bin aw`
  passed with the existing `config_path` and `authorize_decision` warnings.

**Job checks during a Turn · `b59f50b3` · Linux**

- On `767d1104`, Activity offered Jobs while the second Turn held the
  owner. The failed shortcut left a busy warning even after completion.
  Use the owner's current idle check for both presentation and admission.
  No deferred request. The feed and its filters stay usable.
- `cargo test --locked --offline -j 2 -p aw-cli --bin aw -- workspace::`:
  252 passed, one ignored, including pending keyboard and pointer refusal.
  Formatting, strict CLI Clippy and Workspace-only compilation passed
  (two existing warnings).
- `AW_TEST_BINARY="$AW_BIN" python3 -B tests/native_tui_pty.py -v`: 28/28
  plus three paired repeats of the held reply and Process settlement.
  Corrected split busy-label markers. After release the action named
  Turn 2; selecting Turn 1 returned its exact Graph. Draft intact, three
  loopback requests and no Job output in either UI or provider input.

**Selected edit beyond the read limit · `767d1104` · Linux**

- On `8e3c75b0`, all 33 Batch edits succeeded, but Recheck left the last
  file unverified even though Enter could preview the external edit.
  The shared reader now marks skipped checks partial. Native Recheck
  prioritizes the selected mutation within 32 reads. An observed read
  alone remains ineligible.
- Locked, offline `cargo test -j 2`: `-p aw-tools-adapter -p aw-surfaces
  --lib` (355 + 35 passed), `-p aw-cli --lib -- web::` (188 passed, two
  ignored) and `-p aw-cli --bin aw -- workspace::` (252 passed, one ignored).
  Formatting, strict affected Clippy and Workspace-only compilation passed
  (two existing warnings).
- `AW_TEST_BINARY="$AW_BIN" python3 -B tests/native_tui_pty.py -v`: 27/27
  plus three repeats after correcting split terminal repaint markers.
  File 33 showed the external edit, file 32 became unchecked, restoration
  cleared file 33 and the two provider requests contained no external bytes.

**Launch Files navigation · `8e3c75b0` · Linux**

- On `384e796a`, switching to Sessions and back lost Changed and selected
  the first row of All files. The same launch pane and container now keep
  completed navigation state, not pending work. Rebinding that reader or
  restoring a layout discards it. No change to remote or added root access.
- `cargo test --locked --offline -j 2 -p aw-cli --bin aw -- workspace::`:
  252 passed, one ignored. Checked completed and cancelled searches, old
  replies, history loss and retired comparison requests. Formatting,
  strict CLI Clippy and Workspace-only compilation passed (two existing
  warnings).
- `AW_TEST_BINARY="$AW_BIN" python3 -B tests/native_tui_pty.py -v`:
  26/26 plus three repeats of both switches. Sessions → Files opened
  the selected mixed edit. Git → Files restored the Touched filter
  and its file's Activity after viewing staged and unstaged changes.
- `python3 -B examples/sdk-client/test_remote_workspace.py --aw "$AW_BIN" --native`:
  two loopback owners passed replacement, reconnect, revocation and
  unavailable Review checks. Original Local File, draft and shell survived.

**Filtered Activity → Turn Jobs · `384e796a` · Linux**

- On `715e44cb`, a selected Batch in File Activity had no Turn Jobs
  action. **b** now checks only an explicit File or Problems selection.
  **Esc** restores the filter, original row and scroll in current history.
  Losing the source file retires the inspection.
- `cargo test --locked --offline -j 2 -p aw-cli --bin aw -- workspace::`:
  252 passed, one ignored. Problems skipped a later unrelated Turn and
  survived a recheck. Formatting, strict CLI Clippy and the Workspace-only
  check passed (two existing warnings).
- `AW_TEST_BINARY="$AW_BIN" python3 -B tests/native_tui_pty.py -v`:
  26/26 plus three mixed Batch repeats after synchronizing on the idle
  owner and the Jobs action. The failed synchronous Batch had an observed
  node but no published root. Returned to its tool in Conversation and
  back to the restored file. No extra request or Git index change.

**Same-path review · Linux on `71e2aab3`**

- `AW_TEST_BINARY="$AW_BIN" python3 -B tests/native_tui_pty.py -v`:
  26/26 plus three repeats of the cross-repository check.
- Reviewed a linked checkout and a second repository. Changed still
  opened the launch Batch edit. A separate plain folder showed its own
  temporary copy. All four `note.txt` versions and three Git indexes
  matched expectations. Browsing made no request; sending the returned
  draft included none of the other paths or content in the loopback
  requests. No additional Agent root or multi-root attribution tested.

**Local Job pages · `71e2aab3` · Linux**

- At `f99cbb37`, a Turn published nine distinct Graphs; only eight
  were reachable. **Next page** continues the same Turn through the
  owner's opaque cursor. **b** starts a fresh first page. No page
  accumulation, output, ACK or fallback on failed continuation.
- `cargo test --locked --offline -j 2 -p aw-cli --bin aw -- workspace::`:
  252 passed, one ignored. Checked the pointer target, pending and stale
  selection, settlement and reference rendering. Formatting, strict CLI
  Clippy and the Workspace-only check passed (two existing warnings).
- `AW_TEST_BINARY="$AW_BIN" python3 -B tests/native_tui_pty.py -v`:
  25/25 and four repeats of both Job navigation tests. Matched all nine
  references over 8 → 1 → 8, scrolled an 18-row view and retained the
  draft. Two loopback requests, no output content. After early fixture
  failures, wait for the idle footer (not Touched) and compare full
  repaints, not differential runs of adjacent IDs.

**Dirty launch repository · `f99cbb37` · Linux**

- One mixed Batch, three distinct pre-existing versions. Restoring the
  working preimage removed the file from Changed, not Touched. Neither
  the failed path nor an external rename destination became a touch.
  Activity retained node 2 and its failed parent. Git showed the renamed
  file as untracked and both HEAD → index and index → working diffs.
  Index bytes unchanged; no staged, committed or concurrent contents
  in either loopback request.
- `AW_TEST_BINARY="$AW_BIN" python3 -B tests/native_tui_pty.py -v`: 24/24
  plus three focused repeats on the `69d59e98` CLI. Distinct marker bytes
  avoided a repaint skipping an unchanged letter. Multi-root review remains open.

**Native family rail · `69d59e98` · Linux**

- Separate **Inspect Main** from **Resume Main** for a direct parent or
  child Session. Use the saved branch ID. A missing Main never selects
  another fork. No claim that Main is the originating delegation branch.
- Projected parent, child and grandchild: checked direct links, stale
  Resume refusal and exact command target. A real SQLite View-only reader
  opened the projected child during a busy owner snapshot. Esc returned
  to the same editor and caret without parking it or requesting activation.
  Not a live child run, writer transfer or remote inspection.
- `cargo test --offline --locked -j 2 -p aw-cli --bin aw -- workspace::`:
  252 passed, one ignored. `cargo test --offline --locked -j 2 -p aw-workspace
  --tests`: 76 passed. Formatting, strict CLI Clippy, Workspace-only check
  (two existing warnings) and all 24 native PTYs passed.

**Activity return and Job references · `e4894a27` · Linux**

- Reproduced on `17e60dda`: Back selected the Turn instead of its Batch
  tool. Down then checked the same Graph instead of the next Turn. An
  80-column render also dropped a character from a wrapped Job reference.
- Preserve the original row and viewport across checks in one history;
  wrap references inside the output inset and scrollbar. The Workspace
  test command below passed 251, one ignored. Formatting, strict CLI
  Clippy and Workspace-only check passed (two existing warnings).
- `AW_TEST_BINARY="$AW_BIN" python3 -B tests/native_tui_pty.py -v`: 24/24
  plus four repeats of the two-Turn check. One earlier repeat sent F1
  during resize; wait for the draft at 80×24 with `NO_COLOR=1` first.
  Back through Jobs selected the original Batch; Down reached Turn 2.

**Local finite Jobs by Turn · `fda85f97` · Linux**

- `17e60dda` extended the PTY run: 24/24 plus two Process repeats. Bash emitted
  a private marker and waited on a fixture FIFO. Before and after release,
  Activity showed the same Turn and Process handle, 0/1 then settled OK
  1/1 on explicit recheck. No marker in the PTY or either loopback request.
  Memory-only inspection reported unavailable, not an empty page.
- Activity → All → **b** uses the bound SQLite owner's `jobs.list` and
  immediate `jobs.get` for the displayed Turn. Up to eight published roots
  per page, five-second request budget. This is not a process scan,
  output reader, wait inventory, ACK path or remote control.
- `AW_TEST_BINARY="$AW_BIN" python3 -B tests/native_tui_pty.py -v`: 23/23
  plus three repeats of the new two-Turn check. Wait for saved history,
  not the earlier completion event. Turn 2 had no published Jobs. Turn 1
  showed its Graph, canonical reference and 1/1 finished. Enter returned
  to Conversation with the draft intact. No output bytes or extra request.
- `cargo test --locked --offline -j 2 -p aw-cli --bin aw -- workspace::`:
  250 passed, one ignored. Checked hidden synchronous success, stale
  history and unknown before/after settlement. Formatting, strict CLI
  Clippy and Workspace-only check passed (two existing warnings).

**Changed selection · `c4242733` · Linux**

- Reproduced on `d3b06556`: after restoring the preceding edit, Enter
  opened `third.txt` instead of the selected `note.txt`. Track the path
  within the visible history, not the row in one check. Re-entry through
  Touched also preserved selection when the preceding edit reappeared.
- `AW_TEST_BINARY="$AW_BIN" python3 -B tests/native_tui_pty.py -v`: 22/22
  after matching the opened preview rather than differential label paint.
  `cargo test --locked --offline -p aw-cli --bin aw -- workspace::`: 249
  passed, one ignored. Formatting, strict CLI Clippy and the Workspace-only
  check passed (two existing dead-code warnings).

**Native Changed · `17ef436e`**

- Linux, isolated, `-j 2 --locked --offline`: `cargo test -p aw-tools-adapter
  -p aw-surfaces --lib` passed 355 + 35. `cargo test -p aw-cli --lib --bin aw
  -- workspace:: web::` passed 249 + 188, three ignored. Covered other
  readers, replaced roots, missing versions, blind writes and restoration.
  Strict Clippy on those packages' libraries and binaries, formatting and
  Workspace-only check passed (two existing reduced-build warnings).
- `AW_TEST_BINARY="$AW_BIN" python3 -B tests/native_tui_pty.py -v`: 21/21
  after matching file rows instead of a heading split by terminal repaint.
  A real local edit, external overwrite, deletion and restoration required
  no additional provider request. The Chrome approval journey below passed
  with the shared inspection path. No stored content or remote attribution.
- `26b3390e` switched the PTY to a mixed Batch. All 21 passed
  again on the same binary. The failed edit stayed out of Touched.
  Restoring the successful edit removed it from Changed, not Activity:
  node 2 still linked to the failed Batch. Two fixture requests total.
- `test_remote_workspace.py --aw "$AW_BIN" --native --native-expiry`
  passed on two loopback nodes. A real grant deadline cleared the remote
  File and Reviews without Local fallback. Local file and original shell
  PID survived. No remote execution or Workspace lens claim.

**Local journeys · `1b2eb4f4`**

- `python3 -B examples/sdk-client/test_web_approval.py --aw "$AW_BIN"
  --chrome "$CHROME"` passed in Xvfb: repair, concurrent review, decline,
  Stop, cold recovery, mixed Batch, native Activity and cold file history.
- `python3 -B examples/sdk-client/test_remote_workspace.py --aw "$AW_BIN"
  --native` passed with two loopback nodes. Verified remote branch and
  worktree selection, retained Review, replacement and revocation without
  Local fallback. The original local Session, draft and shell survived.
  With `--chrome "$CHROME"` instead, the same fixture passed disconnect,
  reconnect, source replacement, revocation and the new grant's expiry.
  This is not cross-host execution or remote terminal custody.

**Native File → Activity · 2026-12-27**

- Linux launch reader: `cargo test --locked --offline -p aw-cli --bin aw
  -- workspace::` passed 248, one ignored. The filtered view hides other
  paths even in the same Batch, keeps its failed status, and omits
  ambiguous parents. The source tab and path must still match on Back.
- `python3 -B tests/native_tui_pty.py -v` passed all 20 after adjusting
  markers for differential repaint. A local read opened its tool in
  Conversation. Two Esc presses returned via Activity to the file. The
  draft and request count stayed unchanged. Strict CLI Clippy, format and
  Workspace-only check passed (two existing reduced-build warnings).
  This covers observed calls, not edit comparisons or external attribution.

**Native Touched · 2026-12-27**

- Linux, locked/offline `aw-cli --bin aw -- workspace::`: 248 passed,
  one ignored. Latest operation per path, root listing, cursor stability
  and mixed Batch links covered. No durable or remote projection.
- Loopback Ollama read: filter without listing unobserved files, preview,
  return to All files, preserve the draft and refuse ordinary quit.
  Adjusted PTY markers for differential repaint. Both first-send paths
  passed three consecutive runs, then all 20 native PTYs passed.
  Strict CLI Clippy passed. Changed attribution remains separate.

**Native browse entry and first use · 2026-12-27**

- Bare `aw w` with Workspace policy and empty Resume leave absent SQLite
  history alone. Preview works with an unavailable key. First use resolves
  the creation Workspace under the same owner. Same-Session Resume keeps
  its policy override; switching Sessions clears it.
- Use the retained directory identity (`23e3241c`) for **Start here** and
  fresh local Agent startup. Linux replacement tests preserved the old
  reader and draft, refused rebind and did not start a Session.
- Locked offline CLI tests: one initial remote Files read denial. All three
  remote projections passed in isolation; the full rerun with eight test
  threads passed 519, one ignored. Cause of the first denial unconfirmed.
- All 19 isolated Linux PTYs passed, including the loopback first send.
  Adapter 357 and Unix filesystem 47 passed. Formatting, strict affected
  Clippy and Workspace/minimal checks passed (existing reduced-build
  warnings). No native Windows run, live account setup or UX acceptance.

**Native committed source · 2026-12-27**

- `cargo test --offline --locked -p aw-cli --bin aw -- workspace::`:
  244 passed, one ignored. `cargo test --offline --locked -p aw-git --tests`:
  35 passed. Covered branch and detached HEAD pins, ref changes, unavailable
  tip, cursor/filter restoration, sibling panes, cancellation, checkout
  replacement and refusal above the launch directory.
- Full CLI in an isolated Linux home: `python3 -B tests/native_tui_pty.py`
  passed all 18 with Bash available. Verified committed vs live text and
  scrolling, unchanged index and working file, no Session database.
  Formatting, strict CLI Clippy and Workspace-only check passed (existing
  reduced-build warnings). No remote snapshots, durable pins or attachment.

**Local file Activity · 2026-12-27**

- Linux launch reader: keep bounded resolved paths and version evidence for
  this exact Actor, Session, branch, physical root and reader. Show successful
  direct calls and individually successful Batch nodes in native Activity
  and standalone browser Files. A mixed parent remains failed. No shell,
  post-drive callbacks, stored file bodies or reconstructed history.
- Locked/offline: adapter 357, Surfaces 35, Web 188 (two ignored), native
  Workspace 239 (one ignored), native PTYs 17, six Node suites 198 passed.
  Formatting, strict affected Clippy, Workspace/Web feature cuts and Vite
  production build passed. Reduced builds have existing warnings.
- Rendered Chrome approval journey: the missing-path trial stopped at
  Graph preparation. A binary read instead exercised a mixed Batch.
  Only successful nodes 1 and 3 linked back to the parent. Verified direct
  writes, Git Review, native Activity return and empty cold file history.
  No owner acceptance or remote attribution implied.

- [x] Plan-only `python3 -B` Markdown check: relative links and anchors,
  headings, fences and trailing whitespace passed on the uncommitted design.
  No application changes, builds or runtime qualification.

- [x] Initial browser draft slice, before the combined checkpoint: `node --test tests/web*.test.mjs`
  passed (236). Rebuilt `web/dist` and `target/debug/aw`. The isolated
  [Chrome coding fixture](../../docs/BROWSER-WORKSPACE.md#use-aw-for-daily-coding)
  passed against that binary with a loopback provider, including New Agent,
  Inspect, both Resumes and backward selection. Additional isolated Chromium
  checks passed at 390 px and for rejected switches and external writer changes.
  No live provider, installation or deployment.

**Combined checkpoint · `662259db`** (root dev shell, Linux,
synthetic HOME/XDG, isolated Git and loopback fixtures):

- Passed `bash scripts/bootstrap.sh` (disposable npm install), `cargo fmt
  --all -- --check`, `python3 -B tests/release_output.test.py` (8),
  `node --test tests/web*.test.mjs` (237). Rebuilt `web/dist` via
  `npm --prefix web run build` (identical output in a clean build) before
  `cargo build -j 2 --offline --locked -p aw-cli --bin aw`.
- `cargo test -j 2 --offline --locked --workspace --no-fail-fast -q`
  ran before final presentation and draft changes. Four targets couldn't
  execute in the isolated runner: debug/examples and rustdoc's temp
  executables weren't mounted. With read-only mounts, `cargo test -p
  aw-context-example --example recent_pinned` and `cargo test --workspace
  --doc` passed. No remaining test failures from that sweep; not a clean
  single-run gate on the final tree. Later full reruns lacked a verified
  exit; repeated the changed CLI suites below.
- Passed `cargo clippy -p aw-cli --lib --test jobs_list -- -D warnings`
  and `cargo check -p aw-cli --bin aw --no-default-features` alone and
  with `--features minimal`, `workspace` or `web` (feature-cut warnings).
  Final `cargo test -j 2 --offline --locked -p aw-cli --lib --bin aw
  --no-fail-fast -q` passed (285 + 493, four ignored), including
  duplicate machine names, unavailable listing, draft isolation, exact return
  and narrow layouts. `AW_TEST_BINARY=… python3 -B tests/native_tui_pty.py`
  passed (13) against rebuilt `target/debug/aw`. Daily build untouched.
- Same full binary: `python3 -B examples/sdk-client/test_web_approval.py
  --aw "$AW_BIN" --chrome "$CHROME"` passed paired repair, approvals,
  Steer/Queue, Stop, Git Review, draft switches and cold recovery. Fresh
  standalone owner passed browse/setup cancel, one first send without
  implicit file context, pin, exact read/write calls, staged + unstaged,
  external edit, restored preimage and no stale attribution after rename.
- Same full binary: `examples/sdk-client/test_remote_workspace.py --aw
  "$AW_BIN" --agents` passed separately with `--agent-native` and
  `--agent-chrome "$CHROME" --agent-expiry`. Two AwNodes, filtered Inspect,
  peer loss/recovery, source replacement, native revoke, delayed Chrome
  reply past expiry. Native verified 105×32 and 80×24, exact file pin,
  shell PID and two independent fork carets; Chrome verified 390 px touch
  and backward selection after Esc. Separate `--native` and `--chrome`
  same-path Files/Git runs passed earlier in the sweep.
**Cold Git and concurrent review · after `dda3aa10`**

- Native `aw w` in a dirty subdirectory: Files stayed inside it. Git showed
  the index-to-working-tree diff and worktree list. No Session database,
  checkout or index change. A longer branch name clipped after the ref
  prefix at 105×32; see the narrow Git checks below.
- Standalone Chrome: Git denied implicit access above the directory.
  With the checkout root explicitly selected, a linked worktree comparison
  left Files and **Start here** on the launch root. Rename withdrew the
  preview. Reselecting its replacement used to return the failed view;
  it now revalidates the same reader. Historical edits stayed distinct from
  replacement bytes; deletion cleared the preview again. No history followed
  the moved file.
- Passed `node --test tests/web*.test.mjs` (237), frontend and full CLI
  rebuilds, native PTY (14) and the Chrome approval command above.
  Later checks above cover bounded Linux direct and Batch observations.
  Full edit attribution, unrelated temporary files, child navigation and
  owner review on both surfaces remain open.

**Narrow native Git · after `2e784f12`**

- In Worktrees and Branches, display short local names and distinguish
  remote-tracking refs with `remote:`. Full refs and original inventory
  items still drive filtering and selection.
- `cargo fmt --all -- --check`, full CLI rebuild, isolated `aw-cli --bin aw`
  Workspace tests (226 passed, one ignored) and native PTY (14) passed.
  Verified the same `ui/preview` checkout at 105×32 and 80×24 and its
  Branches row. Unit coverage distinguishes equal local and tracking names.
- `examples/sdk-client/test_remote_workspace.py --aw "$AW_BIN" --native`
  passed real branch comparison, worktree selection and retained Review,
  peer replacement and revocation with the original local shell and draft.

**Native Activity · after `c4f40d57`**

- Select a recorded tool or prompt by position in the original history.
  Jump to the rendered heading or fall back to the turn. No new output,
  live Job read, writer change or acknowledgment. Esc keeps the selection.
- Formatting and full build passed. Isolated `aw-cli --bin aw` tests for
  `workspace:: tui::agent_chrome:: tui::inline::`: 256 passed, one ignored.
  Covered two bash calls, Problems filtering, wrapped output, draft and
  stale selection. Workspace-only and minimal checks passed with warnings.
- PTY (14) and combined Chrome approval passed. After the browser owner
  exited, `aw --ui-mode workspace --session-id ID` reopened that Session
  with tools off. Activity opened its recorded write at 105×32 and returned
  without another provider request or recreating the deleted file.
  The two-AwNode `--agents --agent-native` journey also passed, including
  denial, source replacement and the original local shell and draft.

**Cold file history · after `f39bedf3`**

- Full Chrome approval command passed. Restore the exact approved bytes
  externally after owner exit. The next owner showed the saved answer,
  empty Touched, staged + unstaged **Other changes**, no edit attribution.
  Touch at 390 px opened Changes and returned focus to that same row.
  Confirmed unchanged replacement, index and provider count. This covers
  loss of owner-local observations, not durable history or process tracing.

**Narrow and monochrome · after `919f227a`**

- Fixed clipped empty Session tree instructions. Loaded tree rows retain
  their original horizontal navigation. Formatting, full build, Workspace
  tests (226 passed, one ignored) and native PTY (15) passed. The same
  resize/return flow uses `Up/Down` in monochrome, with no colour escapes.
- Ran `ux_v15_native_gallery_preserves_identity_and_resize_state` with
  TTY stdout and `NO_COLOR=1` (150 frames). Sampled System-theme Activity,
  Review, Agent, file, Session tree and overflow tabs at 80×24: default
  foreground/background; both tree instructions visible. Redirected stdout
  alone does not exercise the native terminal fallback.

**End-to-end qualification.** A passing product gate covers the tested
revision, not the unchecked journeys or owner acceptance. Reuse the
existing fixtures and record commands, results and revision here.

- [x] **Cold open → first message · Linux, `fbd0fe10`.** Isolated
  plain folder and dirty subdirectory, preview, Git comparisons and
  worktrees. Browser Git required an explicit checkout root. No inference
  or terminal request on browse, no checkout edits. After exit, no native
  database; standalone web retained its Store with zero Sessions, Agent
  rows or history nodes. Cancelled and completed setup in the same draft
  on both surfaces. Explicit Send created one Session and Turn with the
  intended working directory and tool root, pin intact, no file context.
  - `AW_TEST_BINARY="$AW_BIN" python3 -B tests/native_tui_pty.py -v`: 21/21.
  - `python3 -B examples/sdk-client/test_web_approval.py --aw "$AW_BIN"
    --chrome "$CHROME"`: passed including cold recovery. Filling all fields
    in one browser task left a required field empty; separate actions passed.
    Loopback profiles only, not live onboarding or owner acceptance.
- [ ] **Review under concurrent edits.** Two repositories, linked worktree,
  plain tree and temporary file. Exercise staged + unstaged, existing dirt,
  attributable write, concurrent external edit, rename/revert/delete and
  missing history. Compare exact versions and Git inventory; confirm no
  sibling access, attribution by shell text or automatic context inclusion.
  Native launch restoration and same-path human review passed above.
  Held-preview comparison and exact replacement pairs passed locally.
  Cross-root attribution, external leaves and history gaps remain open.
- [ ] **Follow the cause.** Parent, child, grandchild, independent drafts,
  busy/read-only and controllable cases. From Now inspect process output,
  originating turn and changed file; return, steer or interrupt the intended
  turn. Verify no stdin/Agent confusion, accidental ACK or parent retarget.
  Include alarm without wake, delivered wake, held input and unknown result.
- [x] **Distinct member · two Linux loopback nodes.** Built the Store
  helper with `cargo test --locked --offline -p aw-store --test store
  --no-run`. `python3 -B examples/sdk-client/test_remote_workspace.py --aw
  "$AW_BIN" --agents --agent-chrome "$CHROME" --agent-native --member-store
  "$STORE_TEST"` passed. Both renderers lost the withdrawn View after
  source replacement. Fresh discovery showed only the original author;
  Session membership, head and device grant survived. Device revoke then
  denied that author. [Scope](../workspace-views/REMOTE-DEVICE-TRUST.md#21-distinct-member-withdrawal).
- [x] **Across hosts · protected reads on two loopback nodes.** Same
  command with `--agent-expiry` instead of `--member-store "$STORE_TEST"`.
  Both dormant snapshots went stale, refreshed on the exact branch and
  cleared at grant expiry. A held successful Chrome reply did not revive
  the pin. The Session machine filter did not retarget Files, the draft or
  shell. Chrome re-read the exact Local pin after denial; native retained
  that pin, two fork drafts and its shell PID. See the same-path Files/Git
  checks at `1b2eb4f4` and `17ef436e` above for independent view selection.
  No physical cross-host, general **On** lens or remote control claim.
- [ ] **Cross-host Workspace.** With multiple actual admitted endpoints, test
  one Agent using a remote tool vs a linked remote child, different roots,
  unbound/changed membership,
  partial failure and lost reply. Check member-specific results, no duplicate
  child or automatic resubmission. Require separate execution evidence for
  each newly enabled effect; leave external-host gates open if unavailable.
- [ ] **Presentation acceptance.** Walk the same scenario in wide, 105×32,
  80×24 and narrow browser views. Verify keyboard-only, pointer/touch,
  readable focus, no-colour states, no jumping under updates, pinned split
  and terminal resize. Confirm slow peer or large tree doesn't block local
  input. Review visual quality with the owner on both surfaces.
- [x] **Rust and native follow-up · `f99cbb37`, `b59f50b3`.** Linux root dev
  shell, `cargo fmt --all -- --check` and `cargo test --workspace --locked
  --offline -j 2 --no-fail-fast`: `--lib --bins --tests --example recent_pinned`
  (`--test-threads=8`, 3,493 passed, 24 ignored across 123 targets) and
  `--doc` (12 passed across 41 targets, no outer runner).
  `AW_TEST_BINARY="$AW_BIN" python3 -B tests/native_tui_pty.py -v` passed
  24/24 then 28/28 on the respective workspace-built CLIs, with isolated
  HOME, XDG, temporary files, Git repositories and loopback networking.
- [x] **Additional Linux checks · `b59f50b3`.** Of the 24 ignored tests,
  19 passed separately: [Node and SQLite](../harness-trial-foundations-2026-12-20/TODO.md#tests-and-verification)
  (13), [SDK copy, dotlink and Bubblewrap](../dl200-unified-jobs-agent-events-2026-11-20/TODO.md)
  (5) and the Store helper in the distinct-member command above (1).
  Native and Chrome dropped the withdrawn pin without retargeting the
  local draft. Not run: four publication/contention measurements and the
  separate two-UID namespace test.
  `python3 -B examples/sdk-client/test_web_approval.py --aw "$AW_BIN"
  --chrome "$CHROME"` passed repair, recovery, first send, mixed Batch
  Activity and cold file history. No release or owner acceptance implied.
- [x] **Combined product gate · `1b2eb4f4`.** Linux root dev shell, isolated
  HOME/XDG and loopback. `bash scripts/bootstrap.sh` (108 locked packages),
  `cargo fmt --all -- --check`, `python3 -B tests/release_output.test.py`
  (8) and `node --test tests/web*.test.mjs` (238) passed.
  `npm run --prefix web build` matched the embedded distribution.
  [Build instructions](../../docs/BUILD-STATUS.md#validate-the-current-candidate).
  `cargo test -j 2 --offline --locked --workspace --no-fail-fast` split
  between `--lib --bins --tests --example recent_pinned` (3,489 passed,
  24 ignored across 123 targets) and `--doc` (12 passed across 41 targets).
  Rustdoc ran in its own sandbox, without the outer test runner. All 20
  native PTYs, strict CLI Clippy and the Workspace-only check passed.
  No visual acceptance, live provider, release or deployment implied.
