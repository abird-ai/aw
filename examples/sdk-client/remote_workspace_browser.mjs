// Optional real renderer qualification for Workspace and daily coding workflows.
// No mocked Workspace responses or renderer internals. Only DOM controls and
// controlled delays/loss of real replies to exercise lifetime boundaries.
import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { readFile } from "node:fs/promises";
import { join } from "node:path";
import { createInterface } from "node:readline";
import { setTimeout as delay } from "node:timers/promises";

const [chrome, profile, origin, target, marker] = process.argv.slice(2);
const browser = spawn(chrome, [
  "--no-sandbox", "--disable-dev-shm-usage", "--disable-gpu",
  "--disable-background-networking", "--disable-sync", "--disable-component-update",
  "--no-first-run", "--no-default-browser-check", "--password-store=basic",
  "--no-proxy-server", "--host-resolver-rules=MAP * ~NOTFOUND, EXCLUDE localhost, EXCLUDE 127.0.0.1",
  "--remote-debugging-address=127.0.0.1", "--remote-debugging-port=0",
  "--user-data-dir=" + profile, "--window-size=1440,1000", "about:blank",
], { stdio: ["ignore", "ignore", "ignore"] });
let socket;
const pending = new Map();
let id = 0;
const browserErrors = [];
let loaded = false;
let dialog;

async function until(fn, label, ms = 18000) {
  const end = Date.now() + ms;
  do {
    const result = await fn();
    if (result) return result;
    await delay(50);
  } while (Date.now() < end);
  throw new Error("Timed out: " + label);
}

function call(method, params = {}) {
  const key = ++id;
  return new Promise((resolve, reject) => {
    const timeout = setTimeout(() => {
      pending.delete(key);
      reject(new Error("CDP timeout: " + method));
    }, 20000);
    pending.set(key, message => {
      clearTimeout(timeout);
      if (message.error) reject(new Error(JSON.stringify(message.error)));
      else resolve(message.result);
    });
    socket.send(JSON.stringify({ id: key, method, params }));
  });
}

async function evaluate(fn, ...args) {
  const expression = "(" + fn.toString() + ")(" + args.map(a => JSON.stringify(a)).join(",") + ")";
  const result = await call("Runtime.evaluate", { expression, returnByValue: true, awaitPromise: true })
    .catch(error => { throw new Error(error.message + ": " + expression.slice(0, 180)); });
  if (result.exceptionDetails) throw new Error(result.exceptionDetails.exception?.description || result.exceptionDetails.text);
  return result.result.value;
}

const visible = (selector, text = null) => evaluate((s, t) =>
  [...document.querySelectorAll(s)].some(e => e.getClientRects().length && (t === null || e.textContent.includes(t))), selector, text);
async function click(selector, text = null) {
  await until(() => evaluate((s, t) => {
    const element = [...document.querySelectorAll(s)].find(e =>
      e.getClientRects().length && !e.disabled && (t === null || e.textContent.trim() === t));
    if (!element) return false;
    element.click();
    return true;
  }, selector, text), "click " + selector + " " + text);
}
async function tap(selector, text = null) {
  const point = await until(() => evaluate((s, t) => {
    const button = [...document.querySelectorAll(s)].find(e =>
      e.getClientRects().length && !e.disabled && (t === null || e.textContent.trim() === t));
    if (!button) return;
    const rect = button.getBoundingClientRect();
    const x = rect.left + rect.width / 2, y = rect.top + rect.height / 2;
    if (button.contains(document.elementFromPoint(x, y))) return { x, y };
  }, selector, text), "touch target " + selector + " " + text);
  await call("Input.dispatchTouchEvent", { type: "touchStart", touchPoints: [point] });
  await call("Input.dispatchTouchEvent", { type: "touchEnd", touchPoints: [] });
}
const tab = text => click(".doc-tab-target", text);
const activeTab = () => evaluate(() => document.querySelector('.doc-tab-target[aria-selected="true"]')?.id);
const selectTarget = value => evaluate(value => {
  const element = document.querySelector(".workspace-target-switch");
  element.value = value;
  element.dispatchEvent(new Event("change", { bubbles: true }));
}, value);
const waitText = text => until(() => evaluate(t => document.body.innerText.includes(t), text), "render " + text);
const requests = () => evaluate(() => window.fixtureRequests);
async function codeReview() {
  await click("#workspace-tab-chat");
  assert.deepEqual(await evaluate(() => [...document.querySelectorAll(".doc-tab-target")]
    .map(tab => tab.textContent.trim()).filter(name => ["Review", "Build"].includes(name))), []);
  if (!await visible(".dashboard-presets")) await click(".dashboard-toggle");
  await click(".dashboard-presets button", "Code review");
  await until(() => visible(".review-grid .composer textarea"), "original Conversation in Code review");
}
const terminalPane = ".review-terminal-pane ";
const draft = "original local draft, never submitted";
let fileTab, diffTab, freshTab, terminalId, pid, scope, reviewId, originalLease;

async function setDraft() {
  await evaluate(value => {
    const e = document.querySelector(".current-agent-panel .composer textarea");
    window.fixtureDraft = e;
    e.focus(); e.value = value;
    e.dispatchEvent(new Event("input", { bubbles: true }));
    e.setSelectionRange(2, 11, "backward");
  }, draft);
}
async function checkDraft() {
  await codeReview();
  await checkSelection();
}
async function checkSelection() {
  assert.deepEqual(await evaluate(() => {
    const e = document.querySelector(".current-agent-panel .composer textarea");
    return [e === window.fixtureDraft, e.value, e.selectionStart, e.selectionEnd, e.selectionDirection];
  }), [true, draft, 2, 11, "backward"]);
}
async function shell(label) {
  await until(() => visible(terminalPane + ".terminal-screen.controlled"), "local PTY control");
  await evaluate((label) => {
    const e = document.querySelector(".review-terminal-pane .terminal-screen");
    const data = new DataTransfer();
    data.setData("text/plain", "printf '" + label + ":%s\\n' \"$$\"");
    e.dispatchEvent(new ClipboardEvent("paste", { clipboardData: data, bubbles: true, cancelable: true }));
    e.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true, cancelable: true }));
  }, label);
  return until(() => evaluate(label => {
    const text = document.querySelector(".review-terminal-pane .terminal-screen")?.innerText || "";
    return text.match(new RegExp(label + ":(\\d+)"))?.[1];
  }, label), "shell output " + label);
}
async function checkTerminal(label) {
  await checkDraft();
  assert.equal(await evaluate(() => document.querySelector(".review-terminal-pane select").value), terminalId);
  assert.equal(await shell(label), pid);
  const trace = await requests();
  assert.equal(trace.filter(r => r.body?.op === "terminal_claim").length, 1);
  assert(!trace.some(r => r.body?.op === "terminal_release"));
  assert(trace.filter(r => r.body?.op === "terminal_input").every(r =>
    r.path === "/api/workspace/action" && r.body.terminal_id === terminalId &&
    r.body.lease === originalLease && r.status === 200));
}
async function openFile(text) {
  await tab("Files");
  await click('.file-row[title="remote.txt"]');
  await waitText(text);
}
async function pinFile() {
  await click('button[aria-label="Break out File into a standalone tab"]');
  return activeTab();
}
async function refresh(tabId, op, expected, status) {
  const before = (await requests()).length;
  await click("#" + CSSescape(tabId));
  await click('button[aria-label="Refresh document"]');
  const record = await until(async () => (await requests()).slice(before).find(r =>
    r.body?.command?.request?.op === op && r.status), "exact " + op + " response");
  assert([].concat(status).includes(record.status), `Expected ${status}, received ${record.status}`);
  assert.equal(record.body.target_id, target);
  assert.equal(record.body.command.source_id, expected.source_id);
  assert.equal(record.body.command.scope_id, expected.scope_id);
  return record;
}
// Tab IDs are generated from bounded alphanumeric identifiers.
function CSSescape(value) { return value.replace(/[^a-zA-Z0-9_-]/g, "\\$&"); }

