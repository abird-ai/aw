# AW Selection Review for VS Code

This dependency-free, local example uses the stock same-user AW attachment.
It proposes replacements for explicitly selected, possibly unsaved text
ranges. It does not run a second Agent, read the on-disk file, grant tools, or
call save on an editor buffer.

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
It does not yet embed the full conversation, steering, approvals, tool/Job
stream or managed-worktree handoff. The stock owner remains the authority for
its selected account and grants.

## Qualification

From the repository root:

```sh
PYTHONDONTWRITEBYTECODE=1 python3 examples/sdk-client/test_editor_selection.py --aw target/debug/aw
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
  --aw target/debug/aw --vscode /absolute/path/to/VSCode-linux-x64/code
```

The optional run creates a disposable profile and development host with a
loopback debugger. It exercises the extension's real instruction, consent,
diff and apply commands on two unsaved documents; the second review detects
concurrent typing in one document and preserves both. The same owner fixture verifies both original receipts after
restart. Keep this test in an isolated execution environment. Host-specific
desktop flags can be supplied with `--vscode-arg=FLAG`; no desktop package or
normal user configuration is changed. VS Code 1.149.0 passed on L5.
