// Optional desktop workflow against the existing real maintenance fixture.
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vscode = require("vscode");
const { until, renderer } = require("./test_ui.cjs");

exports.run = async () => {
  const extension = vscode.extensions.getExtension("aw-local.aw-selection");
  assert(extension);
  await extension.activate();
  const workspace = vscode.workspace.workspaceFolders[0].uri.fsPath;
  const file = path.join(workspace, "tracked");
  const target = process.env.AW_IDE_HANDOFF_TARGET;
  const ui = await renderer();
  const doc = await vscode.workspace.openTextDocument(vscode.Uri.file(file));
  const unchanged = () => assert.equal(fs.readFileSync(file, "utf8"), "reviewed working");
  const emptyTarget = () => assert.deepEqual(fs.readdirSync(target), []);

  async function beginReview() {
    const operation = vscode.commands.executeCommand("awSelection.reviewHandoff");
    const preview = await until(() => {
      const editor = vscode.window.activeTextEditor;
      if (editor?.document.uri.scheme !== "aw-selection-review" || !editor.document.uri.path.endsWith("/handoff.txt"))
        return null;
      // The earlier review remains visible until the new unique one arrives.
      const key = editor.document.uri.path.split("/")[1];
      if (key === beginReview.lastKey) return null;
      return { doc: editor.document, key };
    }, "readonly Git review");
    beginReview.lastKey = preview.key;
    const text = preview.doc.getText();
    for (const value of ["reviewed staged", "reviewed working", "selected content",
      "Original request: " + preview.key, "Base: ", "Selected untracked: [\"selected.txt\"]", target])
      assert(text.includes(value), value);
    assert(!text.includes("excluded content"));
    assert.equal(preview.doc.isDirty, false);
    return { operation, ...preview };
  }

  try {
    // The review is disk-only; a dirty buffer must never be auto-saved.
    let editor = await vscode.window.showTextDocument(doc);
    assert(await editor.edit(edit => edit.insert(new vscode.Position(0, 0), "unsaved ")));
    await vscode.commands.executeCommand("awSelection.reviewHandoff");
    await ui.contains("Save or close unsaved text buffers");
    assert(doc.isDirty);
    unchanged();
    emptyTarget();
    await vscode.commands.executeCommand("workbench.action.files.revert");
    await until(() => !doc.isDirty, "discard fixture buffer");
    unchanged();

    // A newly dirty buffer also refuses confirmation of an existing preview.
    const unsaved = await beginReview();
    editor = await vscode.window.showTextDocument(doc);
    assert(await editor.edit(edit => edit.insert(new vscode.Position(0, 0), "unsaved ")));
    await ui.click("Create isolated Sandbox");
    await unsaved.operation;
    assert(doc.isDirty);
    unchanged();
    emptyTarget();
    await vscode.commands.executeCommand("workbench.action.files.revert");
    await until(() => !doc.isDirty, "discard fixture buffer");

    // A real disk edit after the preview invalidates its digest in AW.
    const stale = await beginReview();
    fs.writeFileSync(file, "changed since review");
    await ui.click("Create isolated Sandbox");
    await stale.operation;
    await ui.contains("Git review changed; review again");
    emptyTarget();
    assert.equal(fs.readFileSync(file, "utf8"), "changed since review");
    fs.writeFileSync(file, "reviewed working");
    const discard = vscode.commands.executeCommand("awSelection.discard");
    await ui.click("Discard");
    await discard;
    await vscode.window.showTextDocument(doc);

    const fresh = await beginReview();
    await ui.click("Create isolated Sandbox");
    await fresh.operation;
    await ui.contains("Created original handoff Sandbox");
    unchanged();
    assert.equal(fs.readFileSync(path.join(target, "code/tracked"), "utf8"), "reviewed working");
    assert.equal(fs.readFileSync(path.join(target, "code/selected.txt"), "utf8"), "selected content");
    assert(!fs.existsSync(path.join(target, "code/private.txt")));

    // The CLI owner has exited. Explicit recovery uses the original UUID.
    const recover = vscode.commands.executeCommand("awSelection.recoverHandoff");
    await ui.instruction(fresh.key);
    await recover;
    await ui.contains("Recovered original handoff Sandbox");
    assert.equal(vscode.workspace.workspaceFolders[0].uri.fsPath, workspace);
    unchanged();
    fs.writeFileSync(process.env.AW_IDE_RESULT, JSON.stringify({ request_id: fresh.key, version: vscode.version }));
  } finally {
    ui.close();
  }
};