let agentOldTab, agentFreshTab, agentOldScope, memberTab, memberScope;
const agentPanel = '.pinned-agent-panel:not([hidden])';
async function filterRemoteSessions() {
  await click('button[aria-label="Command Center"]');
  await until(() => visible("#session-machine"), "Session machine filter");
  await evaluate(t => {
    const element = document.querySelector("#session-machine");
    element.value = t;
    element.dispatchEvent(new Event("change", { bubbles: true }));
  }, target);
  await until(() => visible(".center-machine-filter button", "Refresh"), "remote filter");
  assert(!await visible(".command-center .center-new"));
  assert.equal(await evaluate(() => document.querySelector(".workspace-target-switch")?.value ?? "local"), "local");
  assert.equal(await evaluate(() => document.querySelector('select[aria-label="Remote Agent target"]')?.value ?? ""), "");
}
async function chooseRemoteAgent(expected, title = "Fixture remote Agent", answer = marker) {
  await click('button[aria-label="Sessions"]');
  await until(() => evaluate(t => [...document.querySelectorAll('select[aria-label="Remote Agent target"] option')].some(o => o.value === t), target), "Agent descriptor");
  await evaluate(t => {
    const element = document.querySelector('select[aria-label="Remote Agent target"]');
    element.value = t;
    element.dispatchEvent(new Event("change", { bubbles: true }));
  }, target);
  await click(`button[aria-label^="Open remote read-only view of ${title}"]`);
  return checkOpenedAgent(expected, answer);
}
async function checkOpenedAgent(expected, answer) {
  await until(() => visible(agentPanel, answer), "committed Agent transcript");
  const trace = await requests();
  const record = trace.findLast(r => r.body?.command?.request?.op === "agent" && r.status === 200);
  assert(record);
  assert.equal(record.body.target_id, target);
  for (const key of ["source_id", "scope_id"]) assert.equal(record.body.command[key], expected[key]);
  for (const key of ["store_id", "session_id", "branch_id"]) assert.equal(record.body.command.request[key], expected[key]);
  assert(!(await visible(agentPanel, "PRIVATE_SYSTEM_SENTINEL")));
  assert(!(await visible(agentPanel, "Private serving-owner")));
  assert.equal(await evaluate(s => document.querySelector(s).querySelectorAll("textarea, .agent-delegate-button").length, agentPanel), 0);
  return activeTab();
}
const agentRefresh = agentPanel + ' button[title="Refresh read-only view"]';
async function agentRead(tabId, expected, status, message) {
  const before = (await requests()).length;
  await click("#" + CSSescape(tabId));
  await click(agentRefresh);
  const record = await until(async () => (await requests()).slice(before).find(r =>
    r.body?.command?.request?.op === "agent" && r.status === status), "exact Agent response " + status);
  assert.equal(record.body.target_id, target);
  for (const key of ["source_id", "scope_id"]) assert.equal(record.body.command[key], expected[key]);
  for (const key of ["store_id", "session_id", "branch_id"]) assert.equal(record.body.command.request[key], expected[key]);
  await until(() => visible(agentPanel, message), "Agent status: " + message);
  if (status !== 200) {
    assert(!(await visible(agentPanel, marker)));
    assert.equal(await evaluate(s => document.querySelector(s + ' input[type="search"]').value, agentPanel), "");
    assert.equal(await evaluate(s => document.querySelector(s).disabled, agentRefresh), status === 403);
  }
}

async function checkAgentTerminal() {
  assert.equal(await evaluate(s => document.querySelector(s).disabled, agentRefresh), true);
  await click("#" + CSSescape(agentOldTab));
  assert(await visible(agentPanel, "source changed"));
  assert.equal(await evaluate(s => document.querySelector(s).disabled, agentRefresh), true);
  assert(!(await evaluate(() => [...document.querySelectorAll(".pinned-agent-panel")].some(e => e.textContent.includes("Committed remote answer.")))));
  assert(!(await requests()).some(r => r.path === "/api/workspace/action" && r.body?.request?.op === "agent"));
  // The Session machine filter and a lost Agent grant cannot retarget
  // the Local pin, even with the same file name on the serving peer.
  const localFile = r => r.path === "/api/workspace/action" && r.body?.request?.op === "file" && r.status === 200;
  const before = await requests();
  const original = before.find(localFile);
  assert.equal(original.body.request.path, "remote.txt");
  await click("#" + CSSescape(fileTab));
  await click('button[aria-label="Refresh document"]');
  const refreshed = await until(async () => (await requests()).slice(before.length).find(localFile), "Local pin refresh");
  assert.deepEqual(refreshed.body, original.body);
  await waitText("different local source");
  await checkTerminal("AWPTYAGENTDENIED");
  await click(terminalPane + "button", "Stop");
  await click(terminalPane + "button", "Confirm stop");
  const stopped = await until(async () => (await requests()).find(r => r.body?.op === "terminal_stop" && r.status), "Agent fixture terminal stop");
  assert.equal(stopped.body.terminal_id, terminalId);
  assert.equal(stopped.status, 200);
}

// The original HTTP owner retains the PTY. A File handoff ACK is only a
// presentation receipt; neither this page nor the ticket adopts a process.
async function receiverDock(action, ticket) {
  return evaluate(async (action, ticket) => {
    const post = async (op, body) => {
      const r = await fetch("/api/dock/" + op, { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify(body) });
      if (!r.ok) throw new Error(op + ": " + r.status);
      return r.json();
    };
    if (action === "inspect") {
      const { window_id, window_proof } = await post("register", {});
      window.fixtureReceiver = { window_id, window_proof, ticket };
    }
    return post(action, window.fixtureReceiver);
  }, action, ticket || null);
}
async function network(offline) {
  await call("Network.emulateNetworkConditions", { offline, latency: 0, downloadThroughput: -1, uploadThroughput: -1 });
}
async function startPartitionTerminal() {
  await codeReview();
  await click(terminalPane + "button", "Start terminal");
  await click(terminalPane + "button", "Take input");
  pid = await shell("PARTITIONBEFORE");
  terminalId = await evaluate(() => document.querySelector(".review-terminal-pane select").value);
  originalLease = (await requests()).find(r => r.body?.op === "terminal_input").body.lease;
}
async function holdQueuedInput() {
  // Accept one genuine input at the owner, then withhold its reply while
  // more input is queued locally. No fabricated successful response.
  await evaluate(() => {
    const screen = document.querySelector(".review-terminal-pane .terminal-screen.controlled");
    const paste = text => {
      const data = new DataTransfer(); data.setData("text/plain", text);
      screen.dispatchEvent(new ClipboardEvent("paste", { clipboardData: data, bubbles: true, cancelable: true }));
    };
    const enter = () => screen.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true, cancelable: true }));
    window.fixtureHoldEnter = true;
    paste(`printf '%s\\n' "$$" >> pty-once`); enter();
    paste("touch pty-queued"); enter();
  });
  await until(() => evaluate(() => !!window.fixtureDropAck), "owner queued input");
}
async function finishPartitionTerminal(label) {
  await click(terminalPane + "button", "Take input");
  assert.equal(await shell(label), pid);
  assert.equal(await evaluate(() => document.querySelector(".review-terminal-pane select").value), terminalId);
  const fresh = (await requests()).findLast(r => r.body?.op === "terminal_input" && r.status === 200).body;
  assert.notEqual(fresh.lease, originalLease);
  await click(terminalPane + "button", "Stop");
  await click(terminalPane + "button", "Confirm stop");
  const stopped = await until(async () => (await requests()).find(r => r.body?.op === "terminal_stop" && r.status), "explicit stop");
  assert.equal(stopped.body.terminal_id, terminalId);
  assert.equal(stopped.status, 200);
  return pid;
}
let disconnectedAt, rendererCrashed = false;
async function replaceRenderer() {
  loaded = false;
  await call("Page.reload");
  await until(() => loaded, "replacement renderer load");
  await codeReview();
  assert.equal(await evaluate(() => location.hash), "");
  assert(!(await requests()).some(r => r.path.startsWith("/api/dock/")), "replacement must not replay the invitation");
}
const composer = 'form[aria-label="Conversation"]';
async function compose(value, action) {
  await until(() => evaluate((form, text) => {
    const box = document.querySelector(form + " textarea");
    if (!box?.getClientRects().length || box.disabled || box.value) return false;
    box.focus();
    box.value = text;
    box.dispatchEvent(new Event("input", { bubbles: true }));
    return true;
  }, composer, value), "empty conversation composer");
  if (action) await click(composer + " button", action);
}

