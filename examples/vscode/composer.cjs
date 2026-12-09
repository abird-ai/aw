// One human gesture, using the existing original-Actor composer contract.
const { randomUUID } = require("node:crypto");
const { MAX_PROMPT_BYTES } = require("./conversation.cjs");

function runningTarget(view, original) {
  const pending = view.pending, target = pending?.steer, saved = view.saved;
  if (!saved || !target || !/^[0-9a-f]{64}$/i.test(view.instance) ||
      typeof target.request_id !== "string" || !Number.isSafeInteger(target.turn_id) ||
      target.turn_id < 1 || !Number.isSafeInteger(pending.run_id) || pending.run_id < 1)
    throw new Error("No admitted running Turn is available.");
  if (original && (view.instance !== original.expected_instance ||
      saved.session_id !== original.input.session_id || saved.branch_id !== original.input.branch_id ||
      target.request_id !== original.input.request_id))
    throw new Error("The running Turn differs from the original observed message.");
  return {
    request_id: target.request_id, expected_instance: view.instance,
    run_id: pending.run_id, turn_id: target.turn_id,
  };
}

function prepareComposer(op, view, original, key = randomUUID()) {
  return { op, ...runningTarget(view, original), key };
}

function inspectComposer(target) {
  const { op, request_id, key } = target;
  return { op, action: "inspect", request_id, key };
}

function sendComposer(target, plan, text) {
  if (!Number.isSafeInteger(plan?.inputs_revision) || plan.inputs_revision < 1 || plan.add || plan.send)
    throw new Error("The original Input plan is unavailable or already claimed.");
  if (typeof text !== "string" || !text.trim() || Buffer.byteLength(text) > MAX_PROMPT_BYTES ||
      Buffer.from(text, "utf8").toString("utf8") !== text)
    throw new Error("Steering text must be nonempty UTF-8 within the Input limit.");
  return { action: "send", ...target, inputs_revision: plan.inputs_revision, text };
}

function composerStatus(result) {
  if (result?.queue) return "queue " + result.queue.state +
    (result.queue.turn_id == null ? "" : " · Turn " + result.queue.turn_id);
  if (result?.delivery) return "delivery " + result.delivery;
  if (result?.send) return "Send " + result.send.state;
  if (result?.add) return "Add " + result.add.state + "; delivery not established";
  return "No original composer receipt; nothing was resubmitted.";
}

function composerSettled(op, result) {
  return op === "steer" ? ["applied", "rejected", "inspected"].includes(result?.delivery) :
    ["settled", "deleted", "inspected"].includes(result?.queue?.state);
}

function questionInspect(target) {
  return { op: "question", action: "inspect", request_id: target.request_id, call_id: target.call_id };
}

function questionDecision(target, plan, action, text) {
  if (action === "skip") {
    if (plan.status !== "waiting" || !plan.question?.wait_for)
      throw new Error("The required question is no longer waiting.");
    return { op: "question", action, ...target };
  }
  if (!["pending", "waiting", "staged"].includes(plan.status) ||
      !Number.isSafeInteger(plan.inputs_revision) || plan.inputs_revision < 1)
    throw new Error("The original question is not accepting answers.");
  if (typeof text !== "string" || !text.trim() || Buffer.byteLength(text) > 4096 ||
      Buffer.from(text, "utf8").toString("utf8") !== text)
    throw new Error("The answer must be nonempty UTF-8 within 4096 bytes.");
  return { op: "question", action: "answer", ...target, inputs_revision: plan.inputs_revision, text };
}

function approvalTarget(view, original) {
  const target = runningTarget(view, original);
  const ref = view.pending.approval;
  if (typeof ref?.call_id !== "string" || !ref.call_id ||
      !/^[0-9a-f]{64}$/.test(ref.request_sha256))
    throw new Error("No original tool approval is available.");
  return { ...target, call_id: ref.call_id, request_sha256: ref.request_sha256 };
}

function inspectApproval(target) {
  const { request_id, call_id, request_sha256 } = target;
  return { op: "approval", action: "inspect", request_id, call_id, request_sha256 };
}

function approvalReview(target, proposal) {
  if (proposal?.call_id !== target.call_id || proposal.request_sha256 !== target.request_sha256)
    throw new Error("The approval proposal differs from the original reference.");
  if (proposal.status !== "pending")
    throw new Error("The original approval is " + proposal.status + ".");
  if (typeof proposal.root !== "string" ||
      !(proposal.tool === "write" && typeof proposal.path === "string" && typeof proposal.content === "string" ||
        proposal.tool === "bash" && typeof proposal.arguments?.command === "string" && typeof proposal.sandboxed === "boolean"))
    throw new Error("The complete original tool proposal is unavailable.");
  // Keep every field visible, including exact whitespace/controls in strings.
  // JSON is data in a readonly text document, never a shell command or HTML.
  const text = JSON.stringify({ request_id: target.request_id, turn_id: target.turn_id, ...proposal }, null, 2)
    .replace(/[\u007f-\u009f\u202a-\u202e\u2066-\u2069]/g, c => "\\u" + c.charCodeAt(0).toString(16).padStart(4, "0"));
  if (Buffer.byteLength(text) > 4 * 1024 * 1024)
    throw new Error("The complete approval exceeds the local display limit.");
  return text + "\n";
}

function approvalDecision(target, action) {
  if (!["approve", "decline"].includes(action)) throw new Error("Explicit approval decision required.");
  return { op: "approval", action, ...target };
}

module.exports = { runningTarget, prepareComposer, inspectComposer, sendComposer,
  composerStatus, composerSettled, questionInspect, questionDecision,
  approvalTarget, inspectApproval, approvalReview, approvalDecision };
