// Pure UI projection helpers. No provider calls, cookies or DOM access here.
export const MAX_PROMPT_BYTES = 128 * 1024;

// LAN HTTP lacks randomUUID in some browsers. getRandomValues still supplies
// secure randomness for the same v4 request and client ID format.
export function randomUUID(source = globalThis.crypto) {
  if (source.randomUUID) return source.randomUUID();
  const bytes = source.getRandomValues(new Uint8Array(16));
  bytes[6] = (bytes[6] & 0x0f) | 0x40;
  bytes[8] = (bytes[8] & 0x3f) | 0x80;
  const hex = Array.from(bytes, b => b.toString(16).padStart(2, '0')).join('');
  return [hex.slice(0, 8), hex.slice(8, 12), hex.slice(12, 16), hex.slice(16, 20), hex.slice(20)].join('-');
}
// A child has its own identity and receipt, not a provider proposal.
export function toolRecordLabel(record) {
  if (record && Object.hasOwn(record, 'authored_call_v1')) {
    const child = record.authored_call_v1;
    const name = child?.call?.name;
    const parent = child?.origin?.parent_call_id;
    const valid = value => typeof value === 'string' && /^[A-Za-z0-9_.:-]{1,128}$/.test(value);
    if (record.call != null || !valid(name) || !valid(parent)) return 'unknown authored tool';
    return name + ' · authored child of ' + parent;
  }
  return record?.call?.name || 'tool';
}
export const utf8Bytes = (text) => new TextEncoder().encode(text).length;
// Older owners exposed foreground web prompts through pending alone.
export const sessionBusy = snapshot => Boolean(snapshot?.busy || snapshot?.pending);
export const MAX_INPUT_PARTS = 32;
export const MAX_MEDIA_BYTES = 32 * 1024 * 1024;
export function canSend(snapshot, posting, text, attachments = 0) {
  if (!snapshot || posting || sessionBusy(snapshot) || snapshot.needs_reconciliation) return false;
  if (attachments && (!snapshot.prompt_attachments || attachments + Number(Boolean(text)) > MAX_INPUT_PARTS)) return false;
  return Boolean(text.trim() || attachments) && utf8Bytes(text) <= MAX_PROMPT_BYTES;
}
export function pendingCancelTarget(snapshot) {
  const run = snapshot?.pending?.run_id;
  return snapshot?.instance && Number.isSafeInteger(run) && run > 0
    ? { expected_instance: snapshot.instance, run_id: run }
    : null;
}
export function pendingSteerTarget(snapshot) {
  const target = pendingCancelTarget(snapshot);
  const steer = snapshot?.pending?.steer;
  if (!target || !steer || !Number.isSafeInteger(steer.turn_id) || steer.turn_id < 1
      || typeof steer.request_id !== 'string' || !/^[A-Za-z0-9_-]{1,64}$/.test(steer.request_id)) return null;
  return { ...target, request_id: steer.request_id, turn_id: steer.turn_id };
}
// The snapshot supplies candidate IDs. Only the owner's question lookup supplies form content.
export function turnQuestionCalls(records) {
  return (records ?? []).filter(record =>
    !record.authored_call_v1 && record.call?.name === 'ask_user' && record.effect === 'control'
    && (((record.status === 'running' || record.status === 'interrupted') && record.output == null
         && typeof record.call.arguments?.wait_for === 'string')
      || (record.status === 'succeeded' && record.output?.is_error === false && !record.output.truncated))
    && typeof record.call.id === 'string' && /^[A-Za-z0-9_.:-]{1,128}$/.test(record.call.id)
  );
}
export function questionCallIds(records) {
  return turnQuestionCalls(records).map(record => record.call.id);
}
export function restoreTurnInputIds(raw) {
  try {
    const value = JSON.parse(raw);
    if (typeof value?.request_id === 'string' && /^[A-Za-z0-9_-]{1,64}$/.test(value.request_id)
        && typeof value.key === 'string' && /^[a-f0-9-]{36}$/i.test(value.key)) {
      return {request_id: value.request_id, key: value.key};
    }
  } catch {}
  return null;
}
export const restoreSteerIds = restoreTurnInputIds;
function stagedInputStatus(result) {
  const added = result.add?.state;
  return result.send?.state ?? (added === 'applied' ? 'staged' : added ?? 'missing');
}
export function steerStatus(result) {
  return result.delivery ?? stagedInputStatus(result);
}
export function followupStatus(result) {
  if (result.queue) return result.queue.state;
  return result.send?.state === 'applied' ? 'published' : stagedInputStatus(result);
}
// Queue settlement is custody, not an answer. Only an exact authorized
// Turn on the visible branch can add an execution outcome to the receipt.
export function followupSettlement(snapshot, receipt) {
  const queue = receipt?.queue;
  if (queue?.state !== 'settled') return null;
  const id = queue.turn_id;
  const missing = 'Follow-up delivery settled. No confirmed result in this view.';
  if (!Number.isSafeInteger(id) || id <= 0 || !receipt.session_id || !receipt.branch_id
      || snapshot?.saved?.session_id !== receipt.session_id || snapshot.saved.branch_id !== receipt.branch_id) return missing;
  const turn = snapshot.turns?.find(t => t.id === id);
  if (turn?.needs_reconciliation) return `Follow-up delivered. Inspect Turn ${id} before continuing.`;
  switch (turn?.outcome) {
    case 'completed': return `Follow-up settled. Turn ${id} completed.`;
    case 'cancelled': return `Follow-up delivered. Turn ${id} was cancelled.`;
    case 'failed': return `Follow-up delivered. Turn ${id} failed.`;
    case 'incomplete': return `Follow-up delivered. Turn ${id} is incomplete.`;
    default: return missing;
  }
}
function idleSavedView(snapshot) {
  const saved = snapshot?.saved;
  if (typeof snapshot?.instance !== 'string' || !snapshot.instance
      || !Number.isSafeInteger(snapshot.revision) || snapshot.revision < 0 || sessionBusy(snapshot)
      || typeof saved?.session_id !== 'string' || !saved.session_id
      || typeof saved.branch_id !== 'string' || !saved.branch_id) return null;
  return { expected_instance: snapshot.instance, expected_revision: snapshot.revision };
}
function pendingFollowupView(snapshot, receipt) {
  const queue = receipt?.queue;
  const target = idleSavedView(snapshot);
  if (!target || queue?.state !== 'pending' || queue.turn_id != null
      || !Number.isSafeInteger(queue.revision) || queue.revision < 1
      || snapshot.saved.session_id !== receipt.session_id || snapshot.saved.branch_id !== receipt.branch_id) return null;
  return target;
}
// Inspection covers the Session. An edit or move invalidates only original-key Resume.
export function followupResumeTarget(snapshot, receipt) {
  if (snapshot?.needs_reconciliation || receipt?.queue?.revision !== 1) return null;
  return pendingFollowupView(snapshot, receipt);
}
export function followupInspectionTarget(snapshot, receipt) {
  if (snapshot?.needs_reconciliation !== true) return null;
  const target = pendingFollowupView(snapshot, receipt);
  return target && {...target, session_id: receipt.session_id, branch_id: receipt.branch_id};
}
// Stopping a required question can leave a Session hold without a pending
// follow-up receipt. This target authorizes neither a reply nor a restart.
export function stoppedQuestionInspectionTarget(snapshot) {
  const target = idleSavedView(snapshot);
  const turn = snapshot?.turns?.at(-1);
  if (!target || !snapshot.followup_queue || snapshot.saved.imported
      || snapshot.needs_reconciliation !== true || turn?.needs_reconciliation !== true
      || turn.outcome !== 'cancelled' || !turnQuestionCalls(turn.tool_records)
        .some(call => call.status === 'interrupted')) return null;
  const {session_id, branch_id} = snapshot.saved;
  return {...target, session_id, branch_id};
}
function validTurnText(text, maxBytes) {
  return Boolean(text.trim()) && utf8Bytes(text) <= maxBytes && !/[\u0000-\u0008\u000b-\u001f\u007f-\u009f]/u.test(text);
}
export const canSteerText = text => validTurnText(text, 65536);
export const canAnswerQuestion = text => validTurnText(text, 4096);
export const isSubmitKey = (event) => event.key === 'Enter' && !event.shiftKey && !event.isComposing && event.keyCode !== 229;
export const needsDraftPublicationConsent = (text, active) => !active && String(text || '').trim().length > 0;
export function acceptSnapshot(current, next) {
  if (!next || typeof next.instance !== 'string' || !Number.isSafeInteger(next.sequence) || !Number.isSafeInteger(next.revision) || !Array.isArray(next.turns)) throw new Error('Invalid session snapshot.');
  if (next.saved && (typeof next.saved.session_id !== 'string' || typeof next.saved.branch_id !== 'string' || typeof next.saved.head !== 'string')) throw new Error('Invalid saved-session target.');
  if (current && current.instance === next.instance && next.sequence < current.sequence) return current;
  return next;
}
export function acceptDelta(current, sequence, delta) {
  if (!current || !Number.isSafeInteger(sequence) || sequence <= current.sequence) return { snapshot: current, resync: false, applied: false };
  if (sequence !== current.sequence + 1 || !current.pending || current.pending.run_id !== delta.run_id || typeof delta.text !== 'string') return { snapshot: current, resync: true, applied: false };
  return { snapshot: { ...current, sequence, pending: { ...current.pending, answer: current.pending.answer + delta.text } }, resync: false, applied: true };
}
// Preserve the original body/id on an ambiguous POST. Never automatically resend.
export function submission(snapshot, prompt, requestId, choice = null, attachmentCount = 0) {
  if (!canSend(snapshot, false, prompt, attachmentCount)) throw new Error('Session is busy or prompt is empty/too large.');
  const body = { request_id: requestId, expected_revision: snapshot.revision, prompt };
  if (snapshot.saved) { body.session_id = snapshot.saved.session_id; body.branch_id = snapshot.saved.branch_id; }
  if (choice) {
    if (!Array.isArray(snapshot.accounts) || !snapshot.accounts.some(a => a.id === choice.account_id && a.allowed_models?.includes(choice.model))) throw new Error('Account/model not in this caller’s permitted choices.');
    body.account_id = choice.account_id; body.model = choice.model;
  }
  return body;
}

