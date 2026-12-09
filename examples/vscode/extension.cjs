const vscode = require("vscode");
const path = require("node:path");
const { Owner } = require("./owner.cjs");
const { captureSelection, unchanged, prepareSelection, acceptReceipt, reviewResult, applySelection } = require("./selection.cjs");

function activate(context) {
  let pending, busy = false;
  const previews = new Map();
  const output = vscode.window.createOutputChannel("AW Selection");
  const scheme = "aw-selection-review";

  context.subscriptions.push(output,
    vscode.workspace.registerTextDocumentContentProvider(scheme, {
      provideTextDocumentContent(uri) { return previews.get(uri.toString()) ?? ""; },
    }));

  function owner() {
    if (!vscode.workspace.isTrusted) throw new Error("A trusted workspace is required.");
    const config = vscode.workspace.getConfiguration("awSelection");
    // Only user/machine configuration can select the executable and socket.
    return new Owner(config.inspect("executable")?.globalValue, config.inspect("socket")?.globalValue);
  }

  async function inspect() {
    if (!pending) throw new Error("No selection request is retained in this editor.");
    const original = pending;
    const receipt = await vscode.window.withProgress({
      location: vscode.ProgressLocation.Notification, title: "AW: observing original selection request (Cancel detaches)",
      cancellable: true,
    }, async (_, token) => {
      const abort = new AbortController();
      const subscription = token.onCancellationRequested(() => abort.abort());
      if (token.isCancellationRequested) abort.abort();
      try {
        return (await original.owner.receipt(original.request.input.request_id,
          { wait: true, signal: abort.signal })).receipt;
      } finally { subscription.dispose(); }
    });
    const result = reviewResult(original.request, original.run, receipt, original.capture);
    if (!result) {
      vscode.window.showInformationMessage("No settled result yet. Check the original request; nothing was resubmitted.");
      return;
    }
    const { capture, request } = original;
    const name = path.basename(capture.path);
    const uri = side => vscode.Uri.from({ scheme, path: `/${request.input.request_id}/${side}/${name}` });
    const before = uri("before"), after = uri("after");
    previews.clear();
    previews.set(before.toString(), capture.text);
    previews.set(after.toString(), result.text);
    await vscode.commands.executeCommand("vscode.diff", before, after, `AW: ${capture.path} (selection review)`);
    const choice = await vscode.window.showInformationMessage(
      result.explanation.slice(0, 600) || "Review the proposed replacement.", "Apply to buffer", "Discard");
    if (choice === "Apply to buffer") {
      if (capture.document.isClosed) throw new Error("The original document closed. No edit was made.");
      const editor = await vscode.window.showTextDocument(capture.document);
      await applySelection(capture, editor, result.text);
    }
    // Dismissal is also a non-apply decision. Never save the document.
    pending = undefined;
  }

  function command(name, action) {
    context.subscriptions.push(vscode.commands.registerCommand(name, async () => {
      if (busy) return;
      busy = true;
      try { await action(); }
      catch (error) {
        vscode.window.showErrorMessage(`AW: ${error.message}${pending ? " · Original request: " + pending.request.input.request_id : ""}`);
      } finally { busy = false; }
    }));
  }

  command("awSelection.review", async () => {
    if (pending) throw new Error("Check or discard the retained original request first.");
    const editor = vscode.window.activeTextEditor;
    const folder = editor && vscode.workspace.getWorkspaceFolder(editor.document.uri);
    if (!folder || editor.document.uri.scheme !== "file")
      throw new Error("Select text in a local workspace file.");
    const client = owner();
    const relative = path.relative(folder.uri.fsPath, editor.document.uri.fsPath);
    const capture = captureSelection(editor, relative);
    const instruction = await vscode.window.showInputBox({ prompt: "What should change in the selection?" });
    if (!instruction?.trim()) return;
    const view = await client.snapshot();
    const request = prepareSelection(view, capture, instruction);
    const consent = await vscode.window.showWarningMessage(
      `Send the selected unsaved text and relative path to AW Session ${request.input.session_id}, model ${request.input.account_id}/${request.input.model}?`,
      { modal: true }, "Send selection");
    if (!consent) return;
    if (!unchanged(capture, editor)) throw new Error("The selected document changed. Select the current text again.");
    // Retain identity before submission; no transport error can trigger a second submit.
    pending = { owner: client, capture, request };
    output.appendLine(`Selection request ${request.input.request_id} · ${request.input.session_id}/${request.input.branch_id}`);
    pending.run = acceptReceipt(request, await client.submit(request));
    await inspect();
  });
  command("awSelection.recover", inspect);
  command("awSelection.discard", async () => {
    if (!pending) return;
    const choice = await vscode.window.showWarningMessage(
      "Discard local selection review? This does not cancel or undo the owner’s work.",
      { modal: true }, "Discard");
    if (choice) pending = undefined;
  });
}

module.exports = { activate };