async function approveBash(command) {
  await until(() => visible(".tool-approval pre", command), "review " + command);
  await click(".tool-approval button", "Approve once");
}

async function checkSummary() {
  const current = () => evaluate(async () => (await (await fetch("/api/session")).json()).saved);
  const original = await current();
  await compose(draft);
  await click('button[aria-label="New dashboard"]');
  await evaluate(() => {
    const dialog = document.querySelector(".dashboard-editor");
    const name = dialog.querySelector("input");
    name.value = "Coverage";
    name.dispatchEvent(new Event("input", { bubbles: true }));
    const select = dialog.querySelectorAll("select")[1];
    select.selectedIndex = 1;
    select.dispatchEvent(new Event("change", { bubbles: true }));
    const prompt = dialog.querySelector("textarea");
    prompt.value = "Describe test coverage.";
    prompt.dispatchEvent(new Event("input", { bubbles: true }));
  });
  await click(".dashboard-editor button", "Save dashboard");
  await click('button[aria-label="Edit dashboard"]');
  await evaluate(() => {
    const name = document.querySelector(".dashboard-editor input");
    name.value = "Test coverage";
    name.dispatchEvent(new Event("input", { bubbles: true }));
  });
  await click(".dashboard-editor button", "Save dashboard");
  await until(() => evaluate(() => document.querySelector(".dashboard-picker select").selectedOptions[0]?.text === "Test coverage"),
    "renamed dashboard stays selected");
  const choose = index => evaluate(index => {
    const picker = document.querySelector(".dashboard-picker select");
    picker.selectedIndex = index;
    picker.dispatchEvent(new Event("change", { bubbles: true }));
  }, index);
  await click('button[aria-label="Close dashboard"]');
  await click(".dashboard-toggle");
  await until(() => visible(".checklist-board", "Review the diff"), "saved board layout");
  assert.equal(await evaluate(() => document.querySelector(".dashboard-picker select").selectedOptions[0].text), "Test coverage");
  await click(".dashboard-draft", "Summarize with a model…");
  await until(() => evaluate(() => document.querySelector(".summary-dialog textarea")?.value === "Describe test coverage."
    && document.querySelector(".summary-dialog select")?.selectedIndex === 1), "dashboard model and prompt");
  await click(".summary-dialog button", "Review evidence");
  await click(".summary-dialog summary", "Review source, conversation and tool evidence");
  await until(() => visible(".summary-dialog pre", marker), "reviewable evidence before sending");
  await evaluate(() => {
    const send = window.fetch;
    window.fetch = async (path, options) => {
      const response = await send(path, options);
      if (path === "/api/context/action" && JSON.parse(options.body).command.op === "generate" && response.ok) {
        throw new TypeError("fixture: summary response lost");
      }
      return response;
    };
  });
  await click(".summary-dialog button", "Send evidence & generate");
  await waitText("fixture: summary response lost");
  await click('button[aria-label="Close summary"]');
  await choose(0);
  await until(() => visible(".dashboard-draft", "Summarize with a model…"), "default view has no request");
  await choose(1);
  await click(".dashboard-draft", "Check summary status");
  await click(".summary-dialog button", "Check status");
  await click(".summary-dialog button", "View on dashboard");
  await until(() => visible(".agent-dashboard", "Arithmetic covered."), "recovered separate summary");
  assert.equal(await evaluate(form => document.querySelector(form + " textarea").value, composer), draft);
  await choose(0);
  await until(() => visible(".agent-dashboard", "Review the diff"), "default view has the Agent report");
  assert(!await visible(".agent-dashboard", "Arithmetic covered."));
  await choose(1);
  await until(() => visible(".agent-dashboard", "Arithmetic covered."), "separate result belongs to its dashboard");
  await click(".dashboard-draft", "Show Agent report");
  await until(() => visible(".agent-dashboard", "Review the diff"), "original report still available");
  assert.deepEqual(await current(), original);
  await evaluate(form => {
    const box = document.querySelector(form + " textarea");
    box.value = "";
    box.dispatchEvent(new Event("input", { bubbles: true }));
  }, composer);
}

async function pairCoding(code) {
  await until(() => visible(".pair-card input"), "pairing form");
  await evaluate(() => document.querySelector(".pair-card input").focus());
  await call("Input.insertText", { text: code });
  await click(".pair-card button", "Connect");
  await until(() => visible(".doc-tab-target", "Git"), "workspace loaded");
  await click("#workspace-tab-chat");
}

