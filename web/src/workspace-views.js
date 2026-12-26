// Memory-only human views over the existing SurfaceHost. Descriptors request
// retained capabilities; labels and browser paths never create a grant.
export const WORKSPACE_VIEW_LIMITS = Object.freeze({
  containers: 8, documents: 32, pending: 4, freshnessMs: 15000,
  replyBytes: 4 * 1024 * 1024, retainedBytes: 8 * 1024 * 1024,
  navigatorBytes: 64 * 1024, directories: 128,
});
const encoder = new TextEncoder();
const controls = /[\u0000-\u001f\u007f-\u009f]/u;
const bytes = value => encoder.encode(value).length;
const own = (value, key) => Object.hasOwn(value, key);
const defaultNavigator = () => Object.freeze({ query: "", view: "tree", directory: "", expanded: Object.freeze([""]),
  collapsed: Object.freeze([]), filter: "all", mode: "changes", selected: null });

export function normalizeWorkspaceTargets(value) {
  if (!Array.isArray(value)) return Object.freeze([]);
  const targets = value.map(target => {
    if (!target || Object.keys(target).some(key => !["id", "kind", "label", "files", "git", "agents", "expires_at"].includes(key))
      || typeof target.id !== "string" || !/^[A-Za-z0-9_-]{1,128}$/u.test(target.id)
      || target.kind !== "machine" || typeof target.label !== "string" || target.label.length < 1
      || target.label.length > 256 || controls.test(target.label)
      || typeof target.files !== "boolean" || typeof target.git !== "boolean"
      || (target.agents !== undefined && typeof target.agents !== "boolean")
      || !Number.isSafeInteger(target.expires_at) || target.expires_at < 0) {
      throw new Error("Invalid remote Workspace target descriptor.");
    }
    return Object.freeze({ ...target });
  });
  if (new Set(targets.map(target => target.id)).size !== targets.length) {
    throw new Error("Duplicate remote Workspace target descriptor.");
  }
  // Keep same-named machines distinguishable without exposing grant IDs.
  const labels = new Set(["local"]);
  const ambiguous = targets.some(({ label }) => {
    const name = label.trim().toLowerCase();
    if (labels.has(name)) return true;
    labels.add(name);
    return false;
  });
  return Object.freeze(ambiguous ? targets.map((target, i) =>
    Object.freeze({ ...target, label: "#" + (i + 1) + " · " + target.label })) : targets);
}

