// Memory-only read-only views. Transport/authentication belong to the existing
// HTTP adapter; these IDs and snapshots never grant Store or Agent authority.
export const AGENT_VIEW_LIMITS = Object.freeze({
  views: 8,
  snapshotBytes: 4 * 1024 * 1024,
  retainedBytes: 8 * 1024 * 1024,
  pending: 4,
  refreshMs: 5000,
  expiryMs: 15000,
});

const encoder = new TextEncoder();
const targetFields = ["store_id", "source_epoch", "session_id", "branch_id"];
const responseFields = [...targetFields, "title", "branch_name", "head", "revision",
  "turns", "context_blocks", "needs_inspection", "retained_bytes", "expires_in_ms"];
const controls = /[\u0000-\u001f\u007f-\u009f]/u;
const emptyFind = () => Object.freeze({ query: "", selected: 0 });

export function checkedViewSequence(previous) {
  if (!Number.isSafeInteger(previous) || previous < 0 || previous >= Number.MAX_SAFE_INTEGER) {
    throw new Error("Read-only view IDs exhausted; reload the browser.");
  }
  return previous + 1;
}

function targetCopy(value) {
  if (!value || Object.keys(value).length !== targetFields.length || targetFields.some(key =>
    typeof value[key] !== "string" || !value[key] || encoder.encode(value[key]).length > 128
    || controls.test(value[key]))) throw new Error("Invalid exact read-only Agent target.");
  return Object.freeze(Object.fromEntries(targetFields.map(key => [key, value[key]])));
}

function sameTarget(left, right) {
  return targetFields.every(key => left[key] === right[key]);
}

function freezeJson(value) {
  const stack = [[value, 0]];
  let objects = 0;
  while (stack.length) {
    const [item, depth] = stack.pop();
    if (!item || typeof item !== "object") continue;
    if (depth > 64 || ++objects > 65536) throw new Error("Read-only transcript structure exceeds its display limit.");
    Object.freeze(item);
    for (const child of Object.values(item)) stack.push([child, depth + 1]);
  }
  return value;
}

function snapshotCopy(reply, target, remote) {
  const fields = remote ? [...responseFields, "omitted_turns"] : responseFields;
  if (!reply || Object.keys(reply).length !== fields.length
    || fields.some(key => !Object.hasOwn(reply, key)) || !sameTarget(reply, target)
    || (remote && (!Number.isSafeInteger(reply.omitted_turns) || reply.omitted_turns < 0))
    || typeof reply.title !== "string" || typeof reply.branch_name !== "string"
    || typeof reply.head !== "string" || encoder.encode(reply.head).length > 128
    || typeof reply.revision !== "string" || !/^(0|[1-9][0-9]{0,19})$/.test(reply.revision)
    || BigInt(reply.revision) > 18446744073709551615n
    || typeof reply.needs_inspection !== "boolean"
    || !Number.isSafeInteger(reply.retained_bytes) || reply.retained_bytes < 0
    || reply.retained_bytes > AGENT_VIEW_LIMITS.snapshotBytes
    || !Number.isSafeInteger(reply.expires_in_ms) || reply.expires_in_ms <= 0
    || reply.expires_in_ms > AGENT_VIEW_LIMITS.expiryMs
    || !Array.isArray(reply.turns) || reply.turns.length > 4096
    || !Array.isArray(reply.context_blocks) || reply.context_blocks.length > 4096
    || reply.turns.some(turn => !turn || typeof turn.prompt !== "string" || typeof turn.answer !== "string")
    || reply.context_blocks.some(block => !block || typeof block.text !== "string"
      || !Number.isSafeInteger(block.before_turn) || block.before_turn < 0
      || block.before_turn > reply.turns.length)) {
    throw new Error("Invalid exact read-only Agent response.");
  }
  // Fixed public field order also makes equivalent envelope key order harmless.
  const encoded = JSON.stringify(Object.fromEntries(fields.map(key => [key, reply[key]])));
  const bytes = encoder.encode(encoded).length;
  if (bytes > AGENT_VIEW_LIMITS.snapshotBytes) {
    throw new Error("Read-only transcript exceeds the 4 MiB display limit.");
  }
  return { snapshot: freezeJson(JSON.parse(encoded)), encoded, bytes };
}

