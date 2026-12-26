// Only the owner's path-bound observation can initiate this join. Tool names,
// path arguments and Git status alone never establish that an edit occurred.
export function observedCall(snapshot, event) {
  if (!event || !Number.isSafeInteger(event.turn)) return null;
  const turns = snapshot?.turns?.filter(turn => turn.id === event.turn);
  if (turns?.length !== 1) return null;
  const turn = turns[0];
  const calls = turn.tool_records?.filter(record => record.call?.id === event.call);
  if (calls?.length !== 1) return null;
  const record = calls[0];
  const parent = event.node ? "batch" : event.operation;
  // A successful node can belong to a mixed Batch. Link to the parent
  // without presenting its other nodes or its aggregate result as successes.
  const settled = (record.status === "succeeded" && record.output?.is_error === false)
    || (event.node && record.status === "failed" && record.output?.is_error === true);
  if (!settled || record.call.name !== parent || record.execution_site !== "local" || record.authored_call_v1) return null;
  return { turn, call: record.call };
}

// A single Batch can publish multiple versions of a path under one call.
export const eventKey = event => JSON.stringify([event.turn, event.call, event.node?.job, event.node?.coordinate]);

// Canonical exact edits select all matches in one immutable original. Keep
// independent pairs separate, not concatenated into a fictitious file diff.
export function editFragments(snapshot, event) {
  if (event?.node || event?.operation !== "edit" || !event.before || !event.after || event.before === event.after) return null;
  const edits = observedCall(snapshot, event)?.call.arguments?.edits;
  if (!Array.isArray(edits) || !edits.length || edits.length > 512) return null;
  const pairs = [];
  let size = 0;
  for (const edit of edits) {
    if (!Array.isArray(edit) || !(edit.length === 2 || (edit.length === 3 && typeof edit[2] === "boolean"))
      || typeof edit[0] !== "string" || !edit[0] || typeof edit[1] !== "string") return null;
    const [before, after, all = false] = edit;
    if (before === after) continue;
    size += before.length + after.length;
    if (size > 65536 || pairs.length >= 128) return null;
    pairs.push({ before, after, all });
  }
  return pairs.length ? pairs : null;
}

export function gitFileItems(view, doc) {
  const inventory = view?.inventory;
  if (view?.kind !== "git" || view.blocked || view.unavailable || view.pending || view.error
      || inventory?.mode !== "changes" || view.scope_id !== doc?.target?.scope_id
      || inventory.context !== view.scope_id || !doc.data?.path || doc.data.path.includes("\\")) return [];
  // Escaped/non-UTF8 Git labels contain backslashes, which are never valid
  // Files paths. Only use exact, unescaped labels to locate opaque item IDs.
  return inventory.items.filter(item => item.kind === "change" && item.path === doc.data.path);
}

// Sparse working sets never populate the live directory cache. A listed
// directory is one observation; synthetic parents don't count as touches.
const groups = {
  changed: "Agent changes",
  unverified: "Edited · difference unavailable",
  other: "Other changes",
  touched: "Touched",
};

const timeOfDay = new Intl.DateTimeFormat(undefined, { hour: "2-digit", minute: "2-digit" });

function detail(row, actor) {
  const touch = row.touch;
  const git = Object.entries(row.git || {}).map(([group, code]) =>
    group === "Untracked" ? group : group + " " + code).join(" · ");
  if (!touch) return git;
  const time = timeOfDay.format(touch.at * 1000);
  const verb = { ls: "Listed", read: "Read", edit: "Edited", write: "Wrote" }[touch.operation];
  const operation = touch.node ? verb + " · Batch node " + touch.node.coordinate : verb;
  if (row.status === "other") return ["Mixed or later changes", "Last tool: " + operation, actor, time, git].filter(Boolean).join(" · ");
  return [operation, actor, time, git].filter(Boolean).join(" · ");
}

export function activityRows(activity, { query, view, collapsed }) {
  const result = [];
  if (!activity?.rows) return result;
  const match = query.trim().toLowerCase();
  const folded = new Set(collapsed);
  for (const [status, label] of Object.entries(groups)) {
    const items = activity.rows.filter(row => row.status === status && row.path.toLowerCase().includes(match));
    if (!items.length) continue;
    const start = result.length;
    const tree = new Map();
    for (const item of items) {
      const names = item.path.split("/");
      // Bound synthetic ancestry for unusually deep paths, preserving the
      // full identity even when displayed as a single list row.
      const flat = view === "list" || match || names.length > 24;
      if (flat) names.splice(0, names.length, item.path);
      let level = tree, path = "";
      for (const name of names) {
        path = path ? path + "/" + name : name;
        if (!level.has(path)) level.set(path, { path, name, children: new Map() });
        const node = level.get(path);
        if (path === item.path) node.item = item;
        level = node.children;
      }
    }
    function emit(nodes, depth) {
      for (const { path, name, item, children } of nodes.values()) {
        const directory = children.size > 0 || item?.touch?.operation === "ls";
        const key = status + ":" + path;
        const open = !folded.has(key);
        result.push({
          key, depth: Math.min(depth, 6), open, branch: children.size > 0,
          entry: { name: name || "Workspace root", path, kind: directory ? "directory" : item?.deleted ? "unsupported" : "file" },
          detail: item && detail(item, activity.actor), touch: item?.touch,
        });
        if (open && children.size) emit(children, depth + 1);
      }
    }
    emit(tree, 0);
    result[start].header = label + " · " + items.length;
  }
  return result;
}
