// Exact Agent-only read adapter. Never resolves a remote view through the
// Local /api/agent-view endpoint, even when the Store/branch IDs coincide.
import { AGENT_VIEW_LIMITS } from "./agent-views.js";

const encoder = new TextEncoder();
const id = value => typeof value === "string" && /^[A-Za-z0-9_-]{1,128}$/u.test(value);
const text = value => typeof value === "string" && encoder.encode(value).length <= 4096;
const keys = (value, fields) => value && typeof value === "object"
  && Object.keys(value).length === fields.length && fields.every(key => Object.hasOwn(value, key));
const denied = (message, code = "read_denied", route) => Object.assign(new Error(message), { status: 403, code, ...route });

function remaining(descriptor, now) {
  const ms = Math.floor(descriptor.expires_at / 1000 - now());
  if (descriptor.agents !== true || !id(descriptor.id) || !Number.isSafeInteger(descriptor.expires_at)) {
    throw denied("Remote Agent grant unavailable; reconnect explicitly.");
  }
  if (ms <= 0) throw denied("Remote Agent grant expired. Obtain a new grant.", "grant_expired");
  return Math.min(AGENT_VIEW_LIMITS.expiryMs, ms);
}

function resultFor(envelope, route) {
  if (!envelope || envelope.source_id !== route.source_id || envelope.scope_id !== route.scope_id) {
    throw denied("Remote Agent response changed source or scope; reopen explicitly.",
      envelope?.source_id !== route.source_id ? "source_changed" : "scope_denied", route);
  }
  return envelope.result;
}

export async function discoverRemoteAgents(descriptor, capabilities, execute, { signal, now = Date.now } = {}) {
  const expiry = now() + remaining(descriptor, now);
  const caps = await capabilities(descriptor.id, { signal });
  if (!caps || caps.agents !== true || caps.git_write !== false || caps.terminals !== false
    || !id(caps.source_id) || !id(caps.view_root?.id)) {
    throw denied("Remote Agent capability unavailable.");
  }
  const route = Object.freeze({ target_id: descriptor.id, source_id: caps.source_id, scope_id: caps.view_root.id });
  remaining(descriptor, now);
  if (now() >= expiry) throw new Error("Remote Agent discovery is stale; refresh explicitly.");
  const result = resultFor(await execute(route.target_id, {
    op: "view", source_id: route.source_id, scope_id: route.scope_id, request: { op: "agents" },
  }, { signal }), route);
  remaining(descriptor, now);
  if (now() >= expiry) throw new Error("Remote Agent discovery is stale; refresh explicitly.");
  if (!keys(result, ["kind", "store_id", "targets", "bounded_recent", "read_only"])
    || result.kind !== "agents" || !id(result.store_id) || result.read_only !== true || result.bounded_recent !== true
    || !Array.isArray(result.targets) || result.targets.length > 128) {
    throw new Error("Invalid remote Agent inventory.");
  }
  const unique = new Set();
  const targets = result.targets.map(target => {
    if (!keys(target, ["session_id", "branch_id", "title", "branch_name"])
      || !id(target.session_id) || !id(target.branch_id) || !text(target.title) || !text(target.branch_name)) {
      throw new Error("Invalid remote Agent inventory target.");
    }
    const key = JSON.stringify([target.session_id, target.branch_id]);
    if (unique.has(key)) throw new Error("Duplicate remote Agent target.");
    unique.add(key);
    return Object.freeze({ ...target });
  });
  return Object.freeze({ route, store_id: result.store_id, targets: Object.freeze(targets), grantExpiry: descriptor.expires_at, expiresAt: expiry });
}

export function remoteAgentResource(listing, item) {
  return { store_id: listing.store_id, source_epoch: listing.route.source_id,
    session_id: item.session_id, branch_id: item.branch_id };
}

