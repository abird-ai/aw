// Optional real desktop exercise on the existing same-Turn Process fixture.
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vscode = require("vscode");
const { Owner } = require("./owner.cjs");
const { until, renderer } = require("./test_ui.cjs");

exports.run = async () => {
  const client = new Owner(process.env.AW_IDE_EXECUTABLE, process.env.AW_IDE_SOCKET);
  const root = vscode.workspace.workspaceFolders[0].uri.fsPath;
  const extension = vscode.extensions.getExtension("aw-local.aw-selection");
  assert(extension);
  await extension.activate();
  const ui = await renderer();
  try {
    const message = vscode.commands.executeCommand("awSelection.sendMessage");
    await ui.instruction(process.env.AW_IDE_PROMPT);
    await ui.click("Send message");
    const live = await until(async () => {
      const snap = await client.snapshot();
      return snap.pending?.steer && fs.existsSync(path.join(root, "tool-started")) ? snap : null;
    }, "original live Process and Turn");
    const target = live.pending.steer;
    const steer = vscode.commands.executeCommand("awSelection.steer");
    await ui.instruction(process.env.AW_IDE_STEER);
    await ui.click("Send steer");
    await steer;
    const key = await until(async () => (await ui.text()).match(/delivery accepted · Original steer: ([0-9a-f-]{36})/)?.[1],
      "accepted original steer");
    const active = await client.snapshot();
    assert.equal(active.pending.run_id, live.pending.run_id);
    assert.equal(active.pending.steer.turn_id, target.turn_id);
    fs.writeFileSync(path.join(root, "release-tool"), "");
    await message;
    await until(() => {
      const doc = vscode.window.activeTextEditor?.document;
      return doc?.uri.path.endsWith("/conversation.txt") && doc.getText().includes(process.env.AW_IDE_MARKER) &&
        doc.getText().includes(" · completed");
    }, "same original Turn settled");
    await vscode.commands.executeCommand("awSelection.checkSteer");
    await ui.contains("delivery applied · Original steer: " + key);
    const settled = await client.snapshot();
    assert.equal(settled.turns.length, 1);
    assert.equal(settled.turns[0].id, target.turn_id);
    const original = settled.saved;

    // Select a different active branch explicitly in the disposable fixture,
    // then browse the saved original without switching the execution owner.
    const alternate = await client.command(settled.instance, {
      op: "fork", expected_revision: settled.revision, name: "alternate",
    });
    assert.notEqual(alternate.saved.branch_id, original.branch_id);
    const browse = vscode.commands.executeCommand("awSelection.history");
    await ui.instruction(original.title);
    await ui.instruction(original.branch_name);
    await browse;
    const history = vscode.window.activeTextEditor?.document;
    assert.equal(history?.uri.path, "/history.txt");
    assert(history.getText().includes(original.session_id + "/" + original.branch_id));
    assert(history.getText().includes(process.env.AW_IDE_MARKER));
    assert(history.getText().includes(process.env.AW_IDE_PROMPT));
    const after = await client.snapshot();
    assert.equal(after.saved.branch_id, alternate.saved.branch_id);
    assert.equal(after.revision, alternate.revision);
    fs.writeFileSync(process.env.AW_IDE_RESULT, JSON.stringify({
      request_id: target.request_id, key, turn_id: target.turn_id, session_id: original.session_id,
      version: vscode.version,
    }));
  } finally {
    // Release only this disposable fixture's worker if a test assertion failed.
    fs.writeFileSync(path.join(root, "release-tool"), "");
    ui.close();
  }
};