// Rendering/typing has no credential acquisition or model-discovery side effect.
export function accountChoices(snapshot) {
  return (snapshot?.accounts || []).flatMap(a => (a.allowed_models || []).map(model => ({account_id: a.id, model, account_kind: a.account_kind || 'configured', inference_executor: a.inference_executor || 'unknown', payer: a.payer && ['user','shared'].includes(a.payer.kind) && typeof a.payer.id === 'string' ? {kind:a.payer.kind,id:a.payer.id} : null})));
}

// UI-only projection; switching a server-owned view cannot silently retarget an unsent draft.
export function draftTargetChanged(previous, next, text, attachmentCount = 0) {
  if (!previous || (!text.trim() && !attachmentCount)) return false;
  return previous.instance !== next.instance ||
    (previous.saved?.session_id || null) !== (next.saved?.session_id || null) ||
    (previous.saved?.branch_id || null) !== (next.saved?.branch_id || null);
}
// The tab retains only this opaque id. The prompt and retry body stay in memory.
export const promptReceiptStorageKey = 'aw.prompt.request-id';
export function restorePromptId(storage) {
  const id = storage.getItem(promptReceiptStorageKey);
  return typeof id === 'string' && /^[0-9a-f]{8}(?:-[0-9a-f]{4}){3}-[0-9a-f]{12}$/i.test(id) ? id : null;
}
export function confirmedPromptReceipt(value) {
  return value && Number.isSafeInteger(value.run_id) && value.run_id > 0
    && Number.isSafeInteger(value.revision) && value.revision >= 0
    && ['accepted', 'settled', 'interrupted'].includes(value.state);
}
export function canRetryPrompt(current, original) {
  if (!current || !original || current.instance !== original.instance || sessionBusy(current)
      || current.needs_reconciliation || current.revision !== original.body.expected_revision) return false;
  if (current.identity?.actor !== original.identity?.actor) return false;
  if (!original.body.account_id && (current.identity?.account_id !== original.identity?.account_id
      || current.identity?.model !== original.identity?.model)) return false;
  return (current.saved?.session_id ?? null) === (original.body.session_id ?? null)
    && (current.saved?.branch_id ?? null) === (original.body.branch_id ?? null);
}

export function submissionSettled(receipt) {
  return receipt?.state === 'settled' || receipt?.state === 'interrupted';
}

// Display identity only from the authenticated snapshot. Never copy it into a
// prompt/request body: the server derives authority from its session token.
export function principalLabel(snapshot) {
  const actor = snapshot?.identity?.actor;
  return typeof actor === 'string' && /^[A-Za-z0-9:._@-]{1,128}$/.test(actor) ? actor : 'Authenticated participant';
}
