// Run through test_editor_selection.py against a real AW owner.
// Only the editor transaction is substituted.
const assert = require("node:assert/strict");
const fs = require("node:fs");
const { Owner } = require("./owner.cjs");
const { preparePrompt, Conversation } = require("./conversation.cjs");
const { captureSelection, prepareReview, acceptReceipt, reviewResult, applyReview } = require("./selection.cjs");

const prefix = "🕊 ";
function buffer(path, text, eol) {
  const suffix = eol === 2 ? "\r\nkeep this line" : "\nkeep this line";
  const state = { text: prefix + text + suffix };
  const range = { start: { line: 0, character: prefix.length },
    end: { line: 0, character: prefix.length + text.length }, isEmpty: false };
  const document = {
    uri: { toString: () => "file:///workspace/" + path }, version: 7, eol, isClosed: false,
    getText: selection => state.text.slice(selection.start.character, selection.end.character),
  };
  return { path, suffix, state, editor: { document, selection: range, selections: [range] } };
}

async function main() {
  const [executable, socket, marker, release] = process.argv.slice(2);
  const client = new Owner(executable, socket);
  const files = [buffer("example.txt", "unsaved-" + marker, 2), buffer("helper.txt", "helper-" + marker, 1)];
  const capture = () => files.map(f => captureSelection(f.editor, f.path));
  const contents = () => files.map(f => f.state.text);
  let transactions = 0;
  function transact(changes) {
    transactions++;
    for (const { capture, text } of changes) {
      const file = files.find(f => f.editor.document === capture.document);
      const { start, end } = capture.range;
      file.state.text = file.state.text.slice(0, start.character) + text + file.state.text.slice(end.character);
      file.editor.document.version++;
    }
    return true;
  }

  const captured = capture();
  const first = prepareReview(await client.snapshot(), captured, "Replace the selected text.");
  await assert.rejects(client.submit({ ...first, expected_instance: "0".repeat(64) }), /instance changed/);
  assert.equal((await client.receipt(first.input.request_id)).receipt, null);
  const accepted = acceptReceipt(first, await client.submit(first));
  const firstReceipt = (await client.receipt(first.input.request_id, { wait: true })).receipt;
  const reviewed = reviewResult(first, accepted, firstReceipt, captured);
  const replacements = ["replacement-" + marker + "\r\nsecond line", "helper replacement-" + marker];
  assert.deepEqual(reviewed.changes.map(change => change.text), replacements);
  assert.deepEqual(contents(), captured.map((c, i) => prefix + c.text + files[i].suffix));
  await applyReview(reviewed, transact);
  assert.equal(transactions, 1);
  assert.deepEqual(contents(), replacements.map((text, i) => prefix + text + files[i].suffix));

  for (let i = 0; i < files.length; i++)
    files[i].editor.selection.end.character = prefix.length + replacements[i].split(/\r?\n/)[0].length;
  const next = capture();
  const second = prepareReview(await client.snapshot(), next, "Revise the new selection.");
  await client.submit(second); // Discard acceptance; recover by original key.
  files[1].state.text = "concurrent edit: " + files[1].state.text;
  files[1].editor.document.version++;
  const concurrent = contents();
  const secondReceipt = (await client.receipt(second.input.request_id, { wait: true })).receipt;
  const result = reviewResult(second, undefined, secondReceipt, next);
  assert.deepEqual(result.changes.map(change => change.text), ["second replacement-" + marker, "second helper-" + marker]);
  await assert.rejects(applyReview(result, transact), /document changed.*helper.txt/);
  assert.deepEqual(contents(), concurrent);
  assert.equal(transactions, 1);
  const request = preparePrompt(await client.snapshot(), "Stream an ordinary answer.");
  const conversation = new Conversation(request);
  conversation.accept(await client.submit(request));
  // Detach the actual observing subprocess while the original Turn is live.
  const abort = new AbortController();
  let partial = false;
  await assert.rejects(client.observe(request, { signal: abort.signal, onPacket(packet) {
    conversation.packet(packet);
    if (conversation.answer === "stream-start-" + marker) {
      partial = true;
      abort.abort();
    }
  }}));
  assert(partial, "must observe the partial answer before settlement");
  fs.writeFileSync(release, "observed");
  conversation.reset();
  const settled = await client.observe(request, { onPacket: packet => conversation.packet(packet) });
  assert(conversation.finish(settled));
  assert.equal(conversation.answer, "stream-start-" + marker + "\nstream-end-" + marker);
  // Exact status lookup refuses a changed Input even with the original key.
  await assert.rejects(client.observe({ ...request, input: { ...request.input, prompt: "Other" } }), /owner rejected request \(409\)/);
  process.stdout.write(JSON.stringify({ requests: [first, second], receipts: [firstReceipt, secondReceipt],
    conversation: { request, result: settled } }));
}

main().catch(error => { console.error(error); process.exitCode = 1; });
