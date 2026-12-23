// Session names and branch names are labels, never identities.
export function branchKey(source, session, branch) {
  return JSON.stringify([source?.store_id, source?.source_epoch, Boolean(session.shared), session.id, branch.id]);
}

// Each word must match the same branch or its parent, never a sibling fork.
function searchWords(query) {
  return query.trim().toLowerCase().split(/\s+/u).filter(Boolean);
}

// A remote listing covers one authorized recent page, not a local Session
// graph. A missing or expired source is not an empty page.
export function machineBranches(listing, target, query, now) {
  if (!target?.agents || !listing || listing.route.target_id !== target.id
      || target.expires_at <= now * 1000 || listing.expiresAt <= now) return null;
  const words = searchWords(query);
  const label = target.label.toLowerCase();
  return listing.targets.filter(item => {
    const title = (item.title || "Untitled").toLowerCase();
    const branch = item.branch_name.toLowerCase();
    return words.every(word => title.includes(word) || branch.includes(word) || label.includes(word));
  });
}

export function matchingViewIds(views, query, machine, inspections) {
  const words = searchWords(query);
  return views.filter(view => {
    if (!view?.snapshot) return false;
    if (!words.length) return true;
    const labels = [view.snapshot.title || "Untitled", view.snapshot.branch_name, machine(view),
      inspections?.get(view.id)?.detail || ""].map(s => s.toLowerCase());
    return words.every(word => labels.some(label => label.includes(word)));
  }).map(view => view.id);
}

export function automationQuery(query) {
  return /^#automation(?:\s|$)/iu.test(query.trimStart());
}

export function matchingSessions(sessions, query, scope = "sessions") {
  const tagged = automationQuery(query);
  const automated = tagged || scope === "history";
  const words = searchWords(query);
  if (tagged) words.shift();
  const rows = [];
  for (const session of sessions) {
    if ((scope !== "watch" || tagged) && Boolean(session.automation) !== automated) continue;
    if (!words.length) { rows.push(session); continue; }
    const title = (session.title || "Untitled").toLowerCase();
    const folder = (session.directory || "").toLowerCase();
    const remaining = words.filter(word => !title.includes(word) && !folder.includes(word));
    if (!remaining.length) rows.push(session);
    else {
      const branches = session.branches.filter(branch => {
        const name = branch.name.toLowerCase();
        return remaining.every(word => name.includes(word));
      });
      if (branches.length) rows.push({ ...session, branches });
    }
  }
  return rows;
}

// Parent IDs only. Missing parents stay at the root and malformed cycles
// cannot duplicate an entry or hide it from the library.
function outline(items, parentId) {
  const byId = new Map(items.map(item => [item.id, item]));
  const children = new Map();
  for (const item of items) {
    const parent = parentId(item);
    if (!byId.has(parent) || parent === item.id) continue;
    if (!children.has(parent)) children.set(parent, []);
    children.get(parent).push(item);
  }
  const rows = [], seen = new Set();
  function visit(item, ancestors) {
    if (seen.has(item.id)) return;
    seen.add(item.id);
    const family = children.get(item.id) || [];
    rows.push({ ...item, ancestors, childCount: family.length });
    if (family.length) {
      const path = [...ancestors, item.id];
      for (const child of family) visit(child, path);
    }
  }
  for (const item of items) if (!byId.has(parentId(item))) visit(item, []);
  for (const item of items) if (!seen.has(item.id)) visit(item, []);
  return rows;
}

export function sessionTree(sessions, query) {
  const matches = matchingSessions(sessions, query);
  return outline(matches, session => session.shared ? null : session.parent?.session_id);
}

export function forkTree(session) {
  return outline(session.branches, branch => session.fork_parents?.[branch.id]);
}

// Delegation attaches a child session to one specific parent branch. Follow
// only that branch at each ancestor; unrelated forks are not siblings.
export function sessionFamily(sessions, saved) {
  if (!saved) return [];
  const visible = new Map(sessions.filter(s => !s.shared).map(s => [s.id, s]));
  const current = visible.get(saved.session_id);
  if (!current?.branches.some(b => b.id === saved.branch_id)) return [];

  const children = new Map();
  for (const child of visible.values()) {
    if (!child.parent) continue;
    const parent = child.parent.session_id;
    if (!children.has(parent)) children.set(parent, []);
    children.get(parent).push(child);
  }
  const route = new Map([[current.id, saved.branch_id]]);
  let root = current;
  while (root.parent) {
    const parent = visible.get(root.parent.session_id);
    if (!parent?.branches.some(b => b.id === root.parent.branch_id)) break;
    if (route.has(parent.id)) return [];
    route.set(parent.id, root.parent.branch_id);
    root = parent;
  }

  const rows = [];
  function relationship(session, via, descendant) {
    if (route.has(session.id)) return session.id === current.parent.session_id ? "Parent" : "Ancestor";
    if (descendant) return via.session === current ? "Child" : "Descendant";
    return via.session.id === current.parent?.session_id ? "Sibling" : "Relative";
  }
  function visit(session, depth, via, descendant) {
    for (const branch of session.branches) {
      if (route.has(session.id) && branch.id !== route.get(session.id)) continue;
      if (session !== current) {
        rows.push({ session, branch, via, relation: relationship(session, via, descendant), depth, descendant });
      }
      for (const child of children.get(session.id) || []) {
        if (child.parent.branch_id !== branch.id) continue;
        visit(child, depth + 1, { session, branch }, descendant || session === current);
      }
    }
  }
  visit(root, 0, null, false);
  return rows;
}

export function branchRows(sessions) {
  const rows = [];
  for (const session of sessions) {
    for (const branch of session.branches) rows.push({ session, branch });
  }
  return rows;
}

export function resultPage(rows, requested, size) {
  const total = rows.length;
  const last = Math.max(0, Math.ceil(total / size) - 1);
  const index = Math.max(0, Math.min(requested, last));
  const start = index * size;
  return { index, last, start, total, rows: rows.slice(start, start + size) };
}

// Look up the current position, not the position at inspection time.
export function branchIndex(sessions, sessionId, branchId, tree) {
  let index = 0;
  for (const session of sessions) {
    if (session.id === sessionId) {
      const fork = session.branches.findIndex(branch => branch.id === branchId);
      return fork < 0 ? -1 : index + (tree ? 0 : fork);
    }
    index += tree ? 1 : session.branches.length;
  }
  return -1;
}

export function currentBranch(saved, session, branch) {
  return saved?.session_id === session.id && saved.branch_id === branch.id;
}
