// Run through test_editor_selection.py against a real AW owner.
// Only the VS Code editor port is substituted; no provider/owner/receipt mocks.
const assert = require("node:assert/strict");
const { Owner } = require("./owner.cjs");
const { captureSelection, prepareSelection, acceptReceipt, reviewResult, applySelection } = require("./selection.cjs");

async function main() {
  const [executable, socket, marker] = process.argv.slice(2);
  const client = new Owner(executable, socket);
  const prefix = "🕊 ";
  const original = "unsaved-" + marker;
  const suffix = "\r\nkeep this line";
  const range = { start: { line: 0, character: prefix.length },
    end: { line: 0, character: prefix.length + original.length }, isEmpty: false };
  let buffer = prefix + original + suffix;
  let edits = 0;
  const document = {
    uri: { toString: () => "file:///workspace/example.txt" }, version: 7, eol: 2,
    isClosed: false, getText: selection => buffer.slice(selection.start.character, selection.end.character),
  };
  const editor = {
    document, selection: range, selections: [range],
    async edit(build) {
      build({ replace(selection, text) {
        edits++;
        buffer = buffer.slice(0, selection.start.character) + text + buffer.slice(selection.end.character);
        document.version++;
      }});
      return true;
    },
  };
  const captured = captureSelection(editor, "example.txt");
  const first = prepareSelection(await client.snapshot(), captured, "Replace the selected text.");
  await assert.rejects(client.submit({ ...first, expected_instance: "0".repeat(64) }), /instance changed/);
  assert.equal((await client.receipt(first.input.request_id)).receipt, null);
  const accepted = acceptReceipt(first, await client.submit(first));
  const firstReceipt = (await client.receipt(first.input.request_id, { wait: true })).receipt;
  const reviewed = reviewResult(first, accepted, firstReceipt, captured);
  assert.equal(reviewed.text, "replacement-" + marker + "\r\nsecond line");
  assert.equal(buffer, prefix + original + suffix);
  await applySelection(captured, editor, reviewed.text);
  assert.equal(edits, 1);
  assert.equal(buffer, prefix + reviewed.text + suffix);

  // The next proposal uses the current unsaved buffer; concurrent typing must win.
  range.end.character = prefix.length + ("replacement-" + marker).length;
  const next = captureSelection(editor, "example.txt");
  const second = prepareSelection(await client.snapshot(), next, "Revise the new selection.");
  await client.submit(second); // Deliberately discard the acceptance; recover by original key.
  buffer = "concurrent edit: " + buffer;
  document.version++;
  const concurrent = buffer;
  const secondReceipt = (await client.receipt(second.input.request_id, { wait: true })).receipt;
  const result = reviewResult(second, undefined, secondReceipt, next);
  assert.equal(result.text, "second replacement-" + marker);
  await assert.rejects(applySelection(next, editor, result.text), /document changed/);
  assert.equal(buffer, concurrent);
  assert.equal(edits, 1);
  process.stdout.write(JSON.stringify({ requests: [first, second], receipts: [firstReceipt, secondReceipt] }));
}

main().catch(error => { console.error(error); process.exitCode = 1; });