export function checkedWorkspaceSequence(previous) {
  if (!Number.isSafeInteger(previous) || previous < 0 || previous >= Number.MAX_SAFE_INTEGER) {
    throw new Error("Workspace view IDs exhausted; reload the browser.");
  }
  return previous + 1;
}
function text(value, limit, empty = false) {
  return typeof value === "string" && (empty || value.length > 0) && bytes(value) <= limit && !controls.test(value);
}
function id(value) { return text(value, 128) && /^[A-Za-z0-9_-]{1,128}$/u.test(value); }
function commitId(value) { return typeof value === "string" && /^(?:[0-9a-f]{40}|[0-9a-f]{64})$/u.test(value); }
export function validSnapshotQuery(value) {
  return text(value, 256) && value.trim().length > 0 && !/[\u202a-\u202e\u2066-\u2069]/u.test(value);
}
function commitIdentity(person) {
  return person === null || (text(person?.name, 1024, true) && text(person.email, 1024, true)
    && Number.isSafeInteger(person.timestamp) && person.timestamp >= -62135510400 && person.timestamp <= 253402214399
    && typeof person.offset === "string" && /^[+-](?:[01]\d|2[0-3])[0-5]\d$/u.test(person.offset));
}
function commitDetails(details) {
  return commitIdentity(details?.author) && commitIdentity(details.committer)
    && (details.message === null || (typeof details.message === "string"
      && !details.message.includes("\0") && bytes(details.message) <= 512 * 1024));
}
function commitPair(result, request) {
  if (result.snapshot_id !== request.snapshot_id || result.commit !== request.commit || result.read_only !== true) return false;
  if (request.base) return !own(result, "parent") && !own(result, "merge")
    && result.base?.snapshot_id === request.base.snapshot_id && result.base.commit === request.base.commit;
  return !own(result, "base") && typeof result.merge === "boolean"
    && (result.parent === null ? !result.merge : commitId(result.parent)
      && result.parent.length === result.commit.length && result.parent !== result.commit);
}
function fileVersion(value) {
  return value === null || (typeof value?.executable === "boolean" && typeof value.text === "string"
    && !value.text.includes("\0") && bytes(value.text) <= 1024 * 1024);
}
function gitOrigin(value) {
  if (!value || Object.keys(value).length !== 2 || !own(value, "inventory_id") || !own(value, "item_id")
    || !id(value.inventory_id) || !id(value.item_id)) throw new Error("Invalid Git inventory target.");
  return Object.freeze({ inventory_id: value.inventory_id, item_id: value.item_id });
}
function path(value, empty = false) {
  return text(value, 4096, empty) && !value.includes("\\") && (value === "" || (!value.startsWith("/")
    && value.split("/").every(part => part && part !== "." && part !== "..")));
}
function freeze(value) {
  const pending = [[value, 0]];
  let count = 0;
  while (pending.length) {
    const [item, depth] = pending.pop();
    if (!item || typeof item !== "object") continue;
    if (depth > 64 || ++count > 65536) throw new Error("Workspace response structure exceeds its limit.");
    Object.freeze(item);
    for (const child of Object.values(item)) pending.push([child, depth + 1]);
  }
  return value;
}
function requestCopy(value) {
  if (!value || typeof value !== "object") throw new Error("Invalid workspace request.");
  const allowed = { files: ["path"], file: ["path"], file_search: ["query", "limit"],
    git_list: ["mode"], git_open: ["inventory_id", "item_id"], review: ["review_id"],
    snapshot_head: [], snapshot_branch: ["inventory_id", "item_id"], snapshot_latest: ["snapshot_id"],
    snapshot_commit: ["snapshot_id", "commit"], snapshot_tree: ["snapshot_id", "path"], snapshot_blob: ["snapshot_id", "path"],
    snapshot_commit_blob: ["snapshot_id", "commit", "path"], snapshot_change: ["snapshot_id", "commit", "path", "base"],
    snapshot_file_search: ["snapshot_id", "page", "query"],
    snapshot_commits: ["snapshot_id", "page", "query"], snapshot_history: ["snapshot_id", "path", "page"],
    snapshot_overview: ["snapshot_id", "commit", "page", "base"] }[value.op];
  if (!allowed || Object.keys(value).some(key => key !== "op" && !allowed.includes(key))) throw new Error("Invalid workspace request.");
  const result = { ...value };
  if (["files", "file"].includes(value.op) && !path(value.path, value.op === "files")) throw new Error("Invalid relative workspace path.");
  if (value.op === "file_search") {
    if (!text(value.query, 256) || !value.query.trim()) throw new Error("File search needs a bounded query.");
    result.limit ??= 120;
    if (!Number.isSafeInteger(result.limit) || result.limit < 1 || result.limit > 200) throw new Error("Invalid file search limit.");
  }
  if (value.op === "git_list" && !["changes", "worktrees", "branches"].includes(value.mode)) throw new Error("Invalid Git mode.");
  if ((allowed.includes("snapshot_id") && !id(value.snapshot_id))
    || (allowed.includes("commit") && !commitId(value.commit))
    || (allowed.includes("page") && (!Number.isSafeInteger(value.page) || value.page < 0 || value.page > 0xffffffff))
    || (allowed.includes("snapshot_id") && allowed.includes("path") && !path(value.path, value.op === "snapshot_tree"))) throw new Error("Invalid snapshot target.");
  if ((value.op === "snapshot_file_search" || (value.op === "snapshot_commits" && own(value, "query")))
    && !validSnapshotQuery(value.query)) throw new Error("Invalid snapshot search query.");
  if (own(value, "base")) {
    const base = value.base;
    if (!id(base?.snapshot_id) || !commitId(base.commit) || Object.keys(base).length !== 2
      || base.commit.length !== value.commit.length || base.commit === value.commit) throw new Error("Invalid comparison base.");
    result.base = Object.freeze({ ...base });
  }
  if (["git_open", "snapshot_branch"].includes(value.op) && (!id(value.inventory_id) || !id(value.item_id))) throw new Error("Invalid Git inventory target.");
  if (value.op === "review" && !id(value.review_id)) throw new Error("Invalid immutable review target.");
  return Object.freeze(result);
}
function navigatorCopy(patch, current) {
  const allowed = ["query", "view", "directory", "expanded", "collapsed", "filter", "mode", "selected"];
  if (!patch || Object.keys(patch).some(key => !allowed.includes(key))) throw new Error("Invalid navigator state.");
  const next = { ...current, ...patch };
  if (!text(next.query, 256, true) || !path(next.directory, true) || !["tree", "list"].includes(next.view)
    || !["changes", "worktrees", "branches"].includes(next.mode)
    || !["changed", "touched", "all"].includes(next.filter)
    || (next.selected !== null && !text(next.selected, 8192))
    || [next.expanded, next.collapsed].some(list => !Array.isArray(list) || list.length > 256
      || list.some(item => !text(item, 8192, true)) || new Set(list).size !== list.length)
    || bytes(JSON.stringify(next)) > WORKSPACE_VIEW_LIMITS.navigatorBytes) throw new Error("Navigator state exceeds its limit.");
  return freeze({ ...next, expanded: [...next.expanded], collapsed: [...next.collapsed] });
}
function replyCopy(value, target, request) {
  const encoded = JSON.stringify(value);
  if (typeof encoded !== "string" || bytes(encoded) > WORKSPACE_VIEW_LIMITS.replyBytes) throw new Error("Workspace reply exceeds the 4 MiB display limit.");
  const reply = JSON.parse(encoded);
  if (!reply || Object.keys(reply).length !== 3 || !own(reply, "result")
    || reply.source_id !== target.source_id || reply.scope_id !== target.scope_id) throw new Error("Workspace reply does not match its exact source and scope.");
  const r = reply.result;
  if (!r || typeof r !== "object" || Array.isArray(r)) throw new Error("Invalid workspace result.");
  const entriesValid = () => Array.isArray(r.entries) && r.entries.length <= 4096 && r.entries.every(entry =>
    entry && text(entry.name, 8192) && path(entry.path) && ["directory", "file", "unsupported"].includes(entry.kind));
  let valid = false;
  switch (request.op) {
    case "files": valid = r.context === target.scope_id && r.path === request.path && entriesValid() && typeof r.incomplete === "boolean"; break;
    case "file_search": valid = r.context === target.scope_id && r.query === request.query && entriesValid(); break;
    case "file": valid = r.context === target.scope_id && r.path === request.path && typeof r.text === "string" && r.read_only === true; break;
    case "git_list": valid = r.context === target.scope_id && r.mode === request.mode && id(r.inventory_id)
      && Array.isArray(r.items) && r.items.length <= 4096 && r.items.every(item => item && id(item.id)
        && typeof item.label === "string" && typeof item.key === "string" && ["change", "branch", "worktree"].includes(item.kind)); break;
    case "snapshot_head": case "snapshot_branch": case "snapshot_commit": case "snapshot_latest":
      valid = r.kind === "snapshot" && id(r.snapshot_id) && commitId(r.commit) && commitId(r.tip)
        && r.commit === (request.commit ?? r.tip) && r.commit.length === r.tip.length
        && text(r.reference, 8192) && text(r.root, 8192) && r.read_only === true
        && (r.recent === null || (Array.isArray(r.recent) && r.recent.length <= 40
          && r.recent.every(row => Array.isArray(row) && row.length === 2 && commitId(row[0]) && typeof row[1] === "string")));
      break;
    case "snapshot_commits": case "snapshot_history": {
      const branch = request.op === "snapshot_commits";
      valid = (branch ? r.kind === "commits" && r.query === request.query : r.kind === "history" && r.path === request.path)
        && r.snapshot_id === request.snapshot_id && commitId(r.commit) && r.page === request.page
        && typeof r.more === "boolean" && Array.isArray(r.entries) && r.entries.length <= 40
        && r.entries.every(row => row && commitId(row.commit) && row.commit.length === r.commit.length
          && text(row.subject, 640, true) && typeof row.date === "string" && /^\d{4}-\d{2}-\d{2}$/u.test(row.date)
          && (branch || ["A", "M", "D", "T"].includes(row.status)))
        && (!branch || ((!r.more || r.entries.length === 40)
          && (request.query !== undefined || r.page !== 0 || r.entries[0]?.commit === r.commit)));
      break;
    }
    case "snapshot_overview":
      valid = r.kind === "overview" && commitPair(r, request) && r.page === request.page
        && (request.base ? !own(r, "details") : commitDetails(r.details))
        && Number.isSafeInteger(r.total) && r.total >= 0 && Number.isInteger(r.page_size) && r.page_size > 0 && r.page_size <= 100
        && Array.isArray(r.entries) && r.entries.length === Math.min(r.page_size, Math.max(0, r.total - r.page * r.page_size))
        && r.entries.every(row => row && ["A", "M", "D", "T"].includes(row.status)
          && (r.parent !== null || row.status === "A") && (row.path === null ? text(row.label, 1024) : path(row.path)));
      break;
    case "snapshot_change":
      valid = r.kind === "change" && commitPair(r, request) && r.path === request.path
        && (r.parent !== null || r.before === null)
        && fileVersion(r.before) && fileVersion(r.after)
        && (r.before?.text !== r.after?.text || r.before?.executable !== r.after?.executable);
      break;
    case "snapshot_file_search": {
      const needle = request.query.toLowerCase();
      valid = r.kind === "file_search" && r.snapshot_id === request.snapshot_id && commitId(r.commit)
        && r.query === request.query && r.page === request.page && typeof r.more === "boolean"
        && typeof r.incomplete === "boolean" && Array.isArray(r.paths) && r.paths.length <= 40
        && (!r.more || r.incomplete || r.paths.length === 40)
        && r.paths.every(name => path(name) && !/[\u202a-\u202e\u2066-\u2069]/u.test(name)
          && name.toLowerCase().includes(needle));
      break;
    }
    case "snapshot_tree": case "snapshot_blob": case "snapshot_commit_blob":
      valid = r.snapshot_id === request.snapshot_id && r.path === request.path && commitId(r.commit)
        && (request.op !== "snapshot_tree" ? r.kind === "blob" && r.read_only === true && typeof r.text === "string"
          : r.kind === "tree" && typeof r.incomplete === "boolean" && (r.moved === null || typeof r.moved === "boolean")
            && Array.isArray(r.entries) && r.entries.length <= 1024 && r.entries.every(item => item
              && path(item.path) && text(item.name, 4096) && !item.name.includes("/")
              && item.path === (r.path ? r.path + "/" : "") + item.name && ["directory", "file", "symlink", "submodule"].includes(item.kind)));
      break;
    case "git_open": valid = r.kind === "context" && r.agent_unchanged === true && id(r.context?.id) && text(r.context?.label, 1024); // falls through for reviews
    case "review":
      valid ||= r.kind === "review" && id(r.id) && (request.op !== "review" || r.id === request.review_id)
        && typeof r.path === "string" && typeof r.root === "string" && typeof r.basis === "string"
        && r.read_only === true && typeof r.binary === "boolean" && typeof r.truncated === "boolean"
        && typeof r.same_agent_root === "boolean" && Array.isArray(r.lines) && r.lines.length <= 4096
        && r.lines.every(line => line && typeof line.text === "string" && typeof line.kind === "string");
      break;
  }
  if (!valid) throw new Error("Invalid exact workspace response.");
  return { data: freeze(r), bytes: bytes(encoded) };
}

function folderSuffix(parts, others) {
  let depth = 1;
  for (const other of others) {
    let shared = 0;
    while (shared < parts.length && parts.at(-shared - 1) === other.parts.at(-shared - 1)) shared++;
    depth = Math.max(depth, shared + 1);
  }
  return parts.slice(-depth).join("/");
}

// Join only live, local snapshots to their own catalog. A matching title or
// even matching resource IDs on a different reader cannot supply a folder.
function inspectionFolder(view, source, sessions) {
  const data = view.snapshot;
  if (view.remote || view.delegated || !source || source.store_id !== data.store_id
    || source.source_epoch !== data.source_epoch) return "";
  const session = sessions.find(item => !item.shared && item.id === data.session_id);
  return session?.directory && session.branches.some(branch => branch.id === data.branch_id)
    ? session.directory : "";
}

