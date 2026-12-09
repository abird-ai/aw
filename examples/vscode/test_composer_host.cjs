// Real desktop commands on the existing follow-up / required-question fixtures.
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
  const file = name => path.join(root, name);
  const extension = vscode.extensions.getExtension("aw-local.aw-selection");
  assert(extension);
  await extension.activate();
  const ui = await renderer();
  const lookup = async command => client.command((await client.snapshot()).instance, command);

  async function followup(message, live) {
    const target = live.pending.steer;
    const queue = vscode.commands.executeCommand("awSelection.followup");
    await ui.instruction(env.AW_IDE_FOLLOWUP);
    await ui.click("Queue follow-up");
    await queue;
    const key = await until(async () => (await ui.text()).match(/queue pending · Original followup: ([0-9a-f-]{36})/)?.[1],
      "original queued follow-up");
    const inspect = { op: "followup", action: "inspect", request_id: target.request_id, key };
    const pending = (await lookup(inspect)).queue;
    assert.equal(pending.state, "pending");
    assert.equal(pending.turn_id, null);
    assert(!fs.existsSync(file("followup-started")));
    fs.writeFileSync(file("release-tool"), "");
    await message;
    await until(() => fs.existsSync(file("followup-started")), "separate follow-up Process");
    const running = (await lookup(inspect)).queue;
    assert.equal(running.state, "accepted");
    assert.equal(running.request_id, pending.request_id);
    assert.notEqual(running.turn_id, target.turn_id);
    await vscode.commands.executeCommand("awSelection.checkFollowup");
    await ui.contains("queue accepted · Turn " + running.turn_id);
    const watch = vscode.commands.executeCommand("awSelection.observeFollowupTurn");
    const observed = await until(() => {
      const doc = vscode.window.activeTextEditor?.document;
      return doc?.uri.path.startsWith("/job/") && doc.getText().includes("/t:" + running.turn_id) &&
        doc.getText().includes('"status": "running"') ? doc : null;
    }, "exact admitted follow-up Turn observation");
    fs.writeFileSync(file("release-followup"), "");
    await watch;
    await until(() => observed.getText().includes(env.AW_IDE_SECOND_MARKER) &&
      observed.getText().includes('"status": "completed"'), "original follow-up Turn result");
    const settled = await until(async () => {
      const view = await client.snapshot();
      return !view.busy && view.turns.length === 2 ? view : null;
    }, "two separate settled Turns");
    await vscode.commands.executeCommand("awSelection.checkFollowup");
    await ui.contains("queue settled · Turn " + running.turn_id);
    assert.deepEqual(settled.turns.map(turn => turn.id), [target.turn_id, running.turn_id]);
    assert.deepEqual(settled.turns.map(turn => turn.answer), [env.AW_IDE_MARKER, env.AW_IDE_SECOND_MARKER]);
    await vscode.commands.executeCommand("awSelection.resumeFollowup");
    await ui.contains("not pristine and pending");
    return { request_id: target.request_id, key, turn_id: running.turn_id,
      session_id: settled.saved.session_id, version: vscode.version };
  }

  async function question(message, live) {
    const target = live.pending.steer;
    const waiting = await until(async () => {
      const snap = await client.snapshot();
      const call = snap.pending?.tool_records?.find(record => record.call?.name === "ask_user" && record.status === "running")?.call;
      if (!call) return null;
      const inspect = { op: "question", action: "inspect", request_id: target.request_id, call_id: call.id };
      const result = await lookup(inspect);
      return result.status === "waiting" ? { inspect, result } : null;
    }, "required original question");
    assert.equal(waiting.result.question.question, env.AW_IDE_QUESTION);
    fs.writeFileSync(file("release-tool"), "");
    await until(() => fs.existsSync(file("independent-result")) &&
      fs.readFileSync(file("independent-result"), "utf8").trim() === env.AW_IDE_MARKER, "independent Process finished during question");
    assert(!fs.existsSync(file("premature.txt")));
    assert(!fs.existsSync(file("report.txt")));
    assert.equal((await lookup(waiting.inspect)).status, "waiting");
    const decision = vscode.commands.executeCommand("awSelection.answerQuestion");
    const skip = env.AW_IDE_RESOLUTION === "skip";
    await ui.instruction(skip ? "Skip and end Turn" : env.AW_IDE_ANSWER);
    await ui.click(skip ? "Skip and end Turn" : "Send answer");
    await decision;
    await message;
    await vscode.commands.executeCommand("awSelection.checkQuestion");
    await ui.contains("Question " + (skip ? "skipped" : "applied") + " · Original call: " + waiting.inspect.call_id);
    const settled = await client.snapshot();
    assert.equal(settled.turns.length, 1);
    assert.equal(settled.turns[0].id, target.turn_id);
    assert.equal(settled.turns[0].outcome, skip ? "failed" : "completed");
    assert(!fs.existsSync(file("premature.txt")));
    if (skip) assert(!fs.existsSync(file("report.txt")));
    else assert.equal(fs.readFileSync(file("report.txt"), "utf8"), env.AW_IDE_ANSWER);
    return { request_id: target.request_id, call_id: waiting.inspect.call_id, turn_id: target.turn_id,
      session_id: settled.saved.session_id, version: vscode.version };
  }

  try {
    const message = vscode.commands.executeCommand("awSelection.sendMessage");
    await ui.instruction(env.AW_IDE_PROMPT);
    await ui.click("Send message");
    const live = await until(async () => {
      const snap = await client.snapshot();
      return snap.pending?.steer && fs.existsSync(file("tool-started")) ? snap : null;
    }, "original running Process and Turn");
    const result = await (env.AW_IDE_MODE === "followup" ? followup(message, live) : question(message, live));
    fs.writeFileSync(env.AW_IDE_RESULT, JSON.stringify(result));
  } finally {
    fs.writeFileSync(file("release-tool"), "");
    if (env.AW_IDE_MODE === "followup") fs.writeFileSync(file("release-followup"), "");
    ui.close();
  }
};
