# AW Selection Review for VS Code

This dependency-free example uses the stock AW executable. Buffer review
proposes replacements for explicitly selected, possibly unsaved text ranges
through the same-user attachment. A separate offline command reviews and
creates an explicitly approved isolated Git Sandbox. Neither path runs a
second Agent, grants tools, or calls save on an editor buffer.

## Run

Start an idle private Linux SQLite owner with a provider that supports strict
final-answer schemas, for example:

```sh
aw agent --server-socket "$OWNER_SOCKET" --state-dir "$PRIVATE_STATE" \
  --workspace-directory "$PWD" --tools-mode off \
  --server-control --server-control-writes none --server-control-turns \
  --provider-profile openai-responses --model-id "$MODEL"
```

Use your existing authorized provider configuration. Place the socket in a
private directory. Open this example as an extension development path in VS
Code; no package installation or publication is required. For example:

```sh
code --extensionDevelopmentPath=/absolute/path/to/aw/examples/vscode /path/to/workspace
```

In the extension host's User Settings, explicitly set
`awSelection.executable` and `awSelection.socket` to absolute paths. For a
remote editor these refer to the extension host, not the local desktop.
The example requires a trusted workspace and does not accept a workspace
setting that selects an executable.

1. Select one nonempty range in a workspace file. Run **AW: Review Selected
   Text**, enter the instruction, and confirm the chosen Session and model.
   For multiple files, use **AW: Add Selected Text to Review** in each
   document, then **AW: Review Collected Selections**. Collect one range per
   distinct file in the same workspace folder (up to 16, within the shared
   64 KiB Input limit).
2. The owner receives the instruction and each relative path, zero-based
   UTF-16 range, document version, selected text and its SHA-256. Only the
   selected text is newly disclosed; the existing Agent conversation remains
   its context. A single strict answer contains one replacement per range in
   the original order.
3. Review each before/after selection in its read-only diff. Each replacement
   uses the captured document's line ending. For multiple files, **Review
   next** displays the next diff without applying any changes. **Apply to
   buffer(s)** submits one text-only, version-checked WorkspaceEdit after
   every review; **Discard** or dismissal applies nothing. If any captured
   document changes or closes, the entire review is refused. Save separately
   if desired; the editor's own autosave settings still apply.

The progress notification observes the original receipt without polling or
resubmitting. Cancelling observation only detaches. **AW: Check Original
Selection Request** reads the same receipt after a disconnect; **AW: Discard
Local Review** forgets collected ranges or an in-memory review without
cancelling owner work.
The output channel reports request IDs, not document contents. A reload loses
the local edit capability. Inspect the saved owner result with
`aw attach --server-socket PATH --attach-receipt REQUEST_ID`; select the
current text again for a new review. No automatic replay or apply occurs.

The example deliberately uses a tool-free owner for buffer-only changes.
The stock owner remains the authority for its selected account and grants.

## Live messages

**AW: Send Message** sends typed text to the selected idle durable owner
after confirmation of its Session, model and enabled tools. It does not
include the editor's text buffers automatically. The read-only turn view
displays the original request, live answer snapshots/deltas and tool names
and states. Snapshot replacement and the exact final Turn repair incomplete
local text. No model-private reasoning or raw tool arguments are rendered.
Updates are coalesced in the editor, not in the execution engine.

Cancelling observation detaches only. **AW: Check Original Message** uses
the retained exact Input, including the original owner instance, to resume
live observation or inspect the settled result after an owner restart.
An absent or still-accepted receipt is not retried. The local recovery
metadata is in memory; a reload does not recreate the original input.
Use the exact original JSON with `--attach-observe` for independent
recovery.

**AW: Browse Saved History** selects an authorized Session and exact branch
from the bounded catalog and displays its read-only retained ancestry
(prompt, answer, outcome and tool states). It does not switch the execution
owner.

**AW: Steer Running Turn** is independent of the live message observer.
It inspects the original Input plan, confirms the admitted Turn and sends
one keyed steering Input with the existing owner permission and revision
checks. **AW: Check Original Steer** inspects the same gesture; accepted
delivery is not yet applied. Retain the original request and gesture keys
shown in the output channel. The most recent gesture is retained in
memory; no automatic retry or new Turn is implied. Required questions
remain governed by the existing owner guard.

