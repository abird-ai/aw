import { pendingCancelTarget, pendingSteerTarget, sessionBusy, toolRecordLabel, turnQuestionCalls } from "../model.js";
import { sessionTarget } from "../workspace-model.js";

// Factual tool outcomes for every browser surface. A color or symbol is
// secondary: the explicit status text always survives light/dark/mono and
// unknown or interrupted receipts never become "succeeded".
const knownStatuses = new Set([
  "running", "pending", "succeeded", "failed", "denied",
  "interrupted", "cancelled", "unknown",
]);
const failedStatuses = new Set(["failed", "denied", "interrupted"]);

export function toolPresentation(tool) {
  const raw = String(tool?.status ?? "unknown").toLowerCase();
  const status = knownStatuses.has(raw) ? raw : "unknown";
  if (failedStatuses.has(status) || tool?.output?.is_error === true) {
    return { tone: "failure", symbol: "×",
      status: failedStatuses.has(status) ? status : "failed" };
  }
  if (status === "succeeded") {
    return { tone: "success", symbol: "✓", status };
  }
  return { tone: "neutral",
    symbol: status === "unknown" ? "?" : status === "cancelled" ? "–" : "·",
    status };
}

// Check the whole turn, not just the displayed window or Problems subset.
export function toolCallNumbers(records) {
  const calls = new Map();
  for (const [index, record] of (records || []).entries()) {
    const id = record.call?.id;
    if (typeof id === "string" && id) calls.set(id, calls.has(id) || record.authored_call_v1 ? null : index + 1);
  }
  return calls;
}

// A run ID is not a turn number. Only the owner's explicit turn reference
// lets a live inspection follow the call into recorded history.
export function activityPoint(snapshot, turn, call = null) {
  const live = turn === snapshot?.pending;
  const run = live ? pendingCancelTarget(snapshot)?.run_id : null;
  if (!turn || (live ? !run : !snapshot?.turns.includes(turn))) return null;
  const id = live ? pendingSteerTarget(snapshot)?.turn_id : turn.id;
  return { scope: sessionTarget(snapshot), run, id, call };
}

export function activityPosition(snapshot, point) {
  if (!snapshot || point?.scope !== sessionTarget(snapshot)) return null;
  const { pending, turns } = snapshot;
  const live = point.run != null && point.run === pending?.run_id;
  let index = turns.length;
  if (live) {
    if (point.id != null && pendingSteerTarget(snapshot)?.turn_id !== point.id) return null;
  } else {
    if (!Number.isSafeInteger(point.id)) return null;
    index = turns.findIndex(turn => turn.id === point.id);
    if (index < 0 || index !== turns.findLastIndex(turn => turn.id === point.id)) return null;
  }
  const turn = live ? pending : turns[index];
  if (point.call && !toolCallNumbers(turn.tool_records).get(point.call)) return null;
  return { index, live };
}

// Keep a running call or failure reachable even after many quick successes.
// Newest first within each group; call numbers still follow the owner’s order.
export function activityNowTools(records) {
  const limit = 16;
  const running = [], issues = [], recent = [];
  for (let i = records.length - 1; i >= 0 && running.length < limit; i--) {
    const tool = records[i];
    const { status, tone } = toolPresentation(tool);
    const group = status === "running" ? running : tone === "failure" ? issues : recent;
    if (group.length < limit) group.push(tool);
  }
  return [...running, ...issues, ...recent].slice(0, limit);
}

// Only the foreground snapshot describes live work. A delegation or run
// recorded in the session catalog does not imply a wait or a live process.
export function activityState(snapshot, account, showTools = false) {
  if (!snapshot) return "Connecting";
  if (snapshot.needs_reconciliation) return "Needs attention";
  const pending = snapshot.pending;
  if (pending?.approval) return "Approval pending";
  if (turnQuestionCalls(pending?.tool_records).some(record => record.status === "running")) return "Question pending";
  if (showTools && pending?.tool_records) {
    let running = 0, issues = 0, current;
    for (const tool of pending.tool_records) {
      const { status, tone } = toolPresentation(tool);
      if (status === "running") { running++; current = tool; }
      if (tone === "failure") issues++;
    }
    if (running > 1) return running + " tool calls running";
    if (current) return ["Running " + toolRecordLabel(current), current.execution_site].filter(Boolean).join(" · ");
    if (issues) return "Working · " + issues + (issues === 1 ? " tool issue" : " tool issues");
  }
  if (sessionBusy(snapshot)) return "Working";
  return snapshot.identity || account ? "Ready" : "Setup needed";
}

// Apply limits before filtering. A completed turn can still contain failures.
export function activityHistory(turns = [], problems = false) {
  let remaining = 128, index = turns.length, omitted = false;
  const rows = [];
  while (index > 0 && remaining && turns.length - index < 64) {
    const turn = turns[--index];
    const tools = (turn.tool_records || []).slice(-remaining);
    remaining -= tools.length;
    if (turn.tool_records?.length > tools.length) omitted = true;
    const shown = problems ? tools.filter(tool => toolPresentation(tool).tone === "failure") : tools;
    if (!problems || shown.length || turn.needs_reconciliation || ["failed", "incomplete", "cancelled"].includes(turn.outcome)) {
      rows.push({ turn, index, tools: shown });
    }
  }
  return { rows, omitted: omitted || index > 0 };
}
