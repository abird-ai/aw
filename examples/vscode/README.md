# AW Selection Review for VS Code

This dependency-free, local example uses the stock same-user AW attachment.
It proposes one replacement for an explicitly selected, possibly unsaved text
range. It does not run a second Agent, read the on-disk file, grant tools, or
save the editor buffer.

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
2. The owner receives the instruction and the relative path, zero-based UTF-16
   range, document version, selected text and its SHA-256. Only the selected
   text is newly disclosed; the existing Agent conversation remains its context.
3. Review the before/after selection in the read-only diff. The replacement
   uses the captured document's line ending. Choose **Apply to buffer** to
   perform one version-checked editor edit; **Discard** or dismissal does
   not apply it. Save separately if desired. A changed version, even after
   undo, is a conflict, not an invitation to overwrite or rebase.

The progress notification observes the original receipt without polling or
resubmitting. Cancelling observation only detaches. **AW: Check Original
Selection Request** reads the same receipt after a disconnect; **AW: Discard
Local Review** forgets the in-memory selection without cancelling owner work.
The output channel reports request IDs, not document contents. A reload loses
the local edit capability. Inspect the saved owner result with
`aw attach --server-socket PATH --attach-receipt REQUEST_ID`; select the
current text again for a new review. No automatic replay or apply occurs.

The example deliberately uses a tool-free owner for buffer-only changes.
It does not yet embed the full conversation, steering, approvals, tool/Job
stream or multi-file IDE workflow. The stock owner remains the authority for
its selected account and grants.

## Qualification

From the repository root:

```sh
PYTHONDONTWRITEBYTECODE=1 python3 examples/sdk-client/test_editor_selection.py --aw target/debug/aw
```

This runs the actual stock owner, CLI attachment, Node consumer, and loopback
Responses provider. A small editor-port fixture substitutes only the editor
transaction. It checks unsaved Unicode range disclosure, the strict result,
one buffer replacement, conflict on concurrent typing, exact schema identity,
receipt recovery after restart, and unchanged on-disk bytes.

For the real desktop workflow, pass the VS Code desktop executable (not the
shell launcher) and use a host with Xvfb:

```sh
PYTHONDONTWRITEBYTECODE=1 python3 examples/sdk-client/test_editor_selection.py \
  --aw target/debug/aw --vscode /absolute/path/to/VSCode-linux-x64/code
```

The optional run creates a disposable profile and development host with a
loopback debugger. It exercises the extension's real instruction, consent,
diff and apply commands on an unsaved document; the second review detects
concurrent typing. The same owner fixture verifies both original receipts after
restart. Keep this test in an isolated execution environment. Host-specific
desktop flags can be supplied with `--vscode-arg=FLAG`; no desktop package or
normal user configuration is changed. VS Code 1.149.0 passed on L5.
