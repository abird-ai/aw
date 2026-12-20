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
const tab = text => click(".doc-tab-target", text);
const activeTab = () => evaluate(() => document.querySelector('.doc-tab-target[aria-selected="true"]')?.id);
const selectTarget = value => evaluate(value => {
  const element = document.querySelector(".workspace-target-switch");
  element.value = value;
  element.dispatchEvent(new Event("change", { bubbles: true }));
}, value);
const waitText = text => until(() => evaluate(t => document.body.innerText.includes(t), text), "render " + text);
const requests = () => evaluate(() => window.fixtureRequests);
const terminalPane = ".review-terminal-pane ";
const draft = "original local draft, never submitted";
let fileTab, diffTab, freshTab, terminalId, pid, scope, reviewId, originalLease;

async function setDraft() {
  await evaluate(value => {
    const e = document.querySelector(".review-composer textarea");
    window.fixtureDraft = e;
    e.focus(); e.value = value;
    e.dispatchEvent(new Event("input", { bubbles: true }));
    e.setSelectionRange(2, 11, "backward");
  }, draft);
}
async function checkDraft() {
  await tab("Review");
  assert.deepEqual(await evaluate(() => {
    const e = document.querySelector(".review-composer textarea");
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
async function chooseRemoteAgent(expected, title = "Fixture remote Agent", answer = marker) {
  await click('button[aria-label="Activity"]');
  await until(() => evaluate(t => [...document.querySelectorAll('select[aria-label="Remote Agent target"] option')].some(o => o.value === t), target), "Agent descriptor");
  await evaluate(t => {
    const element = document.querySelector('select[aria-label="Remote Agent target"]');
    element.value = t;
    element.dispatchEvent(new Event("change", { bubbles: true }));
  }, target);
  await click(`button[aria-label^="Open remote read-only view of ${title}"]`);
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
  await tab("Review");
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

const phases = {
  async coding_start(code) {
    await until(() => visible(".pair-card input"), "pairing form");
    await evaluate(() => document.querySelector(".pair-card input").focus());
    await call("Input.insertText", { text: code });
    await click(".pair-card button", "Connect");
    await until(() => visible(".doc-tab-target", "Git"), "workspace loaded");
    await click("#workspace-tab-chat");
    await compose("Fix the failing addition test.", "Send ↑");
    await approveBash("python3 -B test_add.py");
    await approveBash("sh worker.sh");
    await until(() => visible(".tool-row", "bash · running"), "foreground process");
    await click(".tool-row.failure summary");
    await waitText("expected seven");
    await compose("Retest the repair.", "Steer");
    await waitText("Steer accepted");
    await compose("Summarize in one sentence.", "Queue follow-up");
    await waitText("Follow-up queued");
  },
  async coding_question() {
    await approveBash("sh independent.sh");
    await waitText("Which change?");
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
    await tab("Git");
    await click('button[aria-label="Refresh Git"]');
    await until(() => evaluate(() => {
      const group = [...document.querySelectorAll(".git-group")].find(el => el.innerText.includes("Unstaged"));
      const row = group?.nextElementSibling;
      if (!row?.matches('.git-row[title="calc.py"]')) return false;
      row.click();
      return true;
    }), "unstaged calc.py");
    await waitText("a + b");
    await waitText("a - b");
    await click("#workspace-tab-chat");
    await compose("Revert the fix.", "Send ↑");
    await click(".tool-approval button", "Decline");
    await waitText("File write declined.");
  },
  async coding_decline_stop() {
    await compose("Ask before changing more.", "Send ↑");
    await waitText("Continue working?");
    await click(composer + " button", "Stop");
    await waitText("cancelled");
  },
  async crash_offer() {
    await tab("Review"); await setDraft();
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
  async crash_renderer() {
    await startPartitionTerminal(); await holdQueuedInput();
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
    loaded = false;
    await call("Page.reload");
    await until(() => loaded, "replacement renderer load");
    await tab("Review");
    await until(() => visible(terminalPane + ".terminal-screen.viewer", "PARTITIONBEFORE:" + pid), "replacement views original shell");
    assert.equal(await evaluate(() => document.querySelector(".review-terminal-pane select").value), terminalId);
    assert.equal(await evaluate(() => location.hash), "");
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
  },
  async agent_recovered() {
    await agentRead(agentOldTab, agentOldScope, 200, marker);
    await checkTerminal("AWPTYAGENTBACK");
  },
  async agent_initial(expected) {
    agentOldScope = expected;
    await tab("Review");
    assert(!(await requests()).some(r => r.path.startsWith("/api/workspace/target/")));
    await click(terminalPane + "button", "Start terminal");
    await click(terminalPane + "button", "Take input");
    pid = await shell("AWPTYAGENTFIRST");
    terminalId = await evaluate(() => document.querySelector(".review-terminal-pane select").value);
    originalLease = (await requests()).find(r => r.body?.op === "terminal_input").body.lease;
    await setDraft();
    agentOldTab = await chooseRemoteAgent(expected);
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
    await evaluate(() => { window.fixtureHoldAgent = true; });
    await click(agentRefresh);
    await until(() => evaluate(() => !!window.fixtureRelease), "held successful Agent reply");
    await until(() => visible(agentPanel, "grant expired"), "known grant expiry");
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
    await tab("Review");
    console.error("Renderer: Review selected.");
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
    await until(() => evaluate(() => document.querySelector(".workspace-breadcrumb")?.title.includes("/repo")), "remote breadcrumb");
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
    await until(() => evaluate(() => document.querySelector(".workspace-breadcrumb")?.title.includes("/repo")), "fresh remote source");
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
    assert(!(await evaluate(() => document.body.innerText)).includes(marker));
    await click("#" + CSSescape(fileTab));
    await waitText("Remote source changed");
    assert(await evaluate(() => document.querySelector('.code-surface:not([hidden]) button[aria-label="Refresh document"]').disabled));
    await selectTarget(target);
    await until(() => evaluate(() => document.querySelector(".workspace-breadcrumb")?.title.includes("/repo")), "replacement breadcrumb");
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
    window.fetch = async (path, options) => {
      const url = new URL(path, location.href);
      if (url.pathname.startsWith("/api/dock/")) {
        window.fixtureRequests.push({ path: url.pathname }); // never record proofs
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
