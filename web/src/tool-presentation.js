import { sessionBusy, toolRecordLabel, turnQuestionCalls } from "../model.js";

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

// Only the foreground snapshot describes live work. A delegation or run
// recorded in the session catalog does not imply a wait or a live process.
export function activityState(snapshot, account, showTools = false) {
  if (!snapshot) return "Connecting";
  if (snapshot.needs_reconciliation) return "Needs attention";
  const pending = snapshot.pending;
  if (pending?.approval) return "Approval pending";
  if (turnQuestionCalls(pending?.tool_records).some(record => record.status === "running")) return "Question pending";
  if (showTools && pending?.tool_records) {
    const running = pending.tool_records.filter(tool => tool.status === "running");
    if (running.length > 1) return running.length + " tool calls running";
    if (running.length) {
      const tool = running[0];
      return ["Running " + toolRecordLabel(tool), tool.execution_site].filter(Boolean).join(" · ");
    }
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
