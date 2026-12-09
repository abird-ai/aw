// Optional real VS Code qualification; invoke through test_editor_selection.py.
const assert = require("node:assert/strict");
const fs = require("node:fs");
const vscode = require("vscode");
const { Owner } = require("./owner.cjs");
const { preparePrompt } = require("./conversation.cjs");
const { captureSelection, prepareReview } = require("./selection.cjs");
const { until, renderer } = require("./test_ui.cjs");

exports.run = async () => {
  const client = new Owner(process.env.AW_IDE_EXECUTABLE, process.env.AW_IDE_SOCKET);
  const marker = process.env.AW_IDE_MARKER;
  const extension = vscode.extensions.getExtension("aw-local.aw-selection");
  assert(extension);
  await extension.activate();
  const prefix = "🕊 ";
  const files = [];
  for (const [name, initial, eol] of [
    ["example.txt", "unsaved-" + marker, vscode.EndOfLine.CRLF],
    ["helper.txt", "helper-" + marker, vscode.EndOfLine.LF],
  ]) {
    const doc = await vscode.workspace.openTextDocument(vscode.Uri.joinPath(vscode.workspace.workspaceFolders[0].uri, name));
    const editor = await vscode.window.showTextDocument(doc);
    const suffix = (eol === vscode.EndOfLine.CRLF ? "\r\n" : "\n") + "keep this line";
    assert(await editor.edit(edit => {
      edit.replace(new vscode.Range(doc.positionAt(0), doc.positionAt(doc.getText().length)), prefix + initial + suffix);
      edit.setEndOfLine(eol);
    }));
    assert.equal(doc.getText(), prefix + initial + suffix);
    assert(doc.isDirty);
    files.push({ name, doc, initial, suffix });
  }
  const contents = () => files.map(file => file.doc.getText());
  const ui = await renderer();
  const requests = [];

  async function beginReview(texts, instruction) {
    const captures = [];
    for (let i = 0; i < files.length; i++) {
      const { name, doc } = files[i];
      const editor = await vscode.window.showTextDocument(doc);
      editor.selection = new vscode.Selection(0, prefix.length, 0, prefix.length + texts[i].length);
      captures.push(captureSelection(editor, name));
      await vscode.commands.executeCommand("awSelection.collect");
    }
    requests.push(prepareReview(await client.snapshot(), captures, instruction, "fixture-key"));
    const operation = vscode.commands.executeCommand("awSelection.reviewCollected");
    await ui.instruction(instruction);
    await ui.click("Send selection");
    return { operation };
  }

  async function checkDiff(index, original, replacement) {
    const pair = await until(() => {
      const tab = vscode.window.tabGroups.activeTabGroup.activeTab;
      if (!(tab?.input instanceof vscode.TabInputTextDiff) || tab.input.original.scheme !== "aw-selection-review") return null;
      const [key, coordinate] = tab.input.original.path.split("/").slice(1);
      if (coordinate !== String(index)) return null;
      const before = vscode.workspace.textDocuments.find(d => d.uri.toString() === tab.input.original.toString());
      const after = vscode.workspace.textDocuments.find(d => d.uri.toString() === tab.input.modified.toString());
      return before?.getText() === original && after?.getText() === replacement ? { before, after, key } : null;
    }, "exact diff for " + files[index].name);
    assert.match(pair.key, /^[0-9a-f-]{36}$/);
    assert.notEqual(pair.before.uri.toString(), pair.after.uri.toString());
    if (index === 0) requests.at(-1).input.request_id = pair.key;
    else assert.equal(requests.at(-1).input.request_id, pair.key);
  }

  async function review(texts, instruction, replacements) {
    const before = contents();
    const started = await beginReview(texts, instruction);
    for (let i = 0; i < files.length; i++) {
      await checkDiff(i, texts[i], replacements[i]);
      assert.deepEqual(contents(), before);
      if (i + 1 !== files.length) await ui.click("Review next");
    }
    return started;
  }

  try {
    const replacements = ["replacement-" + marker + "\r\nsecond line", "helper replacement-" + marker];
    const first = await review(files.map(f => f.initial), "Replace the selected text.", replacements);
    await ui.click("Apply to buffers");
    await first.operation;
    assert.deepEqual(contents(), replacements.map((text, i) => prefix + text + files[i].suffix));

    const second = await review(replacements.map(text => text.split(/\r?\n/)[0]),
      "Revise the new selection.", ["second replacement-" + marker, "second helper-" + marker]);
    const editor = await vscode.window.showTextDocument(files[1].doc);
    assert(await editor.edit(edit => edit.insert(new vscode.Position(0, 0), "concurrent edit: ")));
    const concurrent = contents();
    await ui.click("Apply to buffers");
    await second.operation;
    await ui.contains("The original document changed during review: helper.txt");
    assert.deepEqual(contents(), concurrent);
    assert(files.every(file => file.doc.isDirty));
    const receipts = [];
    for (const request of requests)
      receipts.push((await client.receipt(request.input.request_id)).receipt);
    const discard = vscode.commands.executeCommand("awSelection.discard");
    await ui.click("Discard");
    await discard;

    const request = preparePrompt(await client.snapshot(), "Stream an ordinary answer.", "fixture-key");
    const message = vscode.commands.executeCommand("awSelection.sendMessage");
    await ui.instruction(request.input.prompt);
    await ui.click("Send message");
    const live = await until(() => {
      const document = vscode.window.activeTextEditor?.document;
      return document?.uri.scheme === "aw-selection-review" && document.uri.path.endsWith("/conversation.txt") &&
        document.getText().includes("stream-start-" + marker) ? document : null;
    }, "ordinary streaming answer before settlement");
    request.input.request_id = live.uri.path.split("/")[1];
    assert(!live.getText().includes("stream-end-" + marker));
    assert(live.getText().includes("Observing original request"));
    fs.writeFileSync(process.env.AW_IDE_RELEASE, "observed");
    await message;
    await until(() => live.getText().includes("stream-end-" + marker) && live.getText().includes(" · completed"),
      "authoritative final answer");
    const result = await client.observe(request);
    assert.equal(result.turn.answer, "stream-start-" + marker + "\nstream-end-" + marker);
    assert.deepEqual(contents(), concurrent);
    fs.writeFileSync(process.env.AW_IDE_RESULT, JSON.stringify({ requests, receipts,
      conversation: { request, result }, version: vscode.version }));
    console.log("PASS: real VS Code selection reviews and live ordinary conversation.");
  } finally {
    ui.close();
  }
};
