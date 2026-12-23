import { createEffect, createMemo, createSignal } from "solid-js";
import { randomUUID } from "../model.js";
import { branchKey } from "./session-catalog.js";

// Tab memory only. Layout and prompt follow a branch; generated text and
// unsettled requests belong to one revision of the currently authorized view.
export function createDashboardViews(branch, scope) {
  const [views, setViews] = createSignal([]);
  const [receipts, setReceipts] = createSignal(new Map());
  const list = createMemo(() => views().filter(view => view.branch === branch()));
  const current = createMemo(() => list().find(view => view.selected));
  const id = () => current()?.id || "";
  const limit = () => list().length >= 6 ? "Six dashboards on this branch"
    : views().length >= 32 ? "32 dashboards in this tab" : "";
  const receipt = createMemo(() => {
    const value = receipts().get(id());
    return value?.scope === scope() ? value : null;
  });
  createEffect(scope, () => setReceipts(new Map()));

  function select(next) {
    if (next && !list().some(view => view.id === next)) return;
    setViews(all => all.map(view => view.branch !== branch() || view.selected === (view.id === next)
      ? view : { ...view, selected: view.id === next }));
  }
  function save(target, previous, fields) {
    if (!target || target !== branch()) return false;
    if (previous) {
      if (previous !== current() || receipt()) return false;
      setViews(all => all.map(view => view === previous ? { ...view, ...fields } : view));
    } else {
      if (limit()) return false;
      const next = { ...fields, id: randomUUID(), branch: target, selected: true };
      select("");
      setViews(all => [...all, next]);
    }
    return true;
  }
  function remove(view) {
    if (!view || view !== current() || receipt()) return false;
    setViews(all => all.filter(item => item !== view));
    return true;
  }
  function track(value) {
    if (!scope()) return;
    const next = new Map(receipts());
    if (value) next.set(id(), { ...value, scope: scope() });
    else next.delete(id());
    setReceipts(next);
  }
  function retain(source, sessions) {
    if (!views().length) return;
    const allowed = new Set();
    for (const session of sessions) {
      if (session.shared || session.imported) continue;
      for (const fork of session.branches) allowed.add(branchKey(source, session, fork));
    }
    setViews(all => all.filter(view => allowed.has(view.branch)));
  }
  function clear() {
    setViews([]);
    setReceipts(new Map());
  }
  return { branch, list, current, limit, receipt, select, save, remove, track, retain, clear };
}