function viewPatch(patch, current) {
  if (!patch || Object.keys(patch).some(key => !["find", "viewport", "selection"].includes(key))) {
    throw new Error("Invalid read-only view state.");
  }
  const next = {};
  if (Object.hasOwn(patch, "find")) {
    const find = { ...current.find, ...patch.find };
    if (!patch.find || Object.keys(patch.find).some(key => !["query", "selected"].includes(key))
      || typeof find.query !== "string" || encoder.encode(find.query).length > 4096
      || !Number.isSafeInteger(find.selected) || find.selected < 0 || find.selected > 4096) {
      throw new Error("Invalid bounded read-only Find state.");
    }
    next.find = Object.freeze(find);
  }
  if (Object.hasOwn(patch, "viewport")) {
    const viewport = { ...current.viewport, ...patch.viewport };
    if (!patch.viewport || Object.keys(patch.viewport).some(key => !["top", "left", "follow"].includes(key))
      || ![viewport.top, viewport.left].every(value => Number.isFinite(value) && value >= 0 && value <= 1e9)
      || typeof viewport.follow !== "boolean") throw new Error("Invalid read-only viewport.");
    next.viewport = Object.freeze(viewport);
  }
  if (Object.hasOwn(patch, "selection")) {
    const selection = patch.selection;
    if (selection !== null && (!selection || Object.keys(selection).length !== 2
      || ![selection.anchor, selection.head].every(value => Number.isSafeInteger(value)
        && value >= 0 && value <= AGENT_VIEW_LIMITS.snapshotBytes))) {
      throw new Error("Invalid bounded read-only selection.");
    }
    next.selection = selection === null ? null : Object.freeze({ anchor: selection.anchor, head: selection.head });
  }
  return next;
}

