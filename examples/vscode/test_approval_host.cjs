// Real desktop approval decisions on the existing test-repair fixture.
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vscode = require("vscode");
const { Owner } = require("./owner.cjs");
const { until, renderer } = require("./test_ui.cjs");

exports.run = async () => {
  const env = process.env;
  const client = new Owner(env.AW_IDE_EXECUTABLE, env.AW_IDE_SOCKET);
  const root = vscode.workspace.workspaceFolders[0].uri.fsPath;
  const proposals = JSON.parse(env.AW_IDE_PROPOSALS);
  const extension = vscode.extensions.getExtension("aw-local.aw-selection");
  assert(extension);
  await extension.activate();
  const ui = await renderer();
  const decisions = [];
  const bash = env.AW_IDE_MODE === "bash";
  const file = path.join(root, bash ? "build/result" : "calc.py");
  const read = () => fs.existsSync(file) ? fs.readFileSync(file, "utf8") : null;
  const version = () => fs.existsSync(file) ? [fs.statSync(file).ino, fs.statSync(file).mtimeMs] : null;

  async function review(index, live, approve, stale = false) {
    const target = live.pending.approval;
    const before = read();
    const action = vscode.commands.executeCommand("awSelection.reviewApproval");
    const shown = await until(() => {
      const doc = vscode.window.activeTextEditor?.document;
      if (!doc?.uri.path.endsWith("/approval-" + target.request_sha256 + ".json")) return null;
      assert(!doc.isDirty);
      return JSON.parse(doc.getText());
    }, "exact read-only tool proposal");
    assert.equal(shown.status, "pending");
    assert.equal(shown.request_id, live.pending.steer.request_id);
    assert.equal(shown.turn_id, live.pending.steer.turn_id);
    assert.equal(shown.call_id, target.call_id);
    assert.equal(shown.request_sha256, target.request_sha256);
    assert.equal(shown.root, root);
    const proposal = proposals[index];
    if (bash) {
      assert.equal(shown.tool, "bash");
      assert.equal(shown.sandboxed, false);
      assert.deepEqual(shown.arguments, proposal);
    } else {
      assert.equal(shown.tool, "write");
      assert.equal(shown.path, proposal.path);
      assert.equal(shown.content, proposal.content);
      assert.equal(shown.expected_sha256, proposal.expected_sha256 ?? null);
      assert.deepEqual(shown.review_base, { status: proposal.expected_sha256 ? "matched" : "observed", text: before });
    }
    assert.equal(read(), before);
    await action;
    if (stale) fs.appendFileSync(file, "# concurrent workspace edit\n");
    const preserved = read(), originalVersion = version();
    const decision = vscode.commands.executeCommand("awSelection.decideApproval");
    await ui.click(approve ? "Approve once" : "Decline");
    await decision;
    const inspect = { op: "approval", action: "inspect", request_id: shown.request_id, ...target };
    const final = approve ? "consumed" : "declined";
    await until(async () => (await client.command((await client.snapshot()).instance, inspect)).status === final,
      "original durable decision");
    if (!approve || stale) {
      assert.equal(read(), preserved);
      assert.deepEqual(version(), originalVersion);
    }
    await vscode.commands.executeCommand("awSelection.checkApproval");
    const receipt = vscode.window.activeTextEditor?.document;
    assert(receipt?.uri.path.endsWith("/approval-receipt-" + target.request_sha256 + ".json"));
    assert.equal(JSON.parse(receipt.getText()).status, final);
    decisions.push({ inspect, final, turn_id: shown.turn_id });
  }

  async function start(prompt) {
    const before = await client.snapshot();
    const message = vscode.commands.executeCommand("awSelection.sendMessage");
    await ui.instruction(prompt);
    await ui.click("Send message");
    return { before, message };
  }

  async function waiting(previous) {
    return until(async () => {
      const snap = await client.snapshot();
      return snap.pending?.approval && snap.pending.approval.request_sha256 !== previous ? snap : null;
    }, "original pending approval");
  }

  try {
    if (bash) {
      const { message } = await start("Run the repository checks.");
      const first = await waiting();
      assert.equal(read(), null);
      await review(0, first, true);
      const second = await waiting(first.pending.approval.request_sha256);
      assert.equal(read(), env.AW_IDE_MARKER + "\n");
      await review(1, second, false);
      await message;
      const settled = await client.snapshot();
      assert.equal(settled.turns.length, 1);
      assert.equal(settled.turns[0].outcome, "failed");
      assert.equal(settled.turns[0].tool_records.length, 1);
      assert.equal(settled.turns[0].tool_records[0].call.id, first.pending.approval.call_id);
      assert.equal(read(), env.AW_IDE_MARKER + "\n");
    } else {
      const prompts = ["Fix the failing addition test.", "Revert the fix.", "Add a note to the repaired file."];
      for (let index = 0; index < prompts.length; index++) {
        const { message } = await start(prompts[index]);
        const live = await waiting();
        await review(index, live, index !== 1, index === 2);
        await message;
        const settled = await client.snapshot();
        assert.equal(settled.turns.length, index + 1);
        const turn = settled.turns.at(-1);
        assert.equal(turn.id, live.pending.steer.turn_id);
        assert.equal(turn.outcome, index === 1 ? "failed" : "completed");
        if (index === 0) assert.equal(turn.answer, env.AW_IDE_MARKER);
        if (index === 1) assert.deepEqual(turn.tool_records, []);
        if (index === 2) {
          assert.equal(turn.answer, "The file changed.");
          assert.equal(turn.tool_records[0].status, "failed");
        }
        assert.equal(read(), proposals[0].content + (index === 2 ? "# concurrent workspace edit\n" : ""));
      }
    }
    const view = await client.snapshot();
    fs.writeFileSync(env.AW_IDE_RESULT, JSON.stringify({ decisions, session_id: view.saved.session_id, version: vscode.version }));
  } finally {
    ui.close();
  }
};
