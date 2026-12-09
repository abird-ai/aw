const vscode = require("vscode");
const path = require("node:path");
const { Owner } = require("./owner.cjs");
const { captureSelection, validateSelections, requireCurrent, prepareReview,
  acceptReceipt, reviewResult, applyReview } = require("./selection.cjs");

function activate(context) {
  let pending, busy = false;
  let collected = [];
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
    const result = reviewResult(original.request, original.run, receipt, original.captures);
    if (!result) {
      vscode.window.showInformationMessage("No settled result yet. Check the original request; nothing was resubmitted.");
      return;
    }
    const { changes, explanation } = result;
    const { request } = original;
    previews.clear();
    for (let i = 0; i < changes.length; i++) {
      const { capture, text } = changes[i];
      const name = path.basename(capture.path);
      const uri = side => vscode.Uri.from({ scheme, path: `/${request.input.request_id}/${i}/${side}/${name}` });
      const before = uri("before"), after = uri("after");
      previews.set(before.toString(), capture.text);
      previews.set(after.toString(), text);
      await vscode.commands.executeCommand("vscode.diff", before, after, `AW: ${capture.path} (selection review)`);
      const last = i + 1 === changes.length;
      const accept = last ? (changes.length === 1 ? "Apply to buffer" : "Apply to buffers") : "Review next";
      const choice = await vscode.window.showInformationMessage(
        `Review ${i + 1}/${changes.length}: ${capture.path}. ${explanation.slice(0, 600)}`, accept, "Discard");
      if (choice !== accept) {
        pending = undefined;
        return;
      }
    }
    await applyReview(result, changes => {
      const edit = new vscode.WorkspaceEdit();
      for (const { capture, text } of changes) edit.replace(capture.document.uri, capture.range, text);
      return vscode.workspace.applyEdit(edit);
    });
    // No explicit save; editor autosave policy remains independent.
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

  function currentSelection() {
    const editor = vscode.window.activeTextEditor;
    const folder = editor && vscode.workspace.getWorkspaceFolder(editor.document.uri);
    if (!folder || editor.document.uri.scheme !== "file")
      throw new Error("Select text in a local workspace file.");
    const relative = path.relative(folder.uri.fsPath, editor.document.uri.fsPath);
    return { ...captureSelection(editor, relative), folder: folder.uri.toString() };
  }

  function requireNoPending() {
    if (pending) throw new Error("Check or discard the retained original request first.");
  }

  async function submit(captures) {
    requireNoPending();
    validateSelections(captures);
    requireCurrent(captures);
    const client = owner();
    const instruction = await vscode.window.showInputBox({ prompt: "What should change in the selection?" });
    if (!instruction?.trim()) return;
    const request = prepareReview(await client.snapshot(), captures, instruction);
    const consent = await vscode.window.showWarningMessage(
      `Send selected unsaved text and relative paths from ${captures.length} file(s) to AW Session ${request.input.session_id}, model ${request.input.account_id}/${request.input.model}?`,
      { modal: true, detail: captures.map(c => c.path).join("\n") }, "Send selection");
    if (!consent) return;
    requireCurrent(captures);
    pending = { owner: client, captures, request };
    if (captures === collected) collected = [];
    output.appendLine(`Selection request ${request.input.request_id} · ${request.input.session_id}/${request.input.branch_id}`);
    pending.run = acceptReceipt(request, await client.submit(request));
    await inspect();
  }

  command("awSelection.review", () => submit([currentSelection()]));
  command("awSelection.collect", async () => {
    requireNoPending();
    const next = [...collected, currentSelection()];
    validateSelections(next);
    requireCurrent(next);
    collected = next;
    vscode.window.showInformationMessage(`AW: ${collected.length} selected file(s) collected. Review collected selections to submit them together.`);
  });
  command("awSelection.reviewCollected", () => submit(collected));
  command("awSelection.recover", inspect);
  command("awSelection.discard", async () => {
    if (!pending && !collected.length) return;
    const choice = await vscode.window.showWarningMessage(
      "Discard local selection review? This does not cancel or undo the owner’s work.",
      { modal: true }, "Discard");
    if (choice) { pending = undefined; collected = []; }
  });
}

module.exports = { activate };
