// Optional real VS Code qualification; invoke through test_editor_selection.py.
const assert = require("node:assert/strict");
const fs = require("node:fs");
const vscode = require("vscode");
const { Owner } = require("./owner.cjs");
const { captureSelection, prepareReview } = require("./selection.cjs");
const delay = ms => new Promise(resolve => setTimeout(resolve, ms));

async function until(read, label) {
  const deadline = Date.now() + 15000;
  do {
    const value = await read();
    if (value) return value;
    await delay(50);
  } while (Date.now() < deadline);
  throw new Error("Timed out waiting for " + label);
}

// Drive only the actual editor's user-facing input and approval controls.
async function renderer() {
  const targets = await (await fetch("http://127.0.0.1:" + process.env.AW_IDE_CDP + "/json/list")).json();
  const target = targets.find(t => t.type === "page" && t.url.includes("workbench"));
  assert(target, "Workbench renderer unavailable");
  const ws = new WebSocket(target.webSocketDebuggerUrl);
  await new Promise((resolve, reject) => {
    ws.onopen = resolve;
    ws.onerror = () => reject(new Error("Workbench connection failed"));
  });
  let id = 0;
  async function call(method, params) {
    const next = ++id;
    return new Promise((resolve, reject) => {
      const timer = setTimeout(() => finish(reject, new Error("Workbench response timeout: " + method)), 5000);
      function finish(fn, value) {
        clearTimeout(timer);
        ws.removeEventListener("message", receive);
        fn(value);
      }
      function receive(event) {
        const reply = JSON.parse(event.data);
        if (reply.id !== next) return;
        if (reply.error) finish(reject, new Error(reply.error.message));
        else finish(resolve, reply.result);
      }
      ws.addEventListener("message", receive);
      ws.send(JSON.stringify({ id: next, method, params }));
    });
  }
  async function evaluate(expression) {
    const response = await call("Runtime.evaluate", { expression, returnByValue: true });
    if (response.exceptionDetails) throw new Error(response.exceptionDetails.text);
    return response.result.value;
  }
  return {
    close: () => ws.close(),
    async instruction(text) {
      await until(() => evaluate(`(() => {
        const input = document.querySelector(".quick-input-widget input");
        if (!input || !input.getClientRects().length) return false;
        input.focus(); return true;
      })()`), "selection instruction");
      await call("Input.insertText", { text });
      await until(() => evaluate(`document.querySelector(".quick-input-widget input")?.value === ${JSON.stringify(text)}`), "typed instruction");
      // Use the editor's ordinary quick-input acceptance command.
      await vscode.commands.executeCommand("workbench.action.acceptSelectedQuickOpenItem");
    },
    async click(label) {
      try {
        await until(() => evaluate(`(() => {
          const button = [...document.querySelectorAll("button, [role=button], .monaco-button")].find(
            b => b.getClientRects().length && !b.disabled && b.getAttribute("aria-disabled") !== "true" &&
              (b.innerText?.trim() === ${JSON.stringify(label)} || b.getAttribute("aria-label") === ${JSON.stringify(label)}));
          if (!button) return false;
          button.click(); return true;
        })()`), label);
      } catch (error) {
        console.error("Workbench state:", (await evaluate("document.body.innerText")).slice(-2000));
        throw error;
      }
    },
    async contains(text) {
      await until(() => evaluate(`document.body.innerText.includes(${JSON.stringify(text)})`), text);
    },
  };
}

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
    fs.writeFileSync(process.env.AW_IDE_RESULT, JSON.stringify({ requests, receipts, version: vscode.version }));
    console.log("PASS: real VS Code, two reviews of two exact diffs, one multi-file transaction, whole stale review refused.");
  } finally {
    ui.close();
  }
};