**AW: Queue Follow-up** confirms a separate Input after the original
running Turn. **Check Original Follow-up** shows its queue state and
admitted Turn ID, not a new prompt receipt. **Resume Original Follow-up**
requires the same pristine pending Input on the selected idle Agent;
the original owner checks all admission and reconciliation conditions
again. It never starts a new request to recover an uncertain one.

**AW: Answer or Skip Question** inspects the original question call,
shows its suggested answers and required dependent step, and confirms
an answer (suggested or free text) or explicit skip. Skip ends the
dependent Turn; independent Jobs retain their own lifecycle. **Check
Original Question** reads the original call status. The editor does
not bypass the owner's required-question guard.

One original gesture per composer kind and the latest question identity
are retained in memory. The output channel records their identifiers
and statuses. Discard only drops local metadata.

**AW: Review Tool Approval** opens the complete original pending
native Write or Bash proposal in a read-only JSON document, including
its call ID, digest, root, exact arguments or content and any separately
authorized review base. The owner must already select the relevant
approval policy. Inspect the whole document; with that proposal active,
**AW: Decide Reviewed Approval** opens the explicit approve-once/decline
confirmation. The editor neither runs the command nor saves buffers.
The owner enforces any file snapshot bound when it proposed the write.
Without one, a replacement can overwrite intervening edits.
**AW: Check Original Approval** displays the receipt for the latest
retained reference, including after reply loss; consumed means the
approval was used, not that execution succeeded. The output channel
records its original message, call and digest. No automatic reapproval.

## Typed Jobs

Enable the existing owner Control capabilities for the desired workflow
(`--server-control`, `--server-control-turn-history`, `--server-control-turns`
for Turn browsing/observation, plus the native finite Job grants).
Control writes remain independently selected by the owner.

**AW: Browse Jobs** selects an exact Agent Turn and, optionally, one of
its direct published Process/Graph roots. Choose state only or a named
output stream; a Graph stream requires an exact numbered node. The
observer uses conditional Job snapshots and inspection-only absolute
byte reads, without acknowledging or consuming output. The display is a
bounded UTF-8 preview (invalid bytes replaced, controls escaped) with
raw byte counts, retained/total sizes and truncation/finish status.
The local window is 64 comparisons and a 1 MiB raw output preview.
Cancellation of observation detaches; it does not cancel execution.
If output is refused, its cached preview is discarded. A stale or
denied root comparison stops observation; **AW: Inspect Selected Job
State** deliberately reads the original root without reopening its stream.

**AW: Observe Original Follow-up Turn** selects the admitted Turn from
the original queue receipt, not a subsequent active/latest Turn.
**AW: Send Selected Job Input** explicitly sends text or EOF to an
interactive Process or selected Graph node. **AW: Cancel Selected Job**
confirms the exact root or Turn. The operation receipt is separate from
execution settlement. **AW: Check Original Job Operation** inspects the
retained original key/origin, including after owner restart with writes
withdrawn. Unresolved operations are not silently overwritten or replayed.

The example retains the selected Job and most recent operation metadata
in memory. It does not implement durable output copying/ACK, arbitrary
binary export, full journal browsing, or general event-log replay.
For durable copying use the existing Rust SDK example.


## Review a worktree handoff

