// The editor retains the exact original input and projects authorized native
// packets. It never drives inference, interprets a tool call, or retries it.
const { randomUUID } = require("node:crypto");
const MAX_PROMPT_BYTES = 64 * 1024;
const MAX_ANSWER_BYTES = 4 * 1024 * 1024;
const positiveInteger = n => Number.isSafeInteger(n) && n > 0;
const label = s => typeof s === "string" && s.length > 0;

function preparePrompt(view, prompt, requestId = randomUUID(), outputSchema) {
  const { identity, saved } = view;
  if (view.busy || view.pending || view.needs_reconciliation ||
      !saved || !label(saved.session_id) || !label(saved.branch_id) ||
      !label(identity?.account_id) || !label(identity?.model) ||
      !Number.isSafeInteger(view.revision) || view.revision < 0 ||
      !/^[0-9a-f]{64}$/i.test(view.instance))
    throw new Error("Select an idle private durable owner.");
  if (typeof prompt !== "string" || !prompt.trim() || Buffer.byteLength(prompt) > MAX_PROMPT_BYTES ||
      Buffer.from(prompt, "utf8").toString("utf8") !== prompt)
    throw new Error("The prompt must be nonempty UTF-8 within the owner's 64 KiB Input limit.");
  return { expected_instance: view.instance, input: {
    request_id: requestId, expected_revision: view.revision, prompt,
    account_id: identity.account_id, model: identity.model,
    session_id: saved.session_id, branch_id: saved.branch_id,
    ...(outputSchema === undefined ? {} : { output_schema: outputSchema }),
  }};
}

function toolLabels(records) {
  return (records ?? []).map(record =>
    (record.call?.name ?? record.authored_call_v1?.call?.name ?? "tool") + " · " + record.status);
}

function historyText(view, session, branch) {
  if (!view?.inspection_only || view.session?.id !== session || view.branch?.id !== branch ||
      !Array.isArray(view.history?.turns))
    throw new Error("History does not match the selected saved branch.");
  const history = view.history;
  const lines = ["AW · Read-only history", view.session.title,
    session + "/" + branch + " · " + view.branch.name,
    "Head: " + view.branch.head, "Revision: " + view.branch.revision,
    "The active owner was not switched."];
  if (history.compacted_through)
    lines.push("History compacted through Turn " + history.compacted_through + "; showing the retained ancestry.");
  if (history.summary) lines.push("\nSummary", history.summary);
  if (history.needs_reconciliation) lines.push("This history requires inspection.");
  for (const turn of history.turns) {
    lines.push("", "Turn " + turn.id + " · " + turn.outcome + " · " + turn.model,
      "You", turn.prompt, "", "AW", turn.answer);
    if (turn.error) lines.push(turn.error);
    const tools = toolLabels(turn.tool_records);
    if (tools.length) lines.push("Tools", ...tools);
  }
  const text = lines.join("\n") + "\n";
  if (Buffer.byteLength(text) > MAX_ANSWER_BYTES)
    throw new Error("History exceeds the local display limit.");
  return text;
}

function acceptPromptReceipt(request, receipt) {
  if (!positiveInteger(receipt?.run_id) || receipt.revision !== request.input.expected_revision + 1 ||
      !["accepted", "settled"].includes(receipt.state))
    throw new Error("The owner's acceptance receipt does not match the submitted request.");
  return receipt.run_id;
}

class Conversation {
  constructor(request) {
    this.request = request;
    this.run = undefined;
    this.reset();
  }

  accept(receipt) {
    if (receipt?.output_schema_sha256 !== undefined)
      throw new Error("Unexpected structured answer contract for this message.");
    this.run = acceptPromptReceipt(this.request, receipt);
  }

  reset(status = "Observing original request…") {
    this.sequence = -1;
    this.answer = "";
    this.bytes = 0;
    this.tools = [];
    this.approval = undefined;
    this.status = status;
  }

  replaceAnswer(answer) {
    if (typeof answer !== "string" || Buffer.byteLength(answer) > MAX_ANSWER_BYTES)
      throw new Error("Owner answer exceeds the local display limit.");
    this.answer = answer;
    this.bytes = Buffer.byteLength(answer);
  }

  recordTools(records) {
    this.tools = toolLabels(records);
  }

  packet(packet) {
    if (packet.kind === "end") {
      if (packet.reason?.startsWith("context_revoked")) this.reset("Context revoked.");
      return;
    }
    const { event, data, sequence } = packet;
    if (!Number.isSafeInteger(sequence) || sequence <= this.sequence)
      throw new Error("Unexpected owner observation sequence.");
    const input = this.request.input;
    if (event === "snapshot") {
      const pending = data.pending;
      if (data.instance !== this.request.expected_instance ||
          data.saved?.session_id !== input.session_id || data.saved?.branch_id !== input.branch_id ||
          !positiveInteger(pending?.run_id) || (this.run !== undefined && this.run !== pending.run_id))
        throw new Error("Owner observation differs from the original run.");
      this.run = pending.run_id;
      this.replaceAnswer(pending.answer);
      this.recordTools(pending.tool_records);
      this.approval = pending.approval?.call_id;
    } else if (event === "delta") {
      if (this.sequence < 0 || data.run_id !== this.run || typeof data.text !== "string")
        throw new Error("Unexpected owner answer delta.");
      this.bytes += Buffer.byteLength(data.text);
      if (this.bytes > MAX_ANSWER_BYTES) throw new Error("Owner answer exceeds the local display limit.");
      this.answer += data.text;
    } else return;
    this.sequence = sequence;
  }

  finish(result) {
    if (!result?.found || !result.durable) {
      this.reset("Original durable result unavailable. Nothing was resubmitted.");
      return false;
    }
    const input = this.request.input, receipt = result.receipt;
    if (!positiveInteger(receipt?.run_id) || receipt.revision !== input.expected_revision + 1 ||
        receipt.session_id !== input.session_id || receipt.branch_id !== input.branch_id ||
        (this.run !== undefined && receipt.run_id !== this.run))
      throw new Error("Owner result differs from the original request.");
    this.run = receipt.run_id;
    if (receipt.state !== "settled") {
      this.status = "Original request is not settled. Check it again; nothing was resubmitted.";
      return false;
    }
    // Replace incomplete live text with the exact journaled answer.
    const turn = result.turn;
    if (!turn) {
      this.reset("Receipt settled, but no final Turn was retained. Inspect the original owner.");
      return true;
    }
    if (!positiveInteger(turn.id) || (receipt.turn_id != null && receipt.turn_id !== turn.id))
      throw new Error("Owner result has a mismatched Turn.");
    this.replaceAnswer(turn.answer);
    this.recordTools(turn.tool_records);
    this.approval = undefined;
    this.status = "Turn " + turn.id + " · " + (turn.outcome ?? "unknown") +
      (turn.needs_reconciliation ? " · requires inspection" : "") +
      (turn.error ? "\n" + turn.error : "");
    return true;
  }

  text() {
    const { input } = this.request;
    return "AW · " + input.session_id + "/" + input.branch_id + "\n" +
      "Original request: " + input.request_id + "\n" +
      "Model: " + input.account_id + "/" + input.model + "\n" + this.status +
      "\n\nYou\n" + input.prompt + "\n\nAW\n" + this.answer +
      (this.tools.length ? "\n\nTools\n" + this.tools.join("\n") : "") +
      (this.approval ? "\n\nTool approval pending: " + this.approval + "\nUse AW: Review Tool Approval." : "") + "\n";
  }
}

module.exports = { preparePrompt, acceptPromptReceipt, Conversation, historyText, MAX_PROMPT_BYTES };