const phases = {
  async coding_start(code) {
    await pairCoding(code);
    await compose("Fix the failing addition test.", "Send ↑");
    await approveBash("python3 -B test_add.py");
    await approveBash("sh worker.sh");
    await until(() => visible(".tool-row", "bash · running"), "foreground process");
    await until(() => visible(".now-line", "Running bash"), "Now names the running tool");
    await click(".now-line");
    await click('.activity-surface .activity-now [data-activity-call="call_bash_3"]');
    await until(() => evaluate(() => document.activeElement.matches('.tool-row[data-tool-call="call_bash_3"]')),
      "Now focuses the running command, not the earlier failed command");
    await click(".activity-back");
    await until(() => evaluate(() => document.activeElement.matches('.activity-now [data-activity-call="call_bash_3"]')),
      "return to the running call");
    await click("#workspace-tab-chat");
    await click('.nav-tab[aria-label="Activity"]');
    await until(() => visible(".activity-item", "bash · running"), "live tool in Activity");
    assert(!(await requests()).some(r => ["files", "git_list"].includes(r.body?.request?.op)),
      "Agent and Activity must not read unopened Files or Git views");
    await click('.nav-tab[aria-label="Sessions"]');
    await click(".tool-row.failure summary");
    await waitText("expected seven");
    await compose("Retest the repair.", "Steer");
    await waitText("Steer accepted");
    await compose("Summarize in one sentence and include a checklist.", "Queue follow-up");
    await waitText("Follow-up queued");
    assert(await visible(".tool-row.failure .command-output[open] pre", "expected seven"),
      "steer and follow-up leave the same command output open");
  },
  async coding_question() {
    await approveBash("sh independent.sh");
    await waitText("Which change?");
    await until(() => visible(".now-line", "Question pending"), "question takes priority over tool activity");
    await compose(draft);
  },
  async coding_approve() {
    await click(".turn-question button", "Fix addition");
    await click(".turn-question button", "Send answer");
    await until(() => visible(".approval-diff .cm-content", "a + b"), "reviewed replacement");
    assert.equal(await evaluate(form => document.querySelector(form + " textarea").value, composer), draft);
    await evaluate(() => {
      const send = window.fetch;
      window.fetch = async (path, options) => {
        const response = await send(path, options);
        if (path === "/api/prompts/approval" && JSON.parse(options.body).action === "approve" && response.ok) {
          window.fixtureLost = true;
          throw new TypeError("fixture: approval reply lost");
        }
        return response;
      };
    });
    await click(".tool-approval button", "Approve once");
    await until(() => evaluate(() => window.fixtureLost), "lost approval response");
    loaded = false;
    await call("Page.reload");
    await until(() => loaded, "reconnect to the same owner");
    await until(() => visible(".doc-tab-target", "Git"), "workspace reloaded");
    await click("#workspace-tab-chat");
    await waitText("The tool used this approval.");
  },
  async coding_review() {
    await approveBash("python3 -B test_add.py");
    await waitText(marker);
    await waitText("Addition fixed and tested.");
    await waitText("Follow-up settled.");
    await click(".dashboard-toggle");
    await until(() => evaluate(() => document.querySelector(".agent-dashboard progress")?.position === 0.5),
      "completed follow-up checklist");
    await click('.dashboard-heading button', "Board");
    await until(() => visible(".checklist-board > :first-child", "Review the diff"), "reported remaining task");
    assert(await visible(".checklist-board .done", "Fix addition"));
    await click(".dashboard-source");
    await until(() => evaluate(() => document.activeElement.matches(".current-agent-panel .message.assistant")
      && document.activeElement.textContent.includes("Addition fixed and tested.")), "source of the summary");
    await checkSummary();
    await click('button[aria-label="Close dashboard"]');
    await click('button[aria-label="Command Center"]');
    await click(".center-modes button", "Board");
    await until(() => evaluate(() => document.querySelector('.center-board [aria-current="true"] progress')?.position === 0.5),
      "current Agent report on the board");
    await click('.center-board .session-card[aria-current="true"] button', "Watch");
    await click(".center-modes button", "Watch 1");
    await click(".center-list .session-card button", "Go to Agent");
    await until(() => evaluate(() => !document.querySelector(".command-center[open]")), "return to Agent");
    await tab("Activity");
    await until(() => visible(".activity-surface .navigator-status", "1 of 2 done"), "report on Activity");
    await click(".activity-surface button", "Problems");
    await click(".activity-surface button.activity-tool.failure");
    await until(() => evaluate(() => document.activeElement.matches(".current-agent-panel .tool-row.failure")
      && document.activeElement.textContent.includes("expected seven")), "specific failed call in its turn");
    await click(".activity-back");
    await until(() => evaluate(() => document.activeElement.matches(".activity-surface button.activity-tool.failure")),
      "return to filtered tool");
    await click("#workspace-tab-chat");
    await click('.nav-tab[aria-label="Activity"]');
    await click(".activity-log button", "Problems");
    await until(() => visible(".activity-item[data-activity-index]", "bash · failed"), "earlier failure in completed turn");
    await click(".activity-item[data-activity-index] strong", "Fix the failing addition test.");
    await until(() => evaluate(() => document.activeElement.matches(".current-agent-panel .message.user")
      && document.activeElement.querySelector(".message-body").textContent === "Fix the failing addition test."), "originating turn");
    await call("Input.dispatchKeyEvent", { type: "keyDown", key: "f", code: "KeyF", modifiers: 2 });
    await call("Input.dispatchKeyEvent", { type: "keyUp", key: "f", code: "KeyF" });
    await until(() => evaluate(() => document.activeElement.matches(".current-agent-panel .agent-view-find input")), "Find in conversation");
    await call("Input.insertText", { text: "addition fixed and tested." });
    await until(() => visible(".current-agent-panel .agent-view-find [role=status]", "1 of 1"), "completed answer match");
    await click('button[aria-label="Close conversation search"]');
    await until(() => evaluate(() => document.activeElement.matches(".current-agent-panel .message.user")), "return to the prompt");
    await call("Input.dispatchKeyEvent", { type: "keyDown", key: "Escape", code: "Escape" });
    await call("Input.dispatchKeyEvent", { type: "keyUp", key: "Escape", code: "Escape" });
    await until(() => evaluate(() => document.activeElement.matches('.activity-item[data-activity-index="0"]')
      && document.activeElement.textContent.includes("bash · failed")), "return to the same problem");
    await tab("Git");
    await click('button[aria-label="Refresh Git"]');
    await until(() => evaluate(() => {
      const group = [...document.querySelectorAll(".git-group")].find(el =>
        el.getClientRects().length && el.innerText.includes("Unstaged"));
      const row = group?.nextElementSibling?.querySelector('.git-row[title="calc.py"]');
      if (!row?.getClientRects().length) return false;
      row.click();
      return true;
    }), "unstaged calc.py");
    await waitText("a + b");
    await waitText("a - b");
    const review = await activeTab();
    await click('button[aria-label="Reveal in Git"]');
    await until(() => evaluate(() => document.activeElement.matches('.git-row[title="calc.py"]')), "exact Git row");
    await click(".return-document");
    assert.equal(await activeTab(), review);
    await click("#workspace-tab-chat");
    await compose("Revert the fix.", "Send ↑");
    await click(".tool-approval button", "Decline");
    await waitText("File write declined.");
  },
  async coding_plain(root) {
    await tab("Files");
    await click('.file-row[data-item="one.txt"]');
    await waitText("PlainSource");
    await click("button.start-here");
    await until(() => visible("#draft-folder", root), "plain folder draft");
    assert(!(await requests()).some(r => r.body?.op === "terminal_start"));
  },
  async coding_subdir() {
    await tab("Files");
    await click('.file-row[data-item="one.txt"]');
    await waitText("NestedChange");
    assert(!await visible('.file-row[data-item="calc.py"]'));
    await tab("Git");
    await until(() => visible(".navigator-empty", "Git checkout root"), "explicit checkout root required");
    assert(!await visible(".git-row"));
    const trace = await requests();
    assert(!trace.some(r => r.body?.op === "terminal_start"));
    assert(trace.some(r => r.body?.request?.op === "git_list" && r.status === 403));
    assert(!trace.some(r => r.body?.request?.op === "file" && r.body.request.path !== "one.txt"));
  },
  async coding_browse(root) {
    await tab("Git");
    await click(".git-modes button", "Worktrees");
    await until(() => visible('.git-row[title="' + CSSescape(root) + '"]'), "main checkout");
    await click('.git-row[title$="/linked"]');
    await click('.git-row[title="calc.py"]');
    await waitText("OtherCheckout");
    await waitText("BaseOnly");
    assert(!(await requests()).some(r => r.body?.op === "terminal_start"));
    // Selecting an existing worktree changes Git, not Files or the draft.
    await tab("Files");
    await click('.file-row[data-item="calc.py"]');
    await waitText("a - b");
    await click("button.start-here");
    await until(() => visible("#draft-folder", root), "owner launch directory");
    await compose(draft);
    await click(".welcome-actions button", "Set up provider");
    await click('.modal[aria-label="Settings"] button', "Close");
    assert.equal(await evaluate(form => document.querySelector(form + " textarea").value, composer), draft);
    await click(".draft-place button");
    await waitText("a - b");
  },
  async coding_setup([root, url]) {
    await tab("Files");
    await click('.file-row[data-item="calc.py"]');
    await waitText("a - b");
    fileTab = await pinFile();
    await click("button.start-here");
    await until(() => visible("#draft-folder", root), "first draft bound to owner");
    const prompt = "Repair the arithmetic.";
    await compose(prompt);
    const close = async () => {
      await click('.modal[aria-label="Settings"] button', "Close");
      assert.equal(await evaluate(form => document.querySelector(form + " textarea").value, composer), prompt);
      assert(await visible("#draft-folder", root));
      assert(await visible("#" + CSSescape(fileTab)));
    };
    await click(".welcome-actions button", "Set up provider");
    await close();
    await click(".welcome-actions button", "Set up provider");
    await click(".connection-editor summary");
    await click(".provider-card strong", "Chat Completions compatible");
    // Let each change settle: editing the endpoint clears the model.
    for (const [selector, value, event] of [
      ['input[type="url"]', url, "input"],
      ['select:has(option[value="none"])', "none", "change"],
      ['input[placeholder="Explicit model ID"]', "fixture", "input"],
    ]) {
      await evaluate((selector, value, event) => {
        const field = document.querySelector('form[aria-label="Provider connection"] ' + selector);
        field.value = value;
        field.dispatchEvent(new Event(event, { bubbles: true }));
      }, selector, value, event);
    }
    await click(".connection-editor button", "Save profile");
    await waitText("saved as default.");
    await close();
    assert(!(await requests()).some(r => r.body?.op === "terminal_start"));
  },
  async coding_launch() {
    await click(composer + " button", "Send ↑");
    await until(() => visible(".approval-diff .cm-content", "a + b"), "first repair proposal");
    await click(".tool-approval button", "Approve once");
    await waitText("Direct repair completed.");
    assert(await visible("#" + CSSescape(fileTab)), "file pin survives first send");
  },
  async coding_files() {
    await tab("Files");
    await click(".file-filters button", "Touched");
    await until(() => visible('.file-row[data-item="calc.py"]', "Wrote"), "direct write in Touched");
    assert(!await visible('.file-row[data-item="binary.dat"]'), "failed Batch read is not a touch");
    await click('.file-row[data-item="calc.py"]');
    await click(".file-perspectives button", "Activity");
    await until(() => visible(".file-events", "call_write_15"), "approved call history");
    assert(await visible(".file-events", "call_read_14"));
    // Two reads under one mixed parent; never project the failed sibling.
    const nodes = await evaluate(() => [...document.querySelectorAll(".file-events li")]
      .filter(row => row.textContent.includes("call_batch_14_1"))
      .map(row => [row.querySelector("strong").textContent, !!row.querySelector("button")]));
    assert.deepEqual(nodes.sort(), [["Read · Batch node 1", true], ["Read · Batch node 3", true]]);
    await click(".file-events button", "View edit");
    await until(() => visible(".file-endpoints", "Matches current file"), "current approved version");
    assert(!await visible(".file-replacement"));
    await click(".file-git button", "Check Git");
    await until(async () => await visible(".file-git", "HEAD → index") && await visible(".file-git", "Index → working tree"), "independent Git comparisons");
  },
  async coding_external() {
    await click('button[aria-label="Refresh file history"]');
    await until(() => visible(".file-history", "not attributed to the Agent"), "external change");
    assert(await visible(".file-stale"));
    assert(await visible(".file-endpoints", "Historical version"));
  },
  async coding_restored() {
    await click('button[aria-label="Refresh file history"]');
    await until(() => visible(".file-endpoints", "Matches current file"), "restored approved version");
    // Restoring the write does not update the preview opened before first send.
    assert(await visible(".file-stale"));
    const after = await evaluate(() => document.querySelector(".file-endpoints span:nth-child(2)").title);
    await click(".file-stale button", "Refresh source");
    await until(() => evaluate(version => !!version && [...document.querySelectorAll(".file-version")]
      .some(e => e.getClientRects().length && e.title === version), after), "explicitly refreshed source");
    await click(".file-perspectives button", "Changes");
    await until(() => visible(".file-endpoints", "Matches current file"), "comparison after refresh");
    assert(!await visible(".file-stale"));
  },
  async coding_reverted() {
    await click('button[aria-label="Refresh file history"]');
    await until(() => visible(".file-history", "Restored to the version before the first edit."), "reverted preimage");
    assert(await visible(".file-endpoints", "Historical version"));
    assert(await visible(".file-stale"));
  },
  async coding_missing() {
    const before = (await requests()).length;
    await click('button[aria-label="Refresh file history"]');
    await until(async () => (await requests()).slice(before).some(r => r.path === "/api/workspace/file-history" && r.status === 403),
      "fresh read required after rename or deletion");
    await until(() => visible(".contained-empty", "This preview is unavailable."), "withdraw missing source");
    assert(!await visible(".file-endpoints"));
  },
  async coding_replacement() {
    // The denied preview lost its read. Open the new file explicitly.
    await click('.file-row[data-item="calc.py"]');
    await waitText("unrelated replacement");
    await click(".file-perspectives button", "Changes");
    await until(() => visible(".file-history", "not attributed to the Agent"), "replacement is not the write");
    assert(await visible(".file-endpoints", "Historical version"));
    assert(!await visible(".file-stale"));
  },
  async coding_moved() {
    await click(".file-filters button", "All files");
    await click('button[aria-label="Refresh files"]');
    await click('.file-row[data-item="moved.py"]');
    await waitText("a - b");
    await click(".file-perspectives button", "Activity");
    await until(() => visible(".file-events", "No file activity recorded."), "history does not follow a rename");
  },
  async coding_cold_files() {
    await tab("Files");
    await click(".file-filters button", "Touched");
    await until(() => visible(".navigator-empty", "No file activity observed"), "no surviving observations");
    assert(!await visible('.file-row[data-item="calc.py"]'));
    await click(".file-filters button", "Changed");
    const row = '.file-row[data-item="calc.py"]';
    await until(() => visible(row, "Unstaged"), "checkout dirt survives restart");
    assert(await visible(row, "Staged"));
    assert(await visible(".file-group", "Other changes"));
    assert(!await visible(".file-group", "Agent changes"));
    assert(!await visible(row, "Wrote"));
    await call("Emulation.setDeviceMetricsOverride", { width: 390, height: 780, deviceScaleFactor: 1, mobile: true });
    await call("Emulation.setTouchEmulationEnabled", { enabled: true });
    // Device emulation can round a fractional CSS pixel up at this scale.
    await until(() => evaluate(() => Math.abs(visualViewport.width - 390) <= 1
      && document.documentElement.scrollWidth <= document.documentElement.clientWidth), "compact file list");
    await tap(row);
    await waitText("a + b");
    await tap(".file-perspectives button", "Changes");
    await until(() => visible(".file-history", "No edits in the retained history."), "no reconstructed edit");
    assert(await visible(".file-history", "or restored history"));
    assert(!await visible(".file-endpoints"));
    await tap(".preview-back");
    await until(() => evaluate(s => document.activeElement.matches(s), row), "Back focuses the same Changed row");
    assert(await visible(".file-group", "Other changes"));
    assert(!(await requests()).some(r => r.body?.op === "terminal_start"));
  },
  async coding_stop(code) {
    await pairCoding(code);
    await waitText(marker);
    await compose("Ask before changing more.", "Send ↑");
    await waitText("Continue working?");
    await click(composer + " button", "Stop");
    await waitText("cancelled");
    await waitText("restart the Actor owner");
  },
  async coding_reopen(code) {
    await pairCoding(code);
    await waitText("ask_user · interrupted");
    await waitText("Question stopped.");
    await click(".dashboard-toggle");
    await until(() => visible(".agent-dashboard", "Review the diff"), "saved report under inspection");
    assert(!await visible(".dashboard-draft", "Summarize with a model"));
    await click('button[aria-label="Close dashboard"]');
    return evaluate(async () => (await fetch("/api/session")).json());
  },
  async coding_inspect() {
    const label = "Acknowledge inspected effects";
    const inspect = async accept => {
      dialog = null;
      await click(".notice button", label);
      await until(() => dialog, "inspection confirmation");
      assert.equal(dialog.type, "confirm");
      assert.match(dialog.message, /entire Session/);
      await call("Page.handleJavaScriptDialog", { accept });
    };
    await inspect(false);
    await until(() => visible(".notice button", label), "declining inspection preserves the hold");
    await inspect(true);
    await until(() => evaluate(async () => !(await (await fetch("/api/session")).json()).needs_reconciliation),
      "explicit inspection clears the saved effect hold");
  },
  async coding_continue() {
    await compose("Report the test result without more edits.", "Send ↑");
    return until(() => evaluate(async () => {
      const session = await (await fetch("/api/session")).json();
      return session.turns.at(-1)?.answer === "The addition test passed." && session;
    }), "new answer on the inspected Session");
  },
  async coding_center() {
    const current = () => evaluate(async () => {
      const saved = (await (await fetch("/api/session")).json()).saved;
      return saved && [saved.session_id, saved.branch_id];
    });
    const original = await current();
    assert(original);
    await setDraft();
    const center = async () => {
      await call("Input.dispatchKeyEvent", { type: "keyDown", key: "F1", code: "F1" });
      await call("Input.dispatchKeyEvent", { type: "keyUp", key: "F1", code: "F1" });
      await click(".command-menu [role=option] .command-label", "Show Command Center");
    };
    await click(".mode-switch", "Minimal");
    await click(".minimal-status button", "Workspace");
    await click(".mode-switch", "Minimal");
    await click('.minimal-status button[aria-label="Command Center"]');
    await click(".center-new");
    await until(async () => !await visible(".current-agent-panel", marker), "fresh Agent");
    const second = "independent draft for the new Agent";
    await compose(second);
    await center();
    await click(".center-modes button", "Watch 1");
    await click(".session-card button", "Inspect");
    await until(() => visible(".pinned-agent-panel", marker), "saved answer in read-only view");
    await click(".dashboard-toggle");
    await until(() => visible(agentPanel + " .agent-dashboard", "Review the diff"), "read-only checklist");
    assert(!await visible(agentPanel + " .dashboard-draft"));
    assert(!await visible(agentPanel + " .dashboard-picker"));
    await click(agentPanel + " .dashboard-source");
    await until(() => evaluate(() => document.activeElement.matches(".pinned-agent-panel .message.assistant")
      && document.activeElement.textContent.includes("Addition fixed and tested.")), "pinned source turn");
    assert.notDeepEqual(await current(), original);
    await click(".center-launcher");
    await click(".center-modes button", "List");
    await click('.session-card[aria-current="true"] button', "Dashboard");
    await until(() => visible(".current-agent-panel .agent-dashboard", "Summary & to-dos"), "current dashboard, not the pin");
    assert(!await visible(".agent-dashboard", "Review the diff"));
    await click('button[aria-label="Close dashboard"]');
    assert.equal(await evaluate(form => document.querySelector(form + " textarea").value, composer), second);
    await click(".center-launcher");
    await click(".center-modes button", "Drafts 1");
    await click(".session-card button", "Resume");
    await until(() => visible(".current-agent-panel", marker), "resumed original conversation");
    assert.deepEqual(await current(), original);
    assert.deepEqual(await evaluate(form => {
      const box = document.querySelector(form + " textarea");
      return [box.value, box.selectionStart, box.selectionEnd, box.selectionDirection];
    }, composer), [draft, 2, 11, "backward"]);
    await click(".dashboard-toggle");
    await until(() => visible(".agent-dashboard", "Review the diff"), "branch report restored after Resume");
    await until(() => evaluate(() => document.querySelector(".dashboard-picker select")?.selectedOptions[0]?.text === "Test coverage"),
      "dashboard selection follows the branch, not its old summary");
    assert(!await visible(".agent-dashboard", "Arithmetic covered."));
    assert(await visible(".dashboard-draft", "Summarize with a model…"));
    await click('button[aria-label="Close dashboard"]');
    await center();
    await click(".center-modes button", "Drafts 1");
    await click(".session-card button", "Resume");
    await until(() => evaluate((form, expected) => document.querySelector(form + " textarea")?.value === expected,
      composer, second), "separate draft restored on the other Agent");
  },
  async crash_offer() {
    await codeReview(); await setDraft();
    await openFile(marker);
    fileTab = await pinFile();
    // Delay the source's one genuine release before transport, not the ACK.
    await evaluate(() => { window.fixtureHoldRelease = true; });
    await click('button[aria-label="Move File to another paired browser"]');
    return until(() => evaluate(() => document.querySelector('.dock-link-share input')?.value), "original File offer");
  },
  async crash_receive(link) {
    loaded = false;
    const nav = await call("Page.navigate", { url: link });
    assert(!nav.errorText, nav.errorText);
    await until(() => loaded, "receiving page load");
    await waitText(marker);
    assert.equal(await evaluate(() => location.hash), "");
  },
  async crash_release_pending() {
    await until(() => evaluate(() => !!window.fixtureResumeRelease), "source saw post-confirmation ACK");
  },
  async crash_renderer(target) {
    if (target === "file") {
      // Switching to Conversation would itself stop the receipt loop.
      const beats = () => evaluate(() => window.fixtureHeartbeats);
      const before = await beats();
      await until(async () => await beats() > before, "another successful heartbeat with File active");
      assert(await visible(".surface.code-surface:not([hidden]) .cm-editor", marker));
    } else {
      assert.equal(target, "terminal");
      await replaceRenderer();
      await startPartitionTerminal(); await holdQueuedInput();
    }
    rendererCrashed = false;
    await call("Inspector.enable");
    // Page.crash need not return. Require Chrome's positive crash event.
    socket.send(JSON.stringify({ id: ++id, method: "Page.crash" }));
    await until(() => rendererCrashed, "Inspector.targetCrashed");
    assert.equal(browser.exitCode, null);
    disconnectedAt = Date.now();
  },
  async crash_refused() {
    await until(() => evaluate(async () => (await window.fixtureDockStatus()).state === "confirming"), "owner retired stale ACK");
    await evaluate(() => { window.fixtureResumeRelease(); });
    await until(() => evaluate(() => window.fixtureReleaseStatus === 409), "original release refused");
    assert.equal(await activeTab(), fileTab);
    await waitText(marker); await checkDraft();
  },
  async crash_reload() {
    await replaceRenderer();
    await until(() => visible(terminalPane + ".terminal-screen.viewer", "PARTITIONBEFORE:" + pid), "replacement views original shell");
    assert.equal(await evaluate(() => document.querySelector(".review-terminal-pane select").value), terminalId);
    await until(() => Date.now() >= disconnectedAt + 16500, "past dead renderer lease TTL", 20000);
    const trace = await requests();
    assert(!trace.some(r => ["terminal_start", "terminal_claim", "terminal_input"].includes(r.body?.op)));
    assert(!trace.some(r => r.path.startsWith("/api/dock/")), "replacement must not replay the invitation");
    return finishPartitionTerminal("CRASHAFTER");
  },
  async terminal_prepare({ ticket, source_id, scope_id }) {
    const description = await receiverDock("inspect", ticket);
    assert.equal(description.source_id, source_id); assert.equal(description.scope_id, scope_id);
    assert.equal(description.path, "remote.txt");
    await openFile(marker);
    assert.equal((await receiverDock("accept")).state, "accepted");
    await startPartitionTerminal();
    await setDraft();
    await call("Network.enable");
  },
  async terminal_disconnect() {
    await holdQueuedInput();
    assert.equal((await receiverDock("heartbeat")).state, "accepted");
    await network(true);
    disconnectedAt = Date.now();
    await evaluate(() => window.fixtureDropAck());
    await until(() => visible(terminalPane + ".terminal-notice", "Input outcome unknown"), "lost input receipt");
    assert(!(await requests()).some(r => r.body?.input?.text === "touch pty-queued"));
  },
  async terminal_reconnect() {
    // No heartbeats from the disconnected page. Expiry is not a claim.
    await until(() => Date.now() >= disconnectedAt + 16500, "past original lease TTL", 20000);
    await network(false);
    await until(() => visible(terminalPane + ".terminal-screen.viewer", "PARTITIONBEFORE:"), "read-only reconnection");
    assert.equal((await receiverDock("heartbeat")).state, "released");
    await checkDraft();
    const trace = await requests();
    const { client_id } = trace.find(r => r.body?.op === "terminal_claim").body;
    const status = await evaluate(async body => (await fetch("/api/workspace/action", {
      method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify(body),
    })).status, { op: "terminal_screen", terminal_id: terminalId, client_id, lease: originalLease, scrollback: 0 });
    assert.equal(status, 409, "server fenced the old input lease");
    assert.equal(trace.filter(r => r.body?.op === "terminal_start").length, 1);
    assert.equal(trace.filter(r => r.body?.op === "terminal_claim").length, 1);
    assert(!trace.some(r => r.body?.input?.text === "touch pty-queued"));
    const original = await finishPartitionTerminal("PARTITIONAFTER");
    await checkDraft();
    return original;
  },
  async agent_unavailable() {
    await agentRead(agentOldTab, agentOldScope, 503, "read unavailable");
    await filterRemoteSessions();
    await until(() => evaluate(() => !document.querySelector(".center-machine-filter button")?.disabled), "failed discovery");
    assert(await visible(".command-center .navigator-empty[role=status]"));
    assert(!await visible(".command-center .session-card"));
    await click('button[aria-label="Close Command Center"]');
  },
  async agent_recovered() {
    await agentRead(agentOldTab, agentOldScope, 200, marker);
    await checkTerminal("AWPTYAGENTBACK");
  },
  async agent_initial(expected) {
    agentOldScope = expected;
    await openFile("different local source");
    fileTab = await pinFile();
    await codeReview();
    assert(!(await requests()).some(r => r.path.startsWith("/api/workspace/target/")));
    await click(terminalPane + "button", "Start terminal");
    await click(terminalPane + "button", "Take input");
    pid = await shell("AWPTYAGENTFIRST");
    terminalId = await evaluate(() => document.querySelector(".review-terminal-pane select").value);
    originalLease = (await requests()).find(r => r.body?.op === "terminal_input").body.lease;
    await setDraft();
    await filterRemoteSessions();
    await until(() => visible(".command-center .session-card", "Fixture remote Agent"), "authorized branch");
    await evaluate(() => {
      const e = document.querySelector(".command-center .navigator-search input");
      e.value = "fixture REMOTE"; e.dispatchEvent(new Event("input", { bubbles: true }));
    });
    await call("Emulation.setDeviceMetricsOverride", { width: 390, height: 780, deviceScaleFactor: 1, mobile: true });
    await call("Emulation.setTouchEmulationEnabled", { enabled: true });
    const point = await until(() => evaluate(() => {
      const button = document.querySelector(".command-center .inspect-branch");
      const dialog = button?.closest("dialog");
      if (!dialog || button.textContent.trim() !== "Inspect" || dialog.scrollWidth > dialog.clientWidth) return;
      const { left, top, width, height } = button.getBoundingClientRect();
      const x = left + width / 2, y = top + height / 2;
      if (x < 390 && y < 780 && button.contains(document.elementFromPoint(x, y))) return { x, y };
    }), "visible 390px Inspect target");
    await call("Input.dispatchTouchEvent", { type: "touchStart", touchPoints: [point] });
    await call("Input.dispatchTouchEvent", { type: "touchEnd", touchPoints: [] });
    agentOldTab = await checkOpenedAgent(expected, marker);
    assert(await visible(agentPanel + ' button[title="Back to local draft (Esc)"]'));
    await call("Input.dispatchKeyEvent", { type: "keyDown", key: "Escape", code: "Escape" });
    await call("Input.dispatchKeyEvent", { type: "keyUp", key: "Escape", code: "Escape" });
    await until(() => visible(".current-agent-panel .composer textarea"), "narrow return");
    await checkSelection();
    await call("Emulation.setTouchEmulationEnabled", { enabled: false });
    await call("Emulation.clearDeviceMetricsOverride");
    await until(() => visible(".current-agent-panel .composer textarea"), "return to local draft");
    await checkSelection();
    await click('button[aria-label="Command Center"]');
    await click(".center-pins button");
    assert.equal(await activeTab(), agentOldTab);
    await click('.nav-tab[aria-label="Activity"]');
    await click(".activity-item[data-activity-index]");
    await until(() => evaluate(s => document.activeElement.matches(s + " .message.user"), agentPanel),
      "read-only turn within its pinned Agent");
    assert.equal(await activeTab(), agentOldTab);
    await evaluate(s => {
      const e = document.querySelector(s + ' input[type="search"]');
      e.value = "Committed remote";
      e.dispatchEvent(new Event("input", { bubbles: true }));
    }, agentPanel);
    await until(() => visible(agentPanel, "of 2"), "Agent Find");
    await checkTerminal("AWPTYAGENTPIN");
  },
  async agent_replacement(expected) {
    await agentRead(agentOldTab, agentOldScope, 403, "source changed");
    agentFreshTab = await chooseRemoteAgent(expected);
    assert.notEqual(agentFreshTab, agentOldTab);
    scope = expected;
    await checkTerminal("AWPTYAGENTNEW");
  },
  async member_granted(expected) {
    memberScope = expected;
    memberTab = await chooseRemoteAgent(expected, "Fixture member Agent", "fixture reply");
    assert.notEqual(memberTab, agentFreshTab);
    assert(await visible(agentPanel, "Member-only prompt."));
    await checkDraft();
  },
  async member_withdrawn(expected) {
    // Offline ACL maintenance also rotates the target source. Prove erasure
    // on the old pin, then use a fresh inventory for the surviving author.
    await agentRead(memberTab, memberScope, 403, "source changed");
    assert(!(await visible(agentPanel, "Member-only prompt.")));
    assert(!(await visible(agentPanel, "fixture reply")));
    await click("#" + CSSescape(agentFreshTab));
    assert(await visible(agentPanel, "source changed"));
    assert.equal(await evaluate(s => document.querySelector(s).disabled, agentRefresh), true);
    agentFreshTab = await chooseRemoteAgent(expected);
    scope = expected;
    assert(!(await evaluate(() => !!document.querySelector('button[aria-label^="Open remote read-only view of Fixture member Agent"]'))));
    await checkTerminal("AWPTYMEMBER");
  },
  async agent_expiry(expiresAt) {
    await until(() => Date.now() >= expiresAt / 1000 - 9000, "near Agent grant deadline", 75000);
    await click("#" + CSSescape(agentFreshTab));
    await until(() => visible(agentPanel, "snapshot is stale"), "dormant branch aged out");
    assert(!(await visible(agentPanel, marker)));
    await agentRead(agentFreshTab, scope, 200, marker);
    await click(".dashboard-toggle");
    await until(() => visible(agentPanel + " .agent-dashboard", "Read-only"), "authorized remote dashboard");
    assert(!await visible(agentPanel + " .dashboard-draft"));
    await evaluate(() => { window.fixtureHoldAgent = true; });
    await click(agentRefresh);
    await until(() => evaluate(() => !!window.fixtureRelease), "held successful Agent reply");
    await until(() => visible(agentPanel, "grant expired"), "known grant expiry");
    assert(!await visible(agentPanel + " .agent-dashboard"));
    await evaluate(() => window.fixtureRelease());
    await checkAgentTerminal();
  },
  async agent_revoked() {
    await agentRead(agentFreshTab, scope, 403, "access denied");
    await checkAgentTerminal();
  },

  async initial(expected) {
    scope = expected;
    await until(() => evaluate(() => document.querySelector(".workspace-target-switch")?.value === "local"), "local target");
    assert(!(await requests()).some(r => r.path.startsWith("/api/workspace/target/")));
    console.error("Renderer: Local target rendered.");
    await codeReview();
    console.error("Renderer: Code review dashboard selected.");
    await click(terminalPane + "button", "Start terminal");
    console.error("Renderer: PTY start clicked.");
    await click(terminalPane + "button", "Take input");
    pid = await shell("AWPTYFIRST");
    console.error("Renderer: PTY running.");
    terminalId = await evaluate(() => document.querySelector(".review-terminal-pane select").value);
    const claim = (await requests()).find(r => r.body?.op === "terminal_claim" && r.status === 200);
    assert.equal(claim.body.terminal_id, terminalId);
    originalLease = (await requests()).find(r => r.body?.op === "terminal_input").body.lease;
    assert(originalLease);
    await setDraft();
    await selectTarget(target);
    await until(async () => (await requests()).some(r =>
      r.path.endsWith("/target/capabilities") && r.status === 200), "remote capability");
    await until(() => evaluate(() => document.querySelector(".center-launcher")?.title.includes("/repo")), "remote breadcrumb");
    console.error("Renderer: Remote source selected.");
    await checkTerminal("AWPTYREMOTE");
    console.error("Renderer: original draft, selection, PTY ID, PID and lease retained on remote selection.");
    await openFile(marker);
    fileTab = await pinFile();
    console.error("Renderer: remote File pinned.");
    await tab("Git");
    await click('.git-row[title="remote.txt"]');
    await waitText("modified");
    await click('button[aria-label="Break out Diff into a standalone tab"]');
    diffTab = await activeTab();
    assert.notEqual(fileTab, diffTab);
    await click('.review-hunks button[aria-label="Next hunk"]');
    await until(() => visible(".review-hunks", "Hunk 1/1"), "exact remote hunk");
    await click(".review-mark");
    await until(() => visible('.review-mark[aria-pressed="true"]'), "mark only this remote snapshot");
    console.error("Renderer: independent remote Review pinned.");
    const trace = await requests();
    const review = trace.findLast(r => r.body?.command?.request?.op === "git_open" && r.status === 200);
    reviewId = review.reviewId;
    assert(reviewId);
    assert(!trace.some(r => r.path === "/api/workspace/action" && r.body?.source_id === scope.source_id),
      "remote source must never use the Local endpoint");
    for (const r of trace.filter(r => r.path.endsWith("/target/action"))) {
      assert.equal(r.body.target_id, target);
      assert.equal(r.body.command.source_id, scope.source_id);
      assert(r.body.command.scope_id);
      assert.equal(r.body.command.op, "view");
    }
    await selectTarget("local");
    await until(() => evaluate(() => document.querySelector(".workspace-target-switch")?.value === "local"), "Local switch");
    await openFile("different local source");
    await checkTerminal("AWPTYLOCAL");
  },
  async retained() {
    await refresh(fileTab, "file", scope, 200);
    await waitText("newer");
    const record = await refresh(diffTab, "review", scope, 200);
    assert.equal(record.body.command.request.review_id, reviewId);
    await waitText("modified");
    assert(!(await evaluate(() => document.body.innerText)).includes("different local source"));
    // One genuine capability response is held at the renderer boundary.
    await evaluate(() => { window.fixtureHold = true; });
    await selectTarget(target);
    await until(() => evaluate(() => !!window.fixtureRelease), "held remote capability response");
    await selectTarget("local");
    await evaluate(() => { window.fixtureRelease(); });
    await delay(250);
    assert.equal(await evaluate(() => document.querySelector(".workspace-target-switch").value), "local");
    await openFile("different local source");
    await checkTerminal("AWPTYRETAINED");
  },
  async unavailable() {
    await refresh(fileTab, "file", scope, 503);
    await waitText("Remote read unavailable");
    assert(!(await evaluate(() => document.body.innerText)).includes(marker));
    assert.equal(await evaluate(() => document.querySelector('.doc-tab-target[aria-selected="true"]').innerText), "File");
  },
  async recovered() {
    // Each retry is an explicit click on the same pin while the interrupted
    // rendezvous exchange drains. No client-side reconnect or auto-replay.
    await until(async () => (await refresh(fileTab, "file", scope, [503, 200])).status === 200, "same-source recovery", 24000);
    await waitText("newer");
    const record = await refresh(diffTab, "review", scope, 200);
    assert.equal(record.body.command.request.review_id, reviewId);
    await waitText("modified");
    await checkTerminal("AWPTYRECOVERED");
  },
  async expiry({ expires_at }) {
    await until(() => evaluate(t => [...document.querySelectorAll('.workspace-target-switch option')].some(o => o.value === t), target), "fresh descriptor");
    await selectTarget(target);
    await until(() => evaluate(() => document.querySelector(".center-launcher")?.title.includes("/repo")), "fresh remote source");
    await openFile("newer");
    const pinned = await pinFile();
    await evaluate(() => { window.fixtureHoldFile = true; });
    await click('button[aria-label="Refresh document"]');
    await until(() => evaluate(() => !!window.fixtureRelease), "held authorized File reply");
    await selectTarget("local");
    await click("#" + CSSescape(pinned));
    await until(() => visible(".document-state", "Remote grant expired"), "real grant deadline", Math.max(1000, expires_at / 1000 - Date.now() + 3000));
    await evaluate(() => { window.fixtureRelease(); });
    await until(() => evaluate(() => !window.fixtureRelease), "late reply delivered");
    assert(!(await evaluate(() => document.body.innerText)).includes(marker));
    assert(await evaluate(() => [...document.querySelectorAll('.code-surface:not([hidden]) button[aria-label="Refresh document"]')].every(b => b.disabled)));
    await openFile("different local source");
  },
  async replacement(expected) {
    await refresh(diffTab, "review", scope, 403);
    await waitText("This document is unavailable");
    assert(!(await visible(".review-hunks")), "retired Review also retires its hunk controls and mark");
    assert(!(await evaluate(() => document.body.innerText)).includes(marker));
    await click("#" + CSSescape(fileTab));
    await waitText("Remote source changed");
    assert(await evaluate(() => document.querySelector('.code-surface:not([hidden]) button[aria-label="Refresh document"]').disabled));
    await selectTarget(target);
    await until(() => evaluate(() => document.querySelector(".center-launcher")?.title.includes("/repo")), "replacement breadcrumb");
    await openFile("newer");
    freshTab = await pinFile();
    assert.notEqual(freshTab, fileTab);
    scope = expected;
    await selectTarget("local");
    await checkTerminal("AWPTYREPLACED");
  },
  async revoked() {
    await refresh(freshTab, "file", scope, 403);
    await waitText("This document is unavailable");
    assert(!(await evaluate(() => document.body.innerText)).includes(marker));
    assert(!(await evaluate(() => document.body.innerText)).includes("different local source"));
    await checkTerminal("AWPTYDENIED");
    await click(terminalPane + "button", "Stop");
    await click(terminalPane + "button", "Confirm stop");
    const stopped = await until(async () => (await requests()).find(r => r.body?.op === "terminal_stop" && r.status), "terminal stop");
    assert.equal(stopped.status, 200);
    assert.equal(stopped.body.terminal_id, terminalId);
  },
};