export function remoteAgentReader(listing, descriptor, item, execute, { admitted = () => true, now = Date.now } = {}) {
  if (!listing.targets.includes(item) || listing.route.target_id !== descriptor.id
    || !id(listing.route.source_id) || !id(listing.route.scope_id)
    || listing.grantExpiry !== descriptor.expires_at || now() >= listing.expiresAt) {
    throw denied("Remote Agent selection expired; refresh explicitly.");
  }
  const route = listing.route;
  const target = Object.freeze(remoteAgentResource(listing, item));
  const grantExpiry = descriptor.expires_at;
  const current = () => descriptor.id === route.target_id && descriptor.expires_at === grantExpiry && admitted();
  const request = async (exact, op, fields, signal) => {
    const expires_in_ms = remaining(descriptor, now);
    if (!current() || Object.keys(target).some(key => exact[key] !== target[key])) throw denied("Exact remote Agent target unavailable.");
    signal?.throwIfAborted();
    const started = now();
    const envelope = await execute(route.target_id, {
      op: "view", source_id: route.source_id, scope_id: route.scope_id,
      request: { op, store_id: target.store_id, session_id: target.session_id, branch_id: target.branch_id, ...fields },
    }, { signal });
    signal?.throwIfAborted();
    remaining(descriptor, now);
    if (!current()) throw denied("Remote Agent admission changed; reopen explicitly.");
    const result = resultFor(envelope, route);
    if (!keys(envelope, ["source_id", "scope_id", "result"])) throw new Error("Invalid remote Agent envelope.");
    if (now() >= started + expires_in_ms) throw new Error("Remote Agent reply is stale; refresh explicitly.");
    if (["store_id", "session_id", "branch_id"].some(key => result?.[key] !== target[key])) {
      throw denied("Remote Agent branch identity changed; select it again.", "identity_changed");
    }
    return { result, expires_in_ms };
  };
  const read = async (exact, { signal } = {}) => {
    const { result, expires_in_ms } = await request(exact, "agent", {}, signal);
    if (!keys(result, ["kind", "store_id", "session_id", "branch_id", "title", "branch_name", "head", "revision",
      "turns", "omitted_turns", "needs_inspection", "read_only"])
      || result.kind !== "agent" || result.read_only !== true
      || !text(result.title) || !text(result.branch_name) || !id(result.head)
      || !Number.isSafeInteger(result.revision) || result.revision < 0
      || !Number.isSafeInteger(result.omitted_turns) || result.omitted_turns < 0
      || typeof result.needs_inspection !== "boolean" || !Array.isArray(result.turns) || result.turns.length > 128
      || result.turns.some(turn => !keys(turn, ["id", "prompt", "answer", "outcome"])
        || !Number.isSafeInteger(turn.id) || turn.id < 0 || typeof turn.prompt !== "string" || typeof turn.answer !== "string"
        || !["completed", "cancelled", "incomplete", "failed"].includes(turn.outcome))) {
      throw new Error("Invalid exact remote Agent transcript.");
    }
    const retained_bytes = encoder.encode(JSON.stringify(result)).length;
    if (retained_bytes > 2 * 1024 * 1024) throw new Error("Remote Agent transcript exceeds the display bound.");
    return { ...target, title: result.title, branch_name: result.branch_name,
      head: result.head, revision: String(result.revision), turns: result.turns,
      omitted_turns: result.omitted_turns, context_blocks: [], needs_inspection: result.needs_inspection,
      retained_bytes, expires_in_ms };
  };
  // Only the owner can authorize this optional read. Send the displayed window,
  // never its contents, a caller identity or a guessed origin.
  const readPrompts = async (exact, { head, revision: expected, turn_ids, filter, search, signal }) => {
    const revision = Number(expected);
    if (!id(head) || !Number.isSafeInteger(revision) || revision < 0 || String(revision) !== expected
      || !Array.isArray(turn_ids) || turn_ids.length > 128 || turn_ids.some(value => !Number.isSafeInteger(value) || value < 0)
      || typeof filter !== "string" || !filter || filter.length > 96 || /\s/u.test(filter)
      || typeof search !== "string" || search.length > 1024) throw new Error("Invalid remote prompt query.");
    let limit = turn_ids.length;
    const { result } = await request(exact, "agent_prompt_history", { head, revision, turn_ids, filter, search }, signal);
    if (!keys(result, ["kind", "store_id", "session_id", "branch_id", "head", "revision", "read_only", "turn_indices"])
      || result.kind !== "agent_prompt_history" || result.read_only !== true || result.head !== head || result.revision !== revision
      || !Array.isArray(result.turn_indices) || result.turn_indices.length > limit) {
      throw new Error("Invalid remote prompt history.");
    }
    const matches = [];
    for (const index of result.turn_indices) {
      if (!Number.isSafeInteger(index) || index < 0 || index >= limit) {
        throw new Error("Invalid remote prompt position.");
      }
      matches.push({ turn_index: index, message_index: 0 });
      limit = index;
    }
    return { matches, more: false };
  };
  return Object.freeze({ target, route, grantExpiry, admitted: current, read, readPrompts });
}
