// A tab keeps its latest gesture identifiers so a lost response can be inspected
// under current authority. The exact text and revision for an explicit retry stay in memory.
import { createSignal, onSettled } from "solid-js";
import { api } from "./api.js";
import { randomUUID, restoreTurnInputIds, steerStatus, followupStatus, followupSettlement } from "../model.js";

function load(storageKey) {
  try {
    return restoreTurnInputIds(sessionStorage.getItem(storageKey));
  } catch {}
  return null;
}

const steerLabels = {
  missing: "No steering receipt is visible yet.",
  staged: "Steering text staged. Send has not been confirmed.",
  prepared: "Steer prepared. Check its receipt before continuing.",
  accepted: "Steer accepted for the original Turn.",
  applied: "Steer applied to the original Turn.",
  rejected: "Steer rejected by the owner.",
  unknown: "Steer outcome is uncertain. Inspect the original Turn.",
  inspected: "The owner recorded an inspection of this steer.",
};

const followupLabels = {
  missing: "No follow-up receipt is visible yet.",
  staged: "Follow-up staged. The queue has not confirmed it.",
  prepared: "Follow-up prepared. Check its receipt before continuing.",
  published: "Follow-up published. Waiting for its queue receipt.",
  pending: "Follow-up queued for a later Turn.",
  claimed: "The owner claimed the queued follow-up.",
  accepted: "The Agent accepted the queued follow-up.",
  deleted: "The queued follow-up was deleted.",
  rejected: "The owner rejected the follow-up.",
  unknown: "The follow-up outcome is uncertain. Check its original receipt.",
  inspected: "The owner recorded an inspection of this follow-up.",
};

export function createTurnInput(kind, { current, expire, clearDraft, resumeTarget, snapshot }) {
  const followup = kind === "followup";
  const name = followup ? "follow-up" : "steer";
  const labels = followup ? followupLabels : steerLabels;
  const statusOf = followup ? followupStatus : steerStatus;
  const confirmed = followup ? ["pending", "claimed", "accepted", "settled"] : ["accepted", "applied"];
  const replaceable = followup ? ["settled", "deleted", "rejected", "inspected"] : ["accepted", "applied", "rejected", "inspected"];
  const storageKey = "aw.prompt." + kind;
  const endpoint = "/api/prompts/" + kind;
  const [saved, setSaved] = createSignal(load(storageKey));
  const [state, setState] = createSignal(null);
  const [message, setMessage] = createSignal("");
  const [busy, setBusy] = createSignal(false);
  const [original, setOriginal] = createSignal(null);
  const [receipt, setReceipt] = createSignal(null);
  const [lastResume, setLastResume] = createSignal(null);
  let epoch = 0;
  let refreshRequested = false;

  function remember(value) {
    setSaved(value);
    try {
      if (value) sessionStorage.setItem(storageKey, JSON.stringify(value));
      else sessionStorage.removeItem(storageKey);
    } catch {}
  }

  function record(result) {
    setReceipt(result);
    const status = statusOf(result);
    setState(status);
    const turn = result.queue?.turn_id;
    const turnLabel = Number.isSafeInteger(turn) && turn > 0 ? ` Turn ${turn}.` : "";
    setMessage(followup && status === "settled" ? ""
      : (labels[status] ?? `Unrecognized ${name} receipt.`) + turnLabel);
    const attempt = original();
    if (confirmed.includes(status) && attempt) {
      clearDraft(attempt);
      setOriginal(null);
    }
  }

  function reset() {
    epoch++;
    refreshRequested = false;
    setReceipt(null);
    setLastResume(null);
    setOriginal(null);
    setState(null);
    setMessage("");
    setBusy(false);
  }

  async function lookup(ids, token, explicit = false) {
    try {
      const result = await api(endpoint, {action: "inspect", ...ids});
      if (token === epoch) {
        record(result);
        if (explicit) setLastResume(null);
      }
    } catch (error) {
      if (token === epoch) {
        // The Queue may have changed since the last successful read. Keep
        // the gesture key, not permission to Resume or retry a stale receipt.
        setReceipt(null);
        setState(null);
        if (error.status === 401) expire();
        else setMessage(error.message);
      }
    }
  }

  function finish(token) {
    if (token !== epoch) return;
    setBusy(false);
    if (refreshRequested) {
      refreshRequested = false;
      onSettled(() => { if (token === epoch) void inspect(); });
    }
  }

  async function inspect(explicit = false) {
    const ids = saved(), token = epoch;
    if (!ids) return;
    if (busy()) { refreshRequested = true; return; }
    setBusy(true);
    try {
      await lookup(ids, token, explicit === true);
    } finally {
      finish(token);
    }
  }

  // A confirmed Pending item has its own durable identity in Open Queue.
  // Never displace the only key for an unconfirmed Send.
  const canStart = () => !saved() || replaceable.includes(state())
    || (followup && state() === "pending" && snapshot()?.followup_queue);
  const canRetry = () => Boolean(original() && current(original().target) && ["missing", "staged"].includes(state()));

  async function send(target, draft, retry = false) {
    if (busy() || !current(target) || (retry ? !canRetry() : !canStart())) return;
    const token = ++epoch;
    const ids = retry ? saved() : {request_id: target.request_id, key: randomUUID()};
    let attempt = retry ? original() : null;
    if (!ids || (retry && !attempt)) return;
    setBusy(true);
    let submitted = false;
    try {
      if (!retry) {
        const plan = await api(endpoint, {action: "inspect", ...ids});
        if (token !== epoch || !current(target)) return;
        if (!Number.isSafeInteger(plan.inputs_revision) || plan.inputs_revision < 1) throw new Error("Invalid Input plan revision.");
        attempt = {target, text: draft.text, origin: draft.origin, revision: plan.inputs_revision};
        setOriginal(attempt);
        remember(ids);
        setReceipt(null);
        setLastResume(null);
        setState(null);
      }
      submitted = true;
      setMessage(followup ? "Queuing follow-up…" : "Submitting steer…");
      const result = await api(endpoint, {
        action: "send", ...ids, ...target, inputs_revision: attempt.revision, text: attempt.text,
      });
      if (token === epoch) record(result);
    } catch (error) {
      if (token !== epoch) return;
      if (error.status === 401) { expire(); return; }
      setMessage(error.message);
      if (submitted) await lookup(ids, token);
    } finally {
      finish(token);
    }
  }

  function resumable() {
    if (!followup || !saved() || busy()) return null;
    const target = resumeTarget(receipt());
    const prior = lastResume();
    if (prior && prior.expected_instance === target?.expected_instance
        && prior.expected_revision === target?.expected_revision) return null;
    return target;
  }

  async function resume() {
    const target = resumable();
    if (!target) return;
    const ids = saved(), token = ++epoch;
    setLastResume(target);
    setBusy(true);
    setMessage("Resuming the original follow-up…");
    try {
      const result = await api(endpoint, {action: "resume", ...ids, ...target});
      if (token === epoch) record(result);
    } catch (error) {
      if (token !== epoch) return;
      if (error.status === 401) { expire(); return; }
      setMessage(error.message);
      await lookup(ids, token);
    } finally {
      finish(token);
    }
  }

  return {
    name, saved, state, receipt, busy, inspect, send, reset, canStart, canRetry, resumable, resume,
    message: () => message() || (followup && state() === "settled" ? followupSettlement(snapshot(), receipt()) : ""),
    retry() {
      const attempt = original();
      if (attempt) return send(attempt.target, attempt, true);
    },
    dismiss() { reset(); remember(null); },
  };
}