export function createAgentViews({ read, onChange = () => {}, now = () => performance.now(), wallTime = Date.now }) {
  if (typeof read !== "function" || typeof onChange !== "function" || typeof now !== "function") {
    throw new Error("Read-only views require a reader, clock and change callback.");
  }
  const entries = new Map();
  const outstanding = new Set();
  let sequence = 0;
  let retained = 0;
  let disposed = false;
  let lastTime = 0;

  function clock() {
    const time = now();
    if (!Number.isFinite(time) || time < 0 || time > Number.MAX_SAFE_INTEGER - AGENT_VIEW_LIMITS.expiryMs) {
      throw new Error("Read-only view clock is unavailable.");
    }
    lastTime = Math.max(lastTime, time);
    return lastTime;
  }
  function allocate() {
    try { sequence = checkedViewSequence(sequence); }
    catch (error) { clear(); throw error; }
    return sequence;
  }
  function publish(entry, patch) {
    entry.view = Object.freeze({ ...entry.view, ...patch });
  }
  function cancelPrompts(entry, tokens) {
    const token = entry.prompt;
    entry.prompt = null;
    if (!token) return;
    if (tokens) tokens.push(token);
    else token.control.abort();
  }
  function discard(entry, status, error = "", tokens) {
    retained -= entry.bytes;
    entry.bytes = 0;
    publish(entry, { snapshot: null, prompts: null, remoteTargetId: null, status, error, expiresAt: null,
      ...(entry.view.remote ? { viewport: Object.freeze({ top: 0, left: 0, follow: false }) } : {}),
      find: emptyFind(), selection: null, pending: Boolean(entry.token) });
    cancelPrompts(entry, tokens);
  }
  function invalidate(entry, tokens, status, error = "") {
    if (entry.token) tokens.push(entry.token);
    entry.token = null;
    // A pending async frame still owns this entry even after Map deletion.
    // Drop its protected snapshot/derived state before any abort listener runs.
    discard(entry, status, error, tokens);
  }
  function close(id) {
    const entry = entries.get(id);
    if (!entry) return false;
    const tokens = [];
    invalidate(entry, tokens, "closed");
    entries.delete(id);
    for (const token of tokens) token.control.abort();
    onChange();
    return true;
  }
  function clear() {
    const tokens = [];
    for (const entry of entries.values()) invalidate(entry, tokens, "closed");
    entries.clear();
    retained = 0;
    for (const token of tokens) token.control.abort();
    onChange();
  }
  function expire() {
    const time = clock();
    let changed = false;
    const tokens = [];
    for (const entry of entries.values()) {
      if (entry.view.remote && !entry.view.blocked && (wallTime() * 1000 >= entry.grantExpiry || time >= entry.grantDeadline)) {
        retire(entry, tokens, "Remote Agent grant expired. Obtain a new grant and select it explicitly.");
        changed = true;
      } else if (!entry.view.blocked && entry.admitted && !entry.admitted()) {
        retire(entry, tokens, "Remote Agent admission changed; reopen explicitly.");
        changed = true;
      } else if (entry.token && time >= entry.token.deadline) {
        invalidate(entry, tokens, entry.view.remote ? "stale" : "expired", entry.view.remote
          ? "Remote Agent read timed out. Refresh this exact branch to retry." : "Read-only view expired; refresh to revalidate access.");
        changed = true;
      } else if (entry.view.snapshot && time >= entry.view.expiresAt) {
        discard(entry, entry.token ? "loading" : entry.view.remote ? "stale" : "expired", entry.view.remote
          ? "Remote Agent snapshot is stale. Refresh this exact branch to revalidate." : "Read-only view expired; revalidating access.", tokens);
        changed = true;
      } else if (entry.prompt && time >= entry.prompt.deadline) {
        // An unchanged public refresh cannot renew private filter results.
        publish(entry, { prompts: promptScope(entry.view.id) });
        cancelPrompts(entry, tokens);
        changed = true;
      }
    }
    for (const token of tokens) token.control.abort();
    if (changed) onChange();
    return changed;
  }

  function retire(entry, tokens, message) {
    entry.reader = entry.readPrompts = entry.admitted = null;
    publish(entry, { blocked: true });
    invalidate(entry, tokens, "error", message);
  }
  function denyRemote(entry, error) {
    const route = entry.route;
    const exact = error.source_id === route.source_id && error.scope_id === route.scope_id;
    const source = exact && error.code === "source_changed", scope = exact && error.code === "scope_denied";
    const message = source ? "Remote Agent source changed. Select the target again."
      : scope ? "Remote Agent scope changed. Select a new scope."
      : error.code === "identity_changed" ? "Remote Agent branch identity changed. Select it again."
      : error.code === "grant_expired" ? "Remote Agent grant expired. Obtain a new grant."
      : "Remote Agent access denied. Select a newly authorized view.";
    const tokens = [];
    for (const other of entries.values()) {
      if (other.view.blocked || other.route?.target_id !== route.target_id || other.route.source_id !== route.source_id) continue;
      if (source || (other.route.scope_id === route.scope_id && (scope || sameTarget(entry.view.target, other.view.target)))) {
        retire(other, tokens, message);
      }
    }
    for (const item of tokens) item.control.abort();
  }

  // One opaque reader per displayed window. Only the active form keeps matches.
  function promptScope(id) {
    function current() {
      expire();
      return entries.get(id)?.view.prompts === scope;
    }
    async function search({ filter, search: text }, { signal }) {
      if (!current() || signal.aborted || outstanding.size >= AGENT_VIEW_LIMITS.pending) {
        throw new Error("Remote prompt history unavailable.");
      }
      const entry = entries.get(id);
      cancelPrompts(entry);
      const token = { control: new AbortController(), deadline: entry.view.expiresAt };
      // Keep the result deadline only while this form still owns the query.
      signal.addEventListener("abort", () => {
        if (entry.prompt === token) cancelPrompts(entry);
      }, { once: true, signal: token.control.signal });
      entry.prompt = token;
      outstanding.add(token);
      try {
        const { head, revision } = entry.view.snapshot;
        const turn_ids = entry.view.snapshot.turns.map(turn => turn.id);
        const result = await entry.readPrompts(entry.view.target, {
          head, revision, turn_ids, filter, search: text, signal: token.control.signal,
        });
        if (!current() || entry.prompt !== token) throw new Error("Remote prompt search expired.");
        if (result.matches.some(match => !entry.view.snapshot.turns[match.turn_index].prompt.includes(text))) {
          throw new Error("Invalid remote prompt match.");
        }
        return result;
      } catch (error) {
        if (current() && entry.prompt === token && !signal.aborted) {
          if (error?.status === 401) clear();
          // Denial of the optional permission alone says nothing about Agent read access.
          else if (error?.status === 403 && error.code !== "read_denied") {
            denyRemote(entry, error);
            onChange();
          }
        }
        if (entry.prompt === token) cancelPrompts(entry);
        throw error;
      } finally {
        outstanding.delete(token);
      }
    }
    const scope = Object.freeze({ current, search });
    return scope;
  }

  async function refresh(id) {
    if (disposed) return false;
    expire();
    const entry = entries.get(id);
    if (!entry || entry.view.blocked || entry.token || outstanding.size >= AGENT_VIEW_LIMITS.pending) return false;
    const started = clock();
    const token = { sequence: allocate(), control: new AbortController(),
      deadline: started + AGENT_VIEW_LIMITS.expiryMs };
    entry.token = token;
    outstanding.add(token);
    publish(entry, { pending: true, status: "loading", error: "",
      refreshAt: started + AGENT_VIEW_LIMITS.refreshMs });
    onChange();
    let accepted = false;
    try {
      const reply = await entry.reader(entry.view.target, { signal: token.control.signal });
      if (disposed || entries.get(id) !== entry || entry.token !== token) return false;
      if (entry.view.remote) { expire(); if (entry.token !== token) return false; }
      if (clock() >= token.deadline) {
        discard(entry, "expired", "Read-only reply expired; refresh to revalidate access.");
        return false;
      }
      const data = snapshotCopy(reply, entry.view.target, entry.view.remote);
      const expiresAt = started + data.snapshot.expires_in_ms;
      // Validation/copying is bounded work, but it can still consume the last
      // moments of a grant. Recheck at publication, not only at network return.
      if (entry.view.remote) { expire(); if (entry.token !== token) return false; }
      const time = clock();
      if (time >= expiresAt) {
        discard(entry, "expired", "Read-only reply expired; refresh to revalidate access.");
        return false;
      }
      if (entry.view.snapshot && time >= entry.view.expiresAt) {
        discard(entry, "loading", "Read-only view expired; revalidating access.");
      }
      if (retained - entry.bytes + data.bytes > AGENT_VIEW_LIMITS.retainedBytes) {
        throw new Error("Read-only views exceed the 8 MiB cache limit; close another view and refresh.");
      }
      // A fresh successful read proves current authorization. Head/revision alone
      // never admits data or preserves derived state after denial/expiry.
      const unchanged = entry.view.snapshot && JSON.stringify(entry.view.snapshot) === data.encoded;
      retained += data.bytes - entry.bytes;
      entry.bytes = data.bytes;
      publish(entry, { snapshot: unchanged ? entry.view.snapshot : data.snapshot,
        remoteTargetId: entry.route?.target_id ?? null, status: "ready", error: "", expiresAt,
        ...(unchanged ? {} : { find: Object.freeze({ ...entry.view.find, selected: 0 }), selection: null,
          prompts: entry.readPrompts ? promptScope(id) : null }) });
      if (!unchanged) cancelPrompts(entry);
      accepted = true;
    } catch (error) {
      if (entry.view.remote && error?.status !== 401) expire();
      if (disposed || entries.get(id) !== entry || entry.token !== token) return false;
      if (error?.status === 401) {
        clear();
      } else if (entry.view.remote && error?.status === 403) {
        denyRemote(entry, error);
      } else if (error?.status === 403) {
        const tokens = [];
        for (const other of entries.values()) {
          const sameAuthority = entry.authorityKey === null
            ? other.authorityKey === null
            : other.authorityKey === entry.authorityKey;
          if (sameAuthority && other.view.remote === entry.view.remote && sameTarget(other.view.target, entry.view.target)) {
            invalidate(other, tokens, "error", "Read-only Agent access denied; refresh after permission is restored.");
          }
        }
        for (const token of tokens) token.control.abort();
      } else {
        discard(entry, "error", entry.view.remote && (error?.status >= 500 || error?.name === "AbortError" || error instanceof TypeError)
          ? "Remote Agent read unavailable. Refresh this exact branch to retry." : String(error?.message || "Read-only Agent view unavailable.").slice(0, 1024));
      }
    } finally {
      outstanding.delete(token);
      if (entries.get(id) === entry && entry.token === token) {
        entry.token = null;
        publish(entry, { pending: false });
      }
      onChange();
    }
    return accepted;
  }

  // A catalog action may revisit a tab, not borrow another reader's authority.
  // An explicit open (including docking) still creates an independent view.
  function findInspection(target, route = null, grantExpiry = null) {
    expire();
    for (const entry of entries.values()) {
      const { view } = entry;
      if (view.delegated || view.blocked || view.remote !== Boolean(route) || !sameTarget(view.target, target)) continue;
      if (route && (entry.route.target_id !== route.target_id || entry.route.source_id !== route.source_id
        || entry.route.scope_id !== route.scope_id || entry.grantExpiry !== grantExpiry)) continue;
      return view;
    }
    return null;
  }

  function openWithReader(target, reader, authorityKey, binding = null) {
    if (disposed) throw new Error("Read-only views have been disposed.");
    if (typeof reader !== "function") throw new Error("Read-only Agent view needs a reader.");
    if (authorityKey !== null && (typeof authorityKey !== "string" || !authorityKey
      || encoder.encode(authorityKey).length > 1024 || controls.test(authorityKey))) {
      throw new Error("Invalid read-only Agent authority lifetime.");
    }
    const remote = Boolean(binding);
    const exact = targetCopy(target);
    if (entries.size >= AGENT_VIEW_LIMITS.views) throw new Error("At most 8 read-only Agent views may be open.");
    const id = `agent-view-${allocate()}`;
    const view = Object.freeze({ id, target: exact, delegated: authorityKey !== null && !remote, remote,
      snapshot: null, prompts: null, remoteTargetId: null, status: "idle", error: "",
      blocked: false, pending: false, refreshAt: 0, expiresAt: null, find: emptyFind(),
      viewport: Object.freeze({ top: 0, left: 0, follow: false }), selection: null });
    entries.set(id, { view, bytes: 0, token: null, reader, authorityKey, route: binding?.route, grantExpiry: binding?.grantExpiry,
      admitted: binding?.admitted, readPrompts: binding?.readPrompts, prompt: null,
      grantDeadline: remote ? clock() + Math.max(0, binding.grantExpiry / 1000 - wallTime()) : null });
    onChange();
    return id;
  }

  return Object.freeze({
    open(target) { return openWithReader(target, read, null); },
    openDelegated(target, delegatedRead, authorityKey) {
      return openWithReader(target, delegatedRead, authorityKey);
    },
    openRemote(binding) {
      if (!binding?.route?.target_id || !binding.route.scope_id || binding.route.source_id !== binding.target?.source_epoch
        || !Number.isSafeInteger(binding.grantExpiry)) throw new Error("Remote Agent view requires an exact reader binding.");
      return openWithReader(binding.target, binding.read, null, binding);
    },
    get(id) { expire(); return entries.get(id)?.view || null; },
    list() { expire(); return Object.freeze(Array.from(entries.values(), entry => entry.view)); },
    updateView(id, patch) {
      expire();
      const entry = entries.get(id);
      if (!entry || (entry.view.remote && !entry.view.snapshot)) return false;
      publish(entry, viewPatch(patch, entry.view));
      onChange();
      return true;
    },
    findInspection, refresh, close, clear, expire,
    dispose() { disposed = true; clear(); },
  });
}
