// Optional real VS Code qualification; invoke through test_editor_selection.py.
const assert = require("node:assert/strict");
const fs = require("node:fs");
const vscode = require("vscode");
const { Owner } = require("./owner.cjs");
const { captureSelection, prepareSelection } = require("./selection.cjs");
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
  const doc = await vscode.workspace.openTextDocument(vscode.Uri.joinPath(vscode.workspace.workspaceFolders[0].uri, "example.txt"));
  const extension = vscode.extensions.getExtension("aw-local.aw-selection");
  assert(extension);
  await extension.activate();
  let editor = await vscode.window.showTextDocument(doc);
  const prefix = "🕊 ", original = "unsaved-" + marker, suffix = "\r\nkeep this line";
  assert(await editor.edit(edit => {
    edit.replace(new vscode.Range(doc.positionAt(0), doc.positionAt(doc.getText().length)), prefix + original + suffix);
    edit.setEndOfLine(vscode.EndOfLine.CRLF);
  }));
  assert.equal(doc.getText(), prefix + original + suffix);
  assert(doc.isDirty);
  const ui = await renderer();
  const requests = [];
  const select = text => { editor.selection = new vscode.Selection(0, prefix.length, 0, prefix.length + text.length); };
  async function review(text, instruction, replacement) {
    select(text);
    requests.push(prepareSelection(await client.snapshot(), captureSelection(editor, "example.txt"), instruction, "fixture-key"));
    const operation = vscode.commands.executeCommand("awSelection.review");
    await ui.instruction(instruction);
    await ui.click("Send selection");
    const pair = await until(() => {
      const tab = vscode.window.tabGroups.activeTabGroup.activeTab;
      if (!(tab?.input instanceof vscode.TabInputTextDiff) || tab.input.original.scheme !== "aw-selection-review") return null;
      const before = vscode.workspace.textDocuments.find(d => d.uri.toString() === tab.input.original.toString());
      const after = vscode.workspace.textDocuments.find(d => d.uri.toString() === tab.input.modified.toString());
      return before?.getText() === text && after?.getText() === replacement ? [before, after] : null;
    }, "original and proposed diff documents");
    assert.notEqual(pair[0].uri.toString(), pair[1].uri.toString());
    const key = pair[0].uri.path.split("/")[1];
    assert.match(key, /^[0-9a-f-]{36}$/);
    requests.at(-1).input.request_id = key;
    return { operation };
  }

  try {
    const replacement = "replacement-" + marker + "\r\nsecond line";
    const first = await review(original, "Replace the selected text.", replacement);
    assert.equal(doc.getText(), prefix + original + suffix);
    await ui.click("Apply to buffer");
    await first.operation;
    assert.equal(doc.getText(), prefix + replacement + suffix);

    editor = await vscode.window.showTextDocument(doc);
    const second = await review("replacement-" + marker, "Revise the new selection.", "second replacement-" + marker);
    editor = await vscode.window.showTextDocument(doc);
    assert(await editor.edit(edit => edit.insert(new vscode.Position(0, 0), "concurrent edit: ")));
    const concurrent = doc.getText();
    await ui.click("Apply to buffer");
    await second.operation;
    await ui.contains("The original document changed during review");
    assert.equal(doc.getText(), concurrent);
    assert(doc.isDirty);
    const receipts = [];
    for (const request of requests)
      receipts.push((await client.receipt(request.input.request_id)).receipt);
    fs.writeFileSync(process.env.AW_IDE_RESULT, JSON.stringify({ requests, receipts, version: vscode.version }));
    console.log("PASS: real VS Code commands, two exact diff previews, one buffer edit and stale-version refusal.");
  } finally {
    ui.close();
  }
};