export function inspectionLabels(views, machineLabel, source, sessions) {
  const entries = [];
  for (const view of views) {
    const data = view.snapshot;
    if (!data) continue;
    const prefix = view.remote || view.delegated ? machineLabel(view) : "View";
    const title = `${prefix}: ${data.title || "Untitled"} · ${data.branch_name}`;
    const folder = inspectionFolder(view, source, sessions);
    entries.push({ id: view.id, title, folder, parts: folder.split(/[/\\]/).filter(Boolean) });
  }

  const labels = new Map();
  for (const entry of entries) {
    const { id, title, folder, parts } = entry;
    const peers = entries.filter(other => other.title === title);
    const copies = peers.filter(other => other.folder === folder);
    const number = copies.length > 1 ? "#" + (copies.indexOf(entry) + 1) : "";
    const short = folderSuffix(parts, peers.filter(other => other.folder !== folder)) || folder;
    const hint = peers.length > 1 ? [number, short].filter(Boolean).join(" · ") : "";
    labels.set(id, { title, hint, detail: [number, folder].filter(Boolean).join(" · ") });
  }
  return labels;
}

// Keep a tab short until its name collides. Never derive a label from a
// retained target after the corresponding read result has been scrubbed.
export function documentLabels(documents, machineLabel) {
  const groups = new Map();
  const labels = new Map();
  for (const doc of documents) {
    if (!doc.data) continue;
    const snapshot = doc.kind === "snapshot";
    const parts = (snapshot ? doc.data.root : doc.data.path).split("/").filter(Boolean);
    const name = snapshot
      ? doc.data.reference.replace(/^refs\/(heads|remotes)\//, "") + " · " + doc.data.commit.slice(0, 9)
      : (doc.kind === "review" ? "Diff: " : "") + (parts.pop() || "file");
    const machine = machineLabel(doc);
    if (!groups.has(name)) groups.set(name, []);
    groups.get(name).push({ id: doc.id, machine, parts, root: doc.data.root, basis: snapshot ? doc.data.commit : doc.data.basis });
  }
  for (const [name, peers] of groups) {
    const mixed = peers.some(peer => peer.machine !== peers[0].machine);
    const counts = new Map();
    for (const peer of peers) {
      const others = peers.filter(other => other !== peer && other.machine === peer.machine);
      const suffix = [mixed ? peer.machine : ""];
      if (others.length) {
        suffix.push(folderSuffix(peer.parts, others) || ".");
        if (others.some(other => other.parts.join("/") === peer.parts.join("/"))) {
          if (others.some(other => other.root !== peer.root)) suffix.push(peer.root);
          if (others.some(other => other.basis !== peer.basis)) suffix.push(peer.basis);
        }
      }
      const label = [name, ...suffix].filter(Boolean).join(" · ");
      labels.set(peer.id, label);
      counts.set(label, (counts.get(label) || 0) + 1);
    }
    peers.forEach(({ id }, i) => {
      if (counts.get(labels.get(id)) > 1) labels.set(id, labels.get(id) + " · " + (i + 1));
    });
  }
  return labels;
}

export function createWorkspaceViews({ request, onChange = () => {}, externalDocumentCount = () => 1,
  now = () => performance.now(), wallTime = Date.now }) {
  if (typeof request !== "function" || typeof onChange !== "function" || typeof externalDocumentCount !== "function") throw new Error("Workspace views need a reader and document count.");
  const containers = new Map(), documents = new Map(), scopes = new Map(), outstanding = new Set();
  let source = null, sequence = 0, retained = 0, disposed = false;
  const emit = (type = "change", scope_id) => onChange(Object.freeze({ type, scope_id }));
  const publish = (entry, patch) => { entry.value = Object.freeze({ ...entry.value, ...patch }); };
  function allocate() {
    try { return sequence = checkedWorkspaceSequence(sequence); }
    catch (error) { clear(); throw error; }
  }
  function ready() { if (disposed || !source) throw new Error("Workspace source unavailable; reconnect explicitly."); }
  function container(id) { const entry = containers.get(id); if (!entry) throw new Error("Workspace container is closed."); return entry; }
  function assertCanOpenDocument() {
    const count = externalDocumentCount();
    if (!Number.isSafeInteger(count) || count < 1 || count > WORKSPACE_VIEW_LIMITS.documents) throw new Error("Invalid external document count.");
    if (documents.size + count >= WORKSPACE_VIEW_LIMITS.documents) throw new Error("At most 32 document tabs may be open, including Agent tabs.");
    return true;
  }
  function snapshotReads(entry) {
    return {
      readingComparison: entry.tokens.has("comparison"),
      readingCommits: entry.tokens.has("commits"),
      readingFileSearch: entry.tokens.has("fileSearch"),
      readingOverview: entry.tokens.has("overview"),
      readingHistory: entry.tokens.has("history"),
    };
  }
  function refreshValue(entry) {
    if (entry.document) {
      const data = entry.cache.get("document")?.data || null;
      const reviewed = Boolean(data && entry.value.reviewed && entry.value.data === data);
      const snapshot = entry.value.kind === "snapshot" ? {
        tree: entry.cache.get("tree")?.data || null,
        fileQuery: data ? entry.value.fileQuery ?? "" : "",
        fileMatches: entry.cache.get("fileSearch")?.data || null,
        blob: entry.cache.get("blob")?.data || null,
        compared: entry.cache.get("comparison")?.data || null,
        ...snapshotReads(entry),
        commitPage: data ? entry.value.commitPage ?? null : null,
        commitQuery: data ? entry.value.commitQuery ?? "" : "",
        commits: entry.cache.get("commits")?.data || null,
        overviewTarget: data ? entry.value.overviewTarget ?? null : null,
        overview: entry.cache.get("overview")?.data || null,
        overviewPath: entry.cache.has("overview") ? entry.value.overviewPath ?? null : null,
        overviewDiff: entry.cache.get("overviewDiff")?.data || null,
        history: entry.cache.get("history")?.data || null,
        fileView: entry.cache.has("blob") ? entry.value.fileView || "source" : null,
        compareCommit: entry.cache.has("blob") ? entry.value.compareCommit : null,
        workingAt: entry.cache.has("comparison") ? entry.value.workingAt : null,
      } : {};
      publish(entry, { data, reviewed, pending: entry.tokens.size > 0, ...snapshot });
    }
    else publish(entry, { listings: Object.freeze(Object.fromEntries([...entry.cache].filter(([key]) => key.startsWith("dir:")).map(([key, value]) => [key.slice(4), value.data]))),
      search: entry.cache.get("search")?.data || null, inventory: entry.cache.get("inventory")?.data || null, pending: entry.tokens.size > 0 });
  }
  function removeCache(entry, slot) {
    const old = entry.cache.get(slot);
    if (old) { retained -= old.bytes; entry.cache.delete(slot); }
  }
  function scrub(entry, error = "", unavailable = false) {
    for (const item of entry.cache.values()) retained -= item.bytes;
    entry.cache.clear();
    publish(entry, { error, unavailable, ...(entry.document ? {} : { navigator: defaultNavigator(), label: unavailable ? "Unavailable scope" : entry.value.label }) });
    refreshValue(entry);
  }
  function cancel(entry, slot) {
    const token = entry.tokens.get(slot);
    if (!token) return null;
    entry.tokens.delete(slot);
    refreshValue(entry);
    return token;
  }
  function cancelAll(entry) { const tokens = [...entry.tokens.values()]; entry.tokens.clear(); refreshValue(entry); return tokens; }
  function clearSource() {
    const tokens = [];
    // Source replacement revokes only ordinary navigator-owned documents.
    // Delegated documents have independent per-grant readers and survive.
    for (const entry of containers.values()) { tokens.push(...cancelAll(entry)); scrub(entry); }
    for (const [documentId, entry] of documents) {
      if (entry.reader) continue;
      tokens.push(...cancelAll(entry)); scrub(entry); documents.delete(documentId);
    }
    source = null; containers.clear(); scopes.clear();
    retained = [...documents.values()].reduce((total, entry) => total
      + [...entry.cache.values()].reduce((sum, item) => sum + item.bytes, 0), 0);
    emit("source-clear");
    for (const token of tokens) token.control.abort();
  }
  function clear() {
    const tokens = [];
    // Full browser authority expiry scrubs every grant, ordinary or delegated.
    for (const entry of [...containers.values(), ...documents.values()]) {
      tokens.push(...cancelAll(entry)); scrub(entry);
    }
    source = null; containers.clear(); documents.clear(); scopes.clear(); retained = 0;
    emit("clear");
    for (const token of tokens) token.control.abort();
  }
  function denyScope(scope_id, error) {
    const tokens = [];
    const scope = scopes.get(scope_id);
    if (scope) scopes.set(scope_id, Object.freeze({ ...scope, unavailable: true }));
    for (const entry of [...containers.values(), ...documents.values()]) {
      if (entry.reader || (entry.document ? entry.value.target.scope_id : entry.value.scope_id) !== scope_id) continue;
      tokens.push(...cancelAll(entry)); scrub(entry, error, true);
      if (!entry.document) publish(entry, { generation: allocate() });
    }
    emit("scope-denied", scope_id);
    for (const token of tokens) token.control.abort();
  }
  // Remote entries keep the admitted target and deadline even when pinned away
  // from the navigator. Neither the timer nor a failure discovers a new source.
  const expired = remote => remote && wallTime() * 1000 >= remote.expires_at;
  function suspend(entry, error, blocked, tokens) {
    tokens.push(...cancelAll(entry));
    scrub(entry, error, true);
    publish(entry, { blocked });
  }
  function notifySuspended(tokens) {
    emit("remote-suspended");
    for (const token of tokens) token.control.abort();
  }
  function expire() {
    const time = now(), tokens = [];
    let changed = false;
    for (const entries of [containers, documents]) for (const entry of entries.values()) {
      if (!entry.remote || entry.value.blocked) continue;
      if (expired(entry.remote)) {
        suspend(entry, "Remote grant expired. Obtain a new grant and select it explicitly.", true, tokens);
      } else if ([...entry.tokens.values()].some(token => time >= token.deadline)) {
        suspend(entry, "Remote read timed out. Refresh this exact view to retry.", false, tokens);
      } else if ([...entry.cache.values()].some(item => time >= item.deadline)) {
        scrub(entry, "Remote snapshot is stale. Refresh this exact view to revalidate.", true);
      } else continue;
      changed = true;
    }
    if (changed) notifySuspended(tokens);
  }
  function remoteFailure(entry, target, error, received) {
    const exact = error?.source_id === target.source_id && error?.scope_id === target.scope_id;
    const changed = exact && error.status === 403 && error.code === "source_changed";
    const scopeChanged = exact && error.status === 403 && error.code === "scope_denied";
    const denied = error?.status === 403;
    const failed = !received && (!error?.status || error.status >= 500);
    const message = changed ? "Remote source changed. Select the target again."
      : scopeChanged ? "Remote scope changed. Select a new scope."
      : denied ? "Remote read denied. Select a newly authorized view."
      : failed ? "Remote read unavailable. Refresh this exact view to retry." : error.message;
    const tokens = [];
    const family = item => item.value.kind === "files" || item.value.kind === "file" ? "files" : "git";
    for (const entries of [containers, documents]) for (const other of entries.values()) {
      if (!other.remote || other.value.blocked || other.remote.id !== entry.remote.id
        || other.remote.source_id !== target.source_id) continue;
      const duplicate = other.document && entry.document && sameResource(other, entry);
      if (other !== entry && !changed && !duplicate && !(exact && (scopeChanged || denied)
        && (other.document ? other.value.target.scope_id : other.value.scope_id) === target.scope_id
        && (scopeChanged || family(other) === family(entry)))) continue;
      suspend(other, message, denied, tokens);
    }
    notifySuspended(tokens);
  }
  function cache(entry, slot, result, deadline) {
    const previous = entry.cache.get(slot);
    if (retained - (previous?.bytes || 0) + result.bytes > WORKSPACE_VIEW_LIMITS.retainedBytes) throw new Error("Workspace snapshots exceed the 8 MiB cache limit; close a view and refresh.");
    if (!entry.document && slot.startsWith("dir:") && !previous
      && [...entry.cache.keys()].filter(key => key.startsWith("dir:")).length >= WORKSPACE_VIEW_LIMITS.directories) throw new Error("Directory cache limit reached; refresh this navigator.");
    const same = previous && JSON.stringify(previous.data) === JSON.stringify(result.data);
    retained += result.bytes - (previous?.bytes || 0);
    entry.cache.set(slot, { bytes: result.bytes, data: same ? previous.data : result.data, deadline });
    const scope_id = entry.document ? entry.value.target.scope_id : entry.value.scope_id;
    const scope = scopes.get(scope_id);
    if (!entry.reader && scope?.unavailable) scopes.set(scope_id, Object.freeze({ ...scope, unavailable: false }));
    publish(entry, { error: "", unavailable: false });
    if (!entry.document) publish(entry, { label: scopes.get(entry.value.scope_id)?.label || entry.value.label });
    refreshValue(entry);
  }
  async function run(entry, slot, raw, { signal, accept, transient = false } = {}) {
    const command = requestCopy(raw);
    if (entry.remote) expire();
    if ((!source && !entry.reader) || disposed || signal?.aborted || entry.value.blocked) return null;
    cancel(entry, slot)?.control.abort();
    if (outstanding.size >= WORKSPACE_VIEW_LIMITS.pending) { publish(entry, { error: "Workspace readers busy; refresh when a pending request finishes." }); emit(); return null; }
    const target = Object.freeze({
      source_id: entry.reader ? entry.value.target.source_id : source.source_id,
      scope_id: entry.document ? entry.value.target.scope_id : entry.value.scope_id,
    });
    const reader = entry.reader || request;
    const authorityKey = entry.authorityKey;
    const token = { sequence: allocate(), control: new AbortController(), deadline: now() + WORKSPACE_VIEW_LIMITS.freshnessMs };
    entry.tokens.set(slot, token); outstanding.add(token);
    const abort = () => { if (entry.tokens.get(slot) === token) { cancel(entry, slot); emit(); } token.control.abort(); };
    signal?.addEventListener("abort", abort, { once: true });
    const current = () => (entry.reader ? entry.authorityKey === authorityKey : source?.source_id === target.source_id)
      && entry.tokens.get(slot) === token && (entry.document ? documents : containers).get(entry.value.id) === entry;
    publish(entry, { pending: true, error: "", ...(entry.value.kind === "snapshot" && snapshotReads(entry)) }); emit();
    let received = false;
    try {
      if (!current()) return null;
      const reply = await reader({ op: "view", ...target, request: command }, { signal: token.control.signal });
      if (!current() || signal?.aborted) return null;
      received = true;
      if (entry.remote && reply && (reply.source_id !== target.source_id || reply.scope_id !== target.scope_id)) {
        throw Object.assign(new Error("Mismatched remote response"), target, { status: 403,
          code: reply.source_id !== target.source_id ? "source_changed" : "scope_denied" });
      }
      const result = replyCopy(reply, target, command);
      if (entry.remote) expire();
      if (!current() || signal?.aborted) return null;
      if (accept) accept(result.data, result.bytes);
      if (!transient) cache(entry, slot, result, token.deadline);
      emit(); return result.data;
    } catch (error) {
      if (!current()) return null;
      const message = String(error?.message || "Workspace read unavailable.").slice(0, 1024);
      if (error?.status === 401) {
        clear();
      } else if (entry.remote) {
        expire();
        if (current()) remoteFailure(entry, target, error, received);
      } else if (entry.reader && (error?.status === 403 || (entry.value.delegated && error?.status === 404))) {
        // Expired tickets are pruned before lookup (404). Scrub only this
        // reader, never another grant or a pin on the same resource.
        removeCache(entry, slot); publish(entry, { error: message, unavailable: true }); refreshValue(entry); emit("independent-denied");
      } else if (error?.status === 403 && error.code === "source_changed"
        && error.source_id === target.source_id && error.scope_id === target.scope_id) clearSource();
      else if (error?.status === 403 && error.code === "scope_denied" && error.source_id === target.source_id && error.scope_id === target.scope_id) denyScope(target.scope_id, message);
      else {
        if (error?.status === 403) removeCache(entry, slot);
        publish(entry, { error: message }); refreshValue(entry); emit();
      }
      return null;
    } finally {
      signal?.removeEventListener("abort", abort); outstanding.delete(token);
      if (entry.tokens.get(slot) === token) { entry.tokens.delete(slot); refreshValue(entry); }
      emit();
    }
  }
  function pinnedMatch(resource, authorityKey) {
    return [...documents.values()].find(other => other.value.pinned && !other.value.blocked
      && other.remote === resource.remote && other.authorityKey === authorityKey && sameResource(resource, other));
  }
  function openDocument(owner, kind, target, origin, pin) {
    ready();
    if (owner.value.blocked || expired(owner.remote)) throw new Error("Select an authorized Workspace view first.");
    const resource = { remote: owner.remote, origin, value: { kind, target } };
    if (pin && (typeof pin.reader !== "function" || !text(pin.authorityKey, 512))) throw new Error("Invalid Workspace pin.");
    // Previews are per navigator. Only exact standalone pins can be shared across views.
    const pinned = pin && pinnedMatch(resource, pin.authorityKey);
    const existing = pinned || [...documents.values()].find(entry => entry.value.containerId === owner.value.id && sameResource(resource, entry));
    if (existing) {
      const doc = existing.value;
      if (pin && !pinned) return pinDocument(doc.id, pin.reader, pin.authorityKey);
      // Explicit reselection retries a missing local file through its original reader.
      if (kind === "file" && !owner.remote && !owner.value.unavailable && doc.error && !doc.data && !doc.pending) {
        void refreshDocument(doc.id);
      }
      return doc.id;
    }
    assertCanOpenDocument();
    const documentId = `workspace-document-${allocate()}`;
    const entry = { document: true, remote: owner.remote, cache: new Map(), tokens: new Map(), origin,
      reader: pin?.reader, authorityKey: pin?.authorityKey,
      value: Object.freeze({ id: documentId, containerId: owner.value.id, remoteTargetId: owner.remote?.id, kind,
        target: Object.freeze(target), delegated: false, pinned: Boolean(pin), authorityKey: pin?.authorityKey ?? null,
        data: null, pending: false, error: "", unavailable: false }) };
    documents.set(documentId, entry); emit(); void refreshDocument(documentId);
    return documentId;
  }
  function openDelegatedDocument(kind, target, reader, authorityKey) {
    if (disposed || !["file", "review"].includes(kind) || typeof reader !== "function"
      || !target || !id(target.source_id) || !id(target.scope_id) || !text(authorityKey, 512)
      || (kind === "file" ? !path(target.path) : !id(target.review_id))) {
      throw new Error("Delegated document requires one exact bounded resource and reader.");
    }
    assertCanOpenDocument();
    const documentId = `workspace-document-${allocate()}`;
    const exact = kind === "file"
      ? { source_id: target.source_id, scope_id: target.scope_id, path: target.path }
      : { source_id: target.source_id, scope_id: target.scope_id, review_id: target.review_id };
    const entry = { document: true, cache: new Map(), tokens: new Map(), origin: null, reader, authorityKey,
      value: Object.freeze({ id: documentId, containerId: null, kind, target: Object.freeze(exact), delegated: true, authorityKey, data: null, pending: false, error: "", unavailable: false }) };
    documents.set(documentId, entry); emit("delegated-open");
    return documentId;
  }
  async function openSnapshot(originId, choice) {
    ready();
    const entry = containers.get(originId) || documents.get(originId);
    const view = entry?.value;
    if (!source.git_snapshots || !view || view.unavailable || view.blocked || entry.reader) throw new Error("Local Git browsing unavailable.");
    let command;
    if (view.kind === "git" && view.navigator.mode === "branches") {
      if (choice === "head") command = { op: "snapshot_head" };
      else {
        const origin = gitOrigin(choice);
        if (view.inventory?.mode !== "branches" || view.inventory.inventory_id !== origin.inventory_id
          || !view.inventory.items.some(item => item.kind === "branch" && item.id === origin.item_id)) throw new Error("Refresh Branches before opening this snapshot.");
        command = { op: "snapshot_branch", ...origin };
      }
    } else if (view.kind === "snapshot" && view.data) {
      const snapshot_id = view.target.snapshot_id;
      command = choice === "latest" ? { op: "snapshot_latest", snapshot_id } : { op: "snapshot_commit", snapshot_id, commit: choice };
    } else throw new Error("Choose a Git branch or open snapshot.");
    assertCanOpenDocument();
    let documentId = null;
    await run(entry, "browse", command, { transient: true, accept(data, bytes) {
      if (view.kind === "git" && (entry.value.navigator.mode !== "branches"
        || (choice !== "head" && view.inventory !== entry.value.inventory))) return;
      if (view.kind === "snapshot" && (data.reference !== view.data.reference
        || (command.op === "snapshot_commit" && data.tip !== view.data.tip))) throw new Error("Snapshot reference changed.");
      assertCanOpenDocument();
      const next = `workspace-document-${allocate()}`;
      const target = Object.freeze({ source_id: source.source_id, scope_id: view.scope_id ?? view.target.scope_id,
        snapshot_id: data.snapshot_id, commit: data.commit });
      const doc = { document: true, cache: new Map(), tokens: new Map(), value: Object.freeze({
        id: next, containerId: null, kind: "snapshot", target, delegated: false, pinned: false,
        canCompareWorking: source.files && target.scope_id === source.view_root.id }) };
      cache(doc, "document", { data, bytes }, now() + WORKSPACE_VIEW_LIMITS.freshnessMs);
      documents.set(next, doc);
      documentId = next;
    } });
    if (!documents.has(documentId)) return null;
    void readSnapshot(documentId, "tree", "");
    return documentId;
  }
  function snapshotEntry(documentId) {
    const entry = documents.get(documentId), doc = entry?.value;
    return source?.git_snapshots && doc?.kind === "snapshot" && doc.data && !doc.unavailable
      && doc.target.source_id === source.source_id ? entry : null;
  }
  function snapshotFileSearch(documentId, query, page = 0) {
    const entry = snapshotEntry(documentId), doc = entry?.value;
    if (!entry || doc.overviewTarget || doc.commitPage !== null) return false;
    const command = query === "" ? null : requestCopy({ op: "snapshot_file_search",
      snapshot_id: doc.target.snapshot_id, query, page });
    cancel(entry, "fileSearch")?.control.abort();
    if (!command || query !== doc.fileQuery) removeCache(entry, "fileSearch");
    publish(entry, { fileQuery: query, error: "" });
    refreshValue(entry);
    if (!command) { emit(); return true; }
    return run(entry, "fileSearch", command, { accept(data) {
      if (data.commit !== doc.target.commit) throw new Error("File search does not match the open commit.");
    } });
  }
  function readSnapshot(documentId, kind, path) {
    const entry = snapshotEntry(documentId), doc = entry?.value;
    if (!entry || !["tree", "blob"].includes(kind)) throw new Error("Snapshot unavailable; reopen it from Git.");
    if (doc.overviewTarget || doc.commitPage !== null) return false;
    const command = requestCopy({ op: "snapshot_" + kind, snapshot_id: doc.target.snapshot_id, path });
    // A file click in the still-visible folder supersedes a pending descent.
    if (kind === "blob") cancel(entry, "tree")?.control.abort();
    if (kind === "blob" || path !== doc.tree?.path) {
      clearComparison(entry);
      removeCache(entry, "history");
      cancel(entry, "blob")?.control.abort();
      removeCache(entry, "blob");
      refreshValue(entry);
    }
    return run(entry, kind, command, { accept(data) {
      if (data.commit !== doc.target.commit) throw new Error("Snapshot commit does not match the open tab.");
    } });
  }
  function clearComparison(entry) {
    cancel(entry, "history")?.control.abort();
    cancel(entry, "comparison")?.control.abort();
    removeCache(entry, "comparison");
  }
  function snapshotPeers(doc) {
    return [...documents.values()].map(entry => entry.value).filter(other =>
      other.kind === "snapshot" && other.data && !other.unavailable && !other.blocked
      && other.target.source_id === doc.target.source_id && other.target.scope_id === doc.target.scope_id
      && other.target.commit !== doc.target.commit);
  }
  function comparisonChoices(documentId, repository = false) {
    const doc = documents.get(documentId)?.value;
    if (doc?.kind !== "snapshot" || !doc.data) return [];
    const choices = new Map(doc.data.recent);
    for (const row of doc.history?.entries || []) if (repository || row.status !== "D") choices.set(row.commit, row.subject);
    choices.delete(doc.target.commit);
    if (doc.data.tip !== doc.target.commit) choices.set(doc.data.tip, "Original tip");
    for (const peer of snapshotPeers(doc)) choices.set(peer.target.commit, "Open · " + peer.data.reference);
    if (doc.fileView === "commit" && doc.compareCommit && !choices.has(doc.compareCommit)) choices.set(doc.compareCommit, "Selected commit");
    if (repository) return [[doc.target.commit, "Pinned · " + doc.data.reference], ...choices];
    return [...choices];
  }
  function snapshotFile(documentId) {
    const entry = snapshotEntry(documentId);
    return entry?.value.blob && !entry.value.overviewTarget && entry.value.commitPage === null ? entry : null;
  }
  function readChange(entry, slot, target, path, status, overview = null) {
    return run(entry, slot, { op: "snapshot_change", ...target, path }, {
      accept(diff) {
        if ((diff.before === null) !== (status === "A") || (diff.after === null) !== (status === "D")
          || (overview && (diff.parent !== overview.parent || diff.merge !== overview.merge))) {
          throw new Error("Change does not match the selected entry.");
        }
      },
    });
  }
  function snapshotCommits(documentId, page = 0, query) {
    const entry = snapshotEntry(documentId), doc = entry?.value;
    if (!entry || doc.overviewTarget || (page !== null && doc.pending && !doc.readingCommits)) return false;
    const commitQuery = page === null ? "" : query === undefined ? doc.commitQuery : query;
    const command = page === null ? null : requestCopy({ op: "snapshot_commits", snapshot_id: doc.target.snapshot_id,
      page, ...(commitQuery === "" ? {} : { query: commitQuery }) });
    cancel(entry, "commits")?.control.abort();
    if (!command || commitQuery !== doc.commitQuery) removeCache(entry, "commits");
    publish(entry, { commitPage: page, commitQuery, error: "" });
    refreshValue(entry);
    if (!command) { emit(); return true; }
    return run(entry, "commits", command, { accept(data) {
      if (data.commit !== doc.target.commit) throw new Error("Branch history does not match the open commit.");
    } });
  }
  // Resolve handles once. Paging and opening a file must not retarget either
  // side if another tab opens or closes while the overview is visible.
  function compareRevisions(documentId, from, to) {
    const entry = snapshotEntry(documentId), doc = entry?.value;
    if (!entry || doc.pending || doc.overviewTarget || from === to
      || ![from, to].every(value => commitId(value) && value.length === doc.target.commit.length)) return false;
    // Both selections from this branch belong to its retained handle,
    // even if one of those commits is also open in a different tab.
    const peers = doc.commitPage === null ? snapshotPeers(doc) : [];
    const revision = commit => ({ commit,
      snapshot_id: peers.find(peer => peer.target.commit === commit)?.target.snapshot_id ?? doc.target.snapshot_id });
    return loadOverview(entry, freeze({ ...revision(to), base: revision(from) }), 0);
  }
  function snapshotOverview(documentId, commit, page = 0) {
    const entry = snapshotEntry(documentId), doc = entry?.value;
    if (!entry) return false;
    if (commit === null) return loadOverview(entry, null, 0);
    if (doc.overviewTarget) {
      if (doc.overviewTarget.base || doc.overviewTarget.commit !== commit) return false;
      return snapshotOverviewPage(documentId, page);
    }
    const history = doc.commitPage === null ? doc.history : doc.commits;
    if (doc.pending || (commit !== doc.target.commit && !history?.entries.some(row => row.commit === commit))) return false;
    return loadOverview(entry, Object.freeze({ snapshot_id: doc.target.snapshot_id, commit }), page);
  }
  function snapshotOverviewPage(documentId, page) {
    const entry = snapshotEntry(documentId), target = entry?.value.overviewTarget;
    if (!target || entry.value.readingOverview) return false;
    return loadOverview(entry, target, page);
  }
  function loadOverview(entry, target, page) {
    if (!target) cancel(entry, "browse")?.control.abort();
    cancel(entry, "overview")?.control.abort();
    cancel(entry, "overviewDiff")?.control.abort();
    removeCache(entry, "overviewDiff");
    if (target !== entry.value.overviewTarget) removeCache(entry, "overview");
    publish(entry, { overviewTarget: target, overviewPath: null, error: "" });
    refreshValue(entry);
    if (!target) { emit(); return true; }
    return run(entry, "overview", { op: "snapshot_overview", ...target, page });
  }
  function snapshotOverviewFile(documentId, path) {
    const entry = snapshotEntry(documentId), overview = entry?.value.overview;
    if (!overview || entry.value.readingOverview) return false;
    const row = overview.entries.find(item => item.path === path);
    if (path !== null && !row) return false;
    cancel(entry, "overviewDiff")?.control.abort();
    removeCache(entry, "overviewDiff");
    publish(entry, { overviewPath: path, error: "" });
    refreshValue(entry);
    if (path === null) { emit(); return true; }
    return readChange(entry, "overviewDiff", entry.value.overviewTarget, path, row.status, overview);
  }
  function selectFileView(entry, fileView, compareCommit = null) {
    clearComparison(entry);
    publish(entry, { fileView, compareCommit, error: "", workingAt: null });
    refreshValue(entry);
  }
  function snapshotHistory(documentId, page = null) {
    const entry = snapshotFile(documentId);
    if (!entry) return false;
    const { target, blob, history } = entry.value;
    selectFileView(entry, "history");
    if (history && page === null) { emit(); return true; }
    return run(entry, "history", { op: "snapshot_history", snapshot_id: target.snapshot_id,
      path: blob.path, page: page ?? 0 }, { accept(data) {
      if (data.commit !== target.commit) throw new Error("History does not match the open commit.");
    } });
  }
  function compareSnapshot(documentId, mode = "working", commit = null) {
    const entry = snapshotFile(documentId);
    if (!entry || !["source", "working", "commit", "change"].includes(mode)) return false;
    const doc = entry.value;
    if (mode === "change") {
      const row = doc.history?.entries.find(row => row.commit === commit);
      if (!row || doc.readingHistory) return false;
      selectFileView(entry, mode, commit);
      return readChange(entry, "comparison", { snapshot_id: doc.target.snapshot_id, commit }, doc.blob.path, row.status);
    }
    if (mode === "working" && !doc.canCompareWorking) return false;
    if (commit !== null && (mode !== "commit" || !commitId(commit)
      || commit.length !== doc.target.commit.length || commit === doc.target.commit)) return false;
    selectFileView(entry, mode, commit);
    if (mode === "source" || (mode === "commit" && !commit)) { emit(); return true; }

    // Only the displayed blob supplies the path. Another open pin can be
    // on a different branch, but never a different checkout or reader.
    const path = doc.blob.path;
    if (mode === "commit") {
      const peer = snapshotPeers(doc).find(other => other.target.commit === commit);
      const command = peer ? { op: "snapshot_blob", snapshot_id: peer.target.snapshot_id, path }
        : { op: "snapshot_commit_blob", snapshot_id: doc.target.snapshot_id, commit, path };
      return run(entry, "comparison", command, { accept(file) {
        if (file.commit !== commit) throw new Error("Comparison does not match the selected commit.");
      } });
    }
    return run(entry, "comparison", { op: "file", path }, { accept(file) {
      if (file.text.includes("\0")) throw new Error("Binary working copy cannot be compared as text.");
      publish(entry, { workingAt: wallTime() });
    } });
  }
  async function refreshDocument(documentId) {
    const entry = documents.get(documentId);
    if (!entry || entry.value.kind === "snapshot" || (!source && !entry.reader)) return false;
    const target = entry.value.target;
    const command = entry.value.kind === "file" ? { op: "file", path: target.path }
      : target.review_id ? { op: "review", review_id: target.review_id } : { op: "git_open", ...entry.origin };
    return Boolean(await run(entry, "document", command, { accept(data) {
      if (entry.value.kind === "review") {
        if (data.kind !== "review") throw new Error("Expected an immutable review, not another scope.");
        publish(entry, { target: Object.freeze({ source_id: target.source_id, scope_id: target.scope_id, review_id: data.id }) });
      }
    } }));
  }
  function closeDocument(documentId) {
    const entry = documents.get(documentId); if (!entry) return false;
    const tokens = cancelAll(entry); scrub(entry); documents.delete(documentId);
    emit(); for (const token of tokens) token.control.abort(); return true;
  }
  function sameResource(a, b) {
    if (a.value.kind !== b.value.kind || a.value.target.source_id !== b.value.target.source_id
      || a.value.target.scope_id !== b.value.target.scope_id) return false;
    if (a.value.kind === "file") return a.value.target.path === b.value.target.path;
    // Pending Git reviews have an immutable inventory/item origin; completed
    // reviews additionally know the exact immutable review ID.
    const target = a.value.target, other = b.value.target;
    return (id(target.review_id) && target.review_id === other.review_id)
      || (a.origin && b.origin && a.origin.inventory_id === b.origin.inventory_id
        && a.origin.item_id === b.origin.item_id);
  }
  function pinDocument(documentId, reader, authorityKey) {
    ready();
    const entry = documents.get(documentId);
    if (!entry || entry.value.kind === "snapshot" || entry.value.delegated || entry.reader || typeof reader !== "function"
      || !text(authorityKey, 512) || entry.value.target.source_id !== source.source_id
      || !scopes.has(entry.value.target.scope_id)) {
      throw new Error("Pinned document requires the exact current Workspace source and reader.");
    }
    const pinned = pinnedMatch(entry, authorityKey);
    if (pinned) return pinned.value.id;
    const tokens = cancelAll(entry);
    entry.reader = reader;
    entry.authorityKey = authorityKey;
    publish(entry, { pinned: true, authorityKey });
    refreshValue(entry);
    emit("pin-document");
    for (const token of tokens) token.control.abort();
    if (!entry.value.data) void refreshDocument(documentId);
    return documentId;
  }
  function unpinDocument(documentId) {
    ready();
    const entry = documents.get(documentId);
    if (!entry || entry.value.delegated || !entry.value.pinned || !entry.reader
      || entry.value.blocked || entry.remote?.id !== source.remote?.id || entry.value.target.source_id !== source.source_id
      || !entry.value.containerId || !containers.has(entry.value.containerId)
      || !scopes.has(entry.value.target.scope_id)) {
      return false;
    }
    const tokens = cancelAll(entry);
    entry.reader = null;
    entry.authorityKey = null;
    publish(entry, { pinned: false, authorityKey: null });
    refreshValue(entry);
    emit("unpin-document");
    for (const token of tokens) token.control.abort();
    if (!entry.value.data) void refreshDocument(documentId);
    return true;
  }
  function moveDocument(documentId, destinationId) {
    ready();
    const document = documents.get(documentId);
    if (!document) throw new Error("Document is no longer open.");
    if (document.value.kind === "snapshot") throw new Error("A snapshot stays in its own tab.");
    if (document.reader) throw new Error("An independently pinned/delegated document cannot move into a follower Workspace scope.");
    const destination = container(destinationId);
    const kind = document.value.kind === "file" ? "files" : "git";
    if (destination.value.kind !== kind || destination.value.unavailable || document.value.unavailable) {
      throw new Error("Destination must be an available matching view.");
    }
    if (document.value.target.source_id !== source.source_id || !scopes.has(document.value.target.scope_id)) {
      throw new Error("Document source is no longer available.");
    }
    if (document.value.containerId === destinationId) return false;
    if ([...documents.values()].some(other => other !== document && other.value.containerId === destinationId
      && sameResource(document, other))) throw new Error("That document is already open in the destination view.");
    // Retain the very same entry, immutable source/scope/Review target, pending
    // requests and cached read snapshot. No new fetch, grant or Agent binding.
    publish(document, { containerId: destinationId });
    emit("move-document");
    return true;
  }
  function closeContainer(containerId) {
    const entry = containers.get(containerId); if (!entry) return false;
    const owned = [...documents.values()].filter(document =>
      document.value.containerId === containerId && !document.reader);
    const tokens = [];
    for (const item of [entry, ...owned]) { tokens.push(...cancelAll(item)); scrub(item); }
    containers.delete(containerId);
    for (const document of owned) documents.delete(document.value.id);
    emit("close-container"); for (const token of tokens) token.control.abort(); return true;
  }
  function patchNavigator(containerId, patch) {
    const entry = container(containerId), next = navigatorCopy(patch, entry.value.navigator);
    const tokens = [];
    if (next.query !== entry.value.navigator.query || next.filter !== entry.value.navigator.filter) { const token = cancel(entry, "search"); if (token) tokens.push(token); removeCache(entry, "search"); }
    if (next.mode !== entry.value.navigator.mode) { const token = cancel(entry, "inventory"); if (token) tokens.push(token); removeCache(entry, "inventory"); }
    publish(entry, { navigator: next }); refreshValue(entry);
    emit(); for (const token of tokens) token.control.abort(); return true;
  }
  // A path alone cannot identify a checkout, a remote grant, or a Git revision.
  function revealTarget(documentId) {
    const entry = documents.get(documentId);
    if (entry?.remote) expire();
    const doc = entry?.value;
    if (!doc?.data || doc.kind === "snapshot" || doc.pending || doc.unavailable || doc.delegated
      || doc.target.source_id !== source?.source_id || entry.remote?.id !== source.remote?.id) return null;
    const kind = doc.kind === "file" ? "files" : "git";
    const matches = [...containers.values()].filter(({ value }) => value.kind === kind && !value.unavailable
      && value.scope_id === doc.target.scope_id && (kind === "files"
        || (entry.origin && value.inventory?.inventory_id === entry.origin.inventory_id)));
    const owner = matches.find(({ value }) => value.id === doc.containerId) || (matches.length === 1 && matches[0]);
    if (!owner) return null;
    const view = owner.value;
    const item = kind === "git" && view.inventory.items.find(item => item.id === entry.origin.item_id);
    if (kind === "git" && !item) return null;
    const selected = item ? item.id : doc.target.path;
    return { doc, view, item, selected };
  }

  async function revealDocument(documentId, stillCurrent = () => true) {
    const target = revealTarget(documentId);
    if (!target) return false;
    const { doc, view, item, selected } = target;
    const ancestors = [];
    const path = item ? item.path || item.label : selected;
    for (let i = path.indexOf("/"); i !== -1; i = path.indexOf("/", i + 1)) ancestors.push(path.slice(0, i));
    const patch = { query: "", selected };
    if (item) {
      const group = item.group || "Other";
      const keys = new Set([group, ...ancestors.map(path => "dir:" + group + ":" + path)]);
      patch.collapsed = view.navigator.collapsed.filter(key => !keys.has(key));
    } else {
      const parent = ancestors.at(-1) || "";
      if (!view.listings[parent] && !await loadNavigator(view.id, { op: "files", path: parent })) return false;
      const live = revealTarget(documentId);
      if (live?.doc !== doc || live.view.id !== view.id || live.view.generation !== view.generation
        || live.view.navigator !== view.navigator || !stillCurrent()) return false;
      const { listings } = live.view;
      if (!listings[parent]?.entries.some(entry => entry.kind === "file" && entry.path === path)) return false;
      patch.filter = "all";
      patch.directory = parent;
      const expanded = new Set([...view.navigator.expanded, ...ancestors]);
      // A search hit may be deep in an otherwise unloaded tree. Don't crawl it.
      if (expanded.size > 256 || ancestors.some((dir, i) => !listings[ancestors[i - 1] || ""]?.entries
        .some(entry => entry.kind === "directory" && entry.path === dir))) patch.view = "list";
      else patch.expanded = [...expanded];
    }
    patchNavigator(view.id, patch);
    return true;
  }
  function loadNavigator(containerId, raw) {
    const entry = container(containerId), command = requestCopy(raw);
    if (!(entry.value.kind === "files" ? ["files", "file_search"] : ["git_list"]).includes(command.op)) throw new Error("Request does not belong to this navigator.");
    const slot = command.op === "files" ? `dir:${command.path}` : command.op === "file_search" ? "search" : "inventory";
    return run(entry, slot, command).then(Boolean);
  }
  return Object.freeze({
    setSource(value, descriptor = null) {
      if (value === null) { clearSource(); return true; }
      if (disposed || !value || !id(value.source_id) || !id(value.view_root?.id) || !text(value.view_root?.label, 1024)) throw new Error("Invalid workspace source capability.");
      if (descriptor && (!id(descriptor.id) || !Number.isSafeInteger(descriptor.expires_at) || expired(descriptor))) throw new Error("Remote grant unavailable or expired. Select an authorized target.");
      const git_snapshots = !descriptor && value.git_snapshots === true;
      const files = value.files === true;
      if (source?.git_snapshots === git_snapshots && source.files === files && source.source_id === value.source_id && source.view_root.id === value.view_root.id && source.remote?.id === descriptor?.id
        && ![...containers.values()].some(entry => entry.value.blocked)) return false;
      const remote = descriptor && Object.freeze({ id: descriptor.id, source_id: value.source_id, expires_at: descriptor.expires_at });
      clearSource(); source = freeze({ source_id: value.source_id, files, git_snapshots, remote, view_root: { id: value.view_root.id, label: value.view_root.label } });
      scopes.set(source.view_root.id, source.view_root); emit("source"); return true;
    },
    openContainer(kind, scope_id = source?.view_root.id) {
      ready();
      if (!["files", "git"].includes(kind) || !scopes.has(scope_id) || (kind === "files" && scope_id !== source.view_root.id)) throw new Error("Scope is not an authorized navigator binding.");
      if (expired(source.remote) || scopes.get(scope_id).unavailable || [...containers.values()].some(entry => entry.value.kind === kind && entry.value.scope_id === scope_id && entry.value.blocked)) throw new Error("Workspace scope unavailable; refresh an existing view explicitly.");
      if (containers.size >= WORKSPACE_VIEW_LIMITS.containers) throw new Error("At most 8 Files/Git containers may be open.");
      const generation = allocate(), containerId = `workspace-container-${generation}`;
      const navigator = kind === "git"
        ? Object.freeze({ ...defaultNavigator(), view: "list" })
        : defaultNavigator();
      containers.set(containerId, { document: false, remote: source.remote, tokens: new Map(), cache: new Map(), value: Object.freeze({ id: containerId,
        kind, scope_id, label: scopes.get(scope_id).label, generation, navigator, listings: Object.freeze({}), search: null, inventory: null, pending: false, error: "", unavailable: false }) });
      emit(); return containerId;
    },
    expire,
    revalidateTargets(targets) {
      expire();
      const tokens = [];
      let changed = false;
      for (const entries of [containers, documents]) for (const entry of entries.values()) {
        if (entry.remote && !entry.value.blocked && !targets.some(target => target.id === entry.remote.id)) {
          suspend(entry, "Remote target is no longer admitted. Select a newly authorized view.", true, tokens);
          changed = true;
        }
      }
      if (changed) notifySuspended(tokens);
    },
    listContainers: () => Object.freeze([...containers.values()].map(entry => entry.value)),
    getContainer: containerId => containers.get(containerId)?.value || null,
    listDocuments: () => Object.freeze([...documents.values()].map(entry => entry.value)),
    getDocument(documentId) { if (documents.get(documentId)?.remote) expire(); return documents.get(documentId)?.value || null; },
    toggleReviewed(documentId, snapshot) {
      const entry = documents.get(documentId);
      if (entry?.remote) expire();
      if (!entry || !snapshot || entry.value.kind !== "review" || entry.value.data !== snapshot
        || entry.value.target.review_id !== snapshot.id || entry.value.unavailable || entry.value.blocked) return false;
      publish(entry, { reviewed: !entry.value.reviewed });
      emit();
      return true;
    },
    // Only the owner's exact launch scope can be a first-message destination.
    // A historical review can share both the path and the checkout with a change.
    canStartHere(local, containerId, documentId) {
      if (!source || source.remote || source.source_id !== local?.source_id
        || source.view_root.id !== local.draft_scope || scopes.get(local.draft_scope)?.unavailable) return false;
      if (containerId) {
        const view = containers.get(containerId)?.value;
        if (!view || view.blocked || view.unavailable || view.scope_id !== local.draft_scope) return false;
        if (view.kind === "git" && (view.navigator.mode !== "changes" || view.inventory?.mode !== "changes")) return false;
        if (!documentId) return view.kind === "git" || !view.navigator.directory;
      }
      const doc = documents.get(documentId)?.value;
      if (!doc?.data || doc.delegated || doc.remoteTargetId || doc.pending || doc.blocked || doc.unavailable
        || doc.target.source_id !== local.source_id || doc.target.scope_id !== local.draft_scope) return false;
      return doc.kind === "file" || (doc.kind === "review" && doc.data.same_agent_root && revealTarget(documentId)?.item?.kind === "change");
    },
    patchNavigator, revealTarget, revealDocument, openSnapshot, readSnapshot, snapshotFileSearch, snapshotOverview, snapshotOverviewPage,
    snapshotOverviewFile, compareRevisions, snapshotCommits, snapshotHistory, compareSnapshot, comparisonChoices,
    loadNavigator,
    async refreshNavigator(containerId) {
      const entry = container(containerId), navigator = entry.value.navigator;
      if (entry.value.blocked) return false;
      const tokens = cancelAll(entry); scrub(entry); publish(entry, { generation: allocate() });
      const generation = entry.value.generation;
      publish(entry, { navigator }); emit("refresh");
      for (const token of tokens) token.control.abort();
      if (entry.value.kind === "git") return loadNavigator(containerId, { op: "git_list", mode: navigator.mode });
      const listed = await loadNavigator(containerId, { op: "files", path: "" });
      if (containers.get(containerId) !== entry || entry.value.generation !== generation
        || entry.value.navigator.query !== navigator.query) return false;
      const searched = navigator.filter !== "all" || !navigator.query.trim() || await loadNavigator(containerId, { op: "file_search", query: navigator.query.trim(), limit: 120 });
      return listed && searched;
    },
    async searchFiles(containerId, query, limit = 120, { signal } = {}) {
      const entry = container(containerId);
      if (entry.value.kind !== "files") throw new Error("File search requires a Files container.");
      return run(entry, "palette", { op: "file_search", query, limit }, { signal, transient: true });
    },
    openFile(containerId, relativePath, pin) {
      const entry = container(containerId); ready();
      if (entry.value.kind !== "files" || !path(relativePath)) throw new Error("File needs an exact Files scope and relative path.");
      return openDocument(entry, "file", { source_id: source.source_id, scope_id: entry.value.scope_id, path: relativePath }, null, pin);
    },
    openReview(containerId, origin, pin) {
      const entry = container(containerId); ready(); origin = gitOrigin(origin);
      if (entry.value.kind !== "git") throw new Error("Review needs a Git navigator.");
      return openDocument(entry, "review", { source_id: source.source_id, scope_id: entry.value.scope_id, ...origin }, origin, pin);
    },
    openRetainedReview(containerId, raw) {
      // The handoff registry has already revalidated this exact immutable
      // source/scope/Review ID. This method does NOT install a new Git scope
      // or worktree grant in the navigator, nor reopen a stale inventory.
      const entry = container(containerId); ready();
      if (entry.value.kind !== "git" || !raw || Object.keys(raw).length !== 3
        || raw.source_id !== source.source_id || !id(raw.scope_id)
        || !id(raw.review_id)) throw new Error("Retained Review requires a verified exact source and scope.");
      return openDocument(entry, "review", {
        source_id: raw.source_id, scope_id: raw.scope_id, review_id: raw.review_id,
      });
    },
    async selectWorktree(containerId, origin) {
      const entry = container(containerId); origin = gitOrigin(origin);
      if (entry.value.kind !== "git") throw new Error("Worktree selection needs a Git navigator.");
      const tokens = cancelAll(entry); for (const token of tokens) token.control.abort();
      const result = await run(entry, "worktree", { op: "git_open", ...origin }, { transient: true, accept(data) {
        if (data.kind !== "context") throw new Error("Expected an authorized worktree scope.");
        if (!scopes.has(data.context.id) && scopes.size >= 16) throw new Error("Retained worktree scope limit reached; reconnect explicitly.");
        scopes.set(data.context.id, data.context); scrub(entry);
        publish(entry, { scope_id: data.context.id, label: data.context.label, navigator: defaultNavigator(), generation: allocate(), unavailable: false });
      } });
      return Boolean(result);
    },
    assertCanOpenDocument, openDelegatedDocument, pinDocument, unpinDocument,
    refreshDocument, closeDocument, moveDocument, closeContainer, clearSource, clear,
    dispose() { disposed = true; clear(); },
  });
}
