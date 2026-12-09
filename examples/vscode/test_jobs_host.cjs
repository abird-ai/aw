// Real editor consumer on the original interactive Process/Graph fixture.
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vscode = require("vscode");
const { Owner } = require("./owner.cjs");
const { Jobs } = require("./jobs.cjs");
const { until, renderer } = require("./test_ui.cjs");

exports.run = async () => {
  const env = process.env;
  const root = vscode.workspace.workspaceFolders[0].uri.fsPath;
  const owner = new Owner(env.AW_IDE_EXECUTABLE, env.AW_IDE_SOCKET);
  const extension = vscode.extensions.getExtension("aw-local.aw-selection");
  assert(extension);
  await extension.activate();
  const ui = await renderer();
  const jobs = await Jobs.current(owner);
  const receipts = [];

  async function message(text) {
    const operation = vscode.commands.executeCommand("awSelection.sendMessage");
    await ui.instruction(text);
    await ui.click("Send message");
    await operation;
    const view = await owner.snapshot();
    assert(!view.busy);
    const turn = jobs.origin + "/t:" + view.turns.at(-1).id;
    const children = await jobs.list(turn, "children");
    assert.equal(children.children.length, 1);
    return { turn, ref: children.children[0] };
  }

  async function browse(turn, ref, view, node) {
    const operation = vscode.commands.executeCommand("awSelection.browseJobs");
    await ui.instruction(turn, "Select admitted AW Turn");
    await ui.instruction("Browse finite Jobs", turn);
    await ui.instruction(ref, "Select original Process or Graph");
    await ui.instruction(view, "Stream for " + ref);
    if (node) await ui.instruction(String(node), "Graph node coordinate");
    const doc = await until(() => {
      const candidate = vscode.window.activeTextEditor?.document;
      return candidate?.uri.path.startsWith("/job/") && candidate.getText().includes(ref) ? candidate : null;
    }, "original Job view");
    return { operation, doc };
  }

  async function operation(command, label, instruction) {
    const started = vscode.commands.executeCommand(command);
    if (instruction) await instruction();
    await ui.click(label);
    await started;
    const doc = vscode.window.activeTextEditor?.document;
    assert(doc?.uri.path.startsWith("/job-operation/"), doc?.uri.path);
    const key = doc.uri.path.split("/").at(-1).replace(".json", "");
    const result = JSON.parse(doc.getText());
    assert.equal(result.state ?? result.disposition, "applied");
    await vscode.commands.executeCommand("awSelection.checkJobOperation");
    const lookup = await until(() => {
      const value = JSON.parse(vscode.window.activeTextEditor.document.getText());
      return value.operation_key === key ? value : null;
    }, "original keyed operation lookup");
    assert.deepEqual(lookup.operation.value, Object.fromEntries(Object.entries(result).filter(([k]) => k !== "original")));
    receipts.push({ key, result: lookup.operation });
    return result;
  }

  async function stdin(text, target) {
    return operation("awSelection.sendJobInput", "Send input", async () => {
      await ui.instruction(text == null ? "Close stdin (EOF)" : "Send text", "Input for " + target);
      if (text != null) await ui.instruction(text, "Process stdin");
    });
  }

  try {
    const process = await message("Run the fixture Process.");
    const running = await jobs.get(process.ref);
    assert.equal(running.value.job.kind, "process");
    const ready = await until(async () => {
      const page = await jobs.read(process.ref, "stderr", 0n);
      return Buffer.from(page.base64, "base64").toString() === "ready";
    }, "interactive Process ready");
    assert(ready);
    const watching = await browse(process.turn, process.ref, "stdout");
    const text = "one Process line λ";
    await stdin(text, process.ref);
    await stdin(null, process.ref);
    await watching.operation;
    await until(() => watching.doc.getText().includes("Observation finished."), "finite Process settlement");
    assert(watching.doc.getText().includes("Read 32771 raw bytes"));
    assert.equal(fs.readFileSync(path.join(root, "process-input"), "utf8"), text);
    // Retain exact bytes across pages via the same stock typed adapter.
    const payload = fs.readFileSync(path.join(root, "payload"));
    let offset = 0n, parts = [];
    for (;;) {
      const page = await jobs.read(process.ref, "stdout", offset);
      const bytes = Buffer.from(page.base64, "base64");
      parts.push(bytes);
      offset += BigInt(bytes.length);
      if (page.next_offset == null) { assert(page.writer_finished); break; }
      assert.equal(page.next_offset, String(offset));
    }
    assert.deepEqual(Buffer.concat(parts), payload);

    const graph = await message("Start the interactive Graph.");
    assert.notEqual(graph.turn, process.turn);
    const node = graph.ref + "/n:1";
    await until(async () => {
      const page = await jobs.read(node, "stderr", 0n);
      return Buffer.from(page.base64, "base64").toString() === "ready";
    }, "interactive Graph node ready");
    const graphWatch = await browse(graph.turn, graph.ref, "stdout", 1);
    const graphText = "one Graph line λ";
    assert.equal((await stdin(graphText, node)).value.target, node);
    assert.equal((await stdin(null, node)).value.target, node);
    await until(() => graphWatch.doc.getText().includes(graphText + "<EOF>"), "live Graph node output before cancellation");
    const cancelled = await operation("awSelection.cancelJob", "Request cancellation");
    assert.equal(cancelled.ref, graph.ref);
    await graphWatch.operation;
    // The cancelled node can lose stream authority. A fresh explicit root
    // inspection must not rebaseline or reopen that revoked stream.
    await until(async () => (await jobs.get(graph.ref)).value.job.settled, "Graph root settled");
    await vscode.commands.executeCommand("awSelection.inspectJob");
    const settled = await until(() => {
      const doc = vscode.window.activeTextEditor?.document;
      return doc?.uri.path.startsWith("/job/") && doc.getText().includes(graph.ref) &&
        doc.getText().includes('"state": "cancelled"') ? doc : null;
    }, "original Graph cancellation settled");
    assert(!settled.getText().includes(graphText + "<EOF>"));
    const snapshot = await owner.snapshot();
    assert.equal(snapshot.turns.length, 2);
    fs.writeFileSync(env.AW_IDE_RESULT, JSON.stringify({ origin: jobs.origin,
      session_id: snapshot.saved.session_id, receipts, version: vscode.version }));
  } finally {
    ui.close();
  }
};