This is the existing offline `sandbox-derive` workflow, not an operation
on a live attached owner. Use an existing private Store with no running
owner, a private ordinary Git parent checkout, a fresh private named
destination and independently provisioned
[reviewed approval](../../.agents/docs/SDK.md#offline-reviewed-handoff).
The approval must name the complete source set and explicit untracked
selections. It is not generated by the editor.

In addition to `awSelection.executable`, set these extension-host User Settings:

- `awSelection.handoffStateDir`: absolute existing private Store directory.
- `awSelection.handoffApproval`: absolute private reviewed approval file.
- `awSelection.handoffParent`: exact canonical parent Sandbox ref.

**AW: Review Worktree Handoff** opens a read-only view of all approved
sources, pinned bases, destinations and exact Git Review lines, separated
into staged, unstaged and selected untracked changes. Retain the displayed
original request UUID. Inspect the complete review and choose **Create
isolated Sandbox** to confirm the exact digest, or **Discard** to do
nothing. A changed disk state is refused by AW. The editor does not
reconstruct or apply Git patches, choose a new destination, or open the
resulting checkout automatically.

This transfers disk state, not unsaved buffers. To avoid silent omission,
the example conservatively refuses the workflow when any open text
document is dirty, both before preview and before confirmation. The
operator must still exclude external writers (including editor autosave)
during each offline operation as required by the host approval. No save,
source grant or Agent retargeting is implied.

After a lost reply, **AW: Check Original Worktree Handoff** uses the
retained original client and key. After editor reload or a successful
handoff, enter the original UUID with the same Store, parent and approval
configured. This uses the original `--agent-recover` inspection route, not
another derive. The output channel records the key and resulting Sandbox
ref, not patch contents. Discard only forgets local state; it does not
delete, cancel or undo a child. Partial or modified results require
explicit host reconciliation.

## Qualification

Run the native debug examples from the workspace root. Resolve Cargo's target
once in the same shell and checkout as the builds, after setting any
worktree-specific `CARGO_TARGET_DIR`:

```sh
target_dir=$(cargo metadata --locked --no-deps --format-version 1 |
  python3 -c 'import json, sys; print(json.load(sys.stdin)["target_directory"])')
```

```sh
PYTHONDONTWRITEBYTECODE=1 python3 examples/sdk-client/test_editor_selection.py --aw "$target_dir/debug/aw"
```

This runs the actual stock owner, CLI attachment, Node consumer, and loopback
Responses provider. A small editor-port fixture substitutes only the editor
transaction. It checks two unsaved Unicode ranges, one strict result and
one two-file edit, refusal of the whole next review when the second document
changes, exact schema identity, receipt recovery and unchanged on-disk bytes.

For the real desktop workflow, pass the VS Code desktop executable (not the
shell launcher) and use a host with Xvfb:

```sh
PYTHONDONTWRITEBYTECODE=1 python3 examples/sdk-client/test_editor_selection.py \
  --aw "$target_dir/debug/aw" --vscode /absolute/path/to/VSCode-linux-x64/code
```

The optional run creates a disposable profile and development host with a
loopback debugger. It exercises the extension's real instruction, consent,
diff and apply commands on two unsaved documents; the second review detects
concurrent typing in one document and preserves both. The same fixture
then verifies live ordinary answer rendering with a flushed SSE response,
holding the final chunk until the first is displayed. The Node run also
detaches its observer before settlement. Original receipts and the exact
final ordinary Turn are recovered after owner restart. Keep this test in an isolated execution environment. Host-specific
desktop flags can be supplied with `--vscode-arg=FLAG`; no desktop package or
normal user configuration is changed. VS Code 1.149.0 passed on L5.

The existing real Git/SQLite maintenance integration fixture also has an
optional desktop handoff mode. With the stock executable, cached desktop
runtime, Python and Xvfb, run:

```sh
AW_GIT="$(command -v git)" AW_TEST_VSCODE=/absolute/path/to/code \
  cargo test --locked --offline -p aw-cli --test native_source_rpc \
  configured_construction_and_retention_stdio_use_original_owners -- --nocapture
```

The optional branch uses the same fixture repository and private approval,
the same desktop runner and workbench interaction helpers, and the real
extension commands. It exercises dirty-buffer refusal, exact review,
stale disk-state refusal, creation and original-key recovery. The routine
fixture continues to use only the CLI, without an editor dependency.


Optional live steering qualification reuses the existing real Process
fixture and desktop runner:

```sh
PYTHONDONTWRITEBYTECODE=1 python3 examples/sdk-client/test_web_steer.py \
  --aw "$target_dir/debug/aw" --native
PYTHONDONTWRITEBYTECODE=1 python3 examples/sdk-client/test_web_steer.py \
  --aw "$target_dir/debug/aw" --vscode /absolute/path/to/code
```

The native branch verifies stale targets, original keyed receipt lookup
and exact replay. The desktop branch exercises steering while observing
the same Turn, then browses a different saved branch without retargeting
the active Agent. Both verify the original delivery after owner restart.


The same optional desktop runner exercises queued follow-ups and required
question decisions. Use `test_web_followup.py --aw "$target_dir/debug/aw" --native
--restart` for the original pending Input cold-resume path, and
`test_web_followup.py --aw "$target_dir/debug/aw" --vscode /path/to/code` for
desktop queue/settlement. `test_web_question.py --aw "$target_dir/debug/aw"
--required answer|skip --vscode /path/to/code` selects either real
desktop decision (substitute one value for `answer|skip`). Both reuse
the existing private Process/provider fixtures.