try {
  const port = await until(async () => {
    if (browser.exitCode !== null) throw new Error("Chrome exited: " + browser.exitCode);
    try { return (await readFile(join(profile, "DevToolsActivePort"), "utf8")).split("\n")[0]; }
    catch { return null; }
  }, "private Chrome debugging endpoint", 45000);
  const pages = await (await fetch("http://127.0.0.1:" + port + "/json/list")).json();
  socket = new WebSocket(pages.find(p => p.type === "page").webSocketDebuggerUrl);
  await new Promise((resolve, reject) => {
    socket.addEventListener("open", resolve, { once: true });
    socket.addEventListener("error", reject, { once: true });
  });
  socket.addEventListener("message", event => {
    const message = JSON.parse(event.data);
    if (message.method === "Inspector.targetCrashed") rendererCrashed = true;
    if (message.method === "Page.loadEventFired") loaded = true;
    if (message.method === "Page.javascriptDialogOpening") dialog = message.params;
    if (message.method === "Runtime.exceptionThrown") browserErrors.push(message.params.exceptionDetails.exception?.description || message.params.exceptionDetails.text);
    if (message.method === "Log.entryAdded" && message.params.entry.level === "error") browserErrors.push(message.params.entry.text);
    const callback = pending.get(message.id);
    if (callback) { pending.delete(message.id); callback(message); }
  });
  await call("Page.enable");
  await call("Runtime.enable");
  await call("Log.enable");
  await call("Page.addScriptToEvaluateOnNewDocument", { source: "(" + (() => {
    const fetchReal = window.fetch;
    window.fixtureRequests = [];
    window.fixtureHeartbeats = 0;
    window.fetch = async (path, options) => {
      const url = new URL(path, location.href);
      if (url.pathname.startsWith("/api/dock/")) {
        window.fixtureRequests.push({ path: url.pathname }); // never record proofs
        if (url.pathname === "/api/dock/heartbeat") {
          const reply = await fetchReal(path, options);
          if (reply.ok) window.fixtureHeartbeats++;
          return reply;
        }
        if (url.pathname === "/api/dock/release" && window.fixtureHoldRelease) {
          window.fixtureHoldRelease = false;
          window.fixtureDockStatus = async () => (await fetchReal("/api/dock/status", options)).json();
          await new Promise(resolve => { window.fixtureResumeRelease = resolve; });
          const reply = await fetchReal(path, options);
          window.fixtureReleaseStatus = reply.status;
          return reply;
        }
      }
      if (!url.pathname.startsWith("/api/workspace/")) return fetchReal(path, options);
      const body = options?.body ? JSON.parse(options.body) : null;
      const record = { path: url.pathname, body };
      window.fixtureRequests.push(record);
      const response = await fetchReal(path, options);
      record.status = response.status;
      if (window.fixtureHoldEnter && body?.op === "terminal_input" && body.input.key === "Enter" && response.ok) {
        window.fixtureHoldEnter = false;
        await new Promise(resolve => { window.fixtureDropAck = resolve; });
        window.fixtureDropAck = null;
        throw new TypeError("fixture: input response lost");
      }
      if (body?.command?.request?.op === "git_open" && response.ok) {
        record.reviewId = (await response.clone().json()).result.id;
      }
      if ((url.pathname.endsWith("/target/capabilities") && window.fixtureHold)
        || (body?.command?.request?.op === "file" && response.ok && window.fixtureHoldFile)
        || (body?.command?.request?.op === "agent" && response.ok && window.fixtureHoldAgent)) {
        window.fixtureHold = window.fixtureHoldFile = window.fixtureHoldAgent = false;
        await new Promise(resolve => { window.fixtureRelease = resolve; });
        window.fixtureRelease = null;
      }
      return response;
    };
  }).toString() + ")()" });
  const navigation = await call("Page.navigate", { url: origin });
  assert(!navigation.errorText, navigation.errorText);
  await until(() => loaded, "initial page load");
  await delay(300);
  for await (const line of createInterface({ input: process.stdin })) {
    try {
      const { phase, scope } = JSON.parse(line);
      const value = await phases[phase](scope);
      console.log(JSON.stringify({ ok: true, value }));
    } catch (error) {
      let state;
      if (!String(error).includes("CDP timeout")) try { state = await evaluate(() => ({ url: location.origin + location.pathname, text: document.body?.innerText.slice(-1800), tabs: [...document.querySelectorAll(".doc-tab-target")].map(e => e.innerText), requests: window.fixtureRequests?.filter(r => r.path.includes("/target/") || r.body?.op === "view").slice(-12).map(r => ({ path: r.path, op: r.body?.op || r.body?.command?.request?.op, status: r.status })) })); } catch {}
      console.log(JSON.stringify({ ok: false, error: String(error.stack || error), state, browserErrors: browserErrors.slice(-8) }));
      break;
    }
  }
} finally {
  if (socket?.readyState === WebSocket.OPEN) {
    socket.send(JSON.stringify({ id: ++id, method: "Browser.close" }));
    await delay(500);
    socket.close();
  }
  if (browser.exitCode === null) browser.kill("SIGTERM");
}
