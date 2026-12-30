import { createEffect, createMemo, createSignal, createUniqueId, onCleanup, onSettled, Show } from "solid-js";
import { sessionBusy } from "../model.js";
import { Icon } from "./icons.jsx";
import { PromptHistory } from "./prompt-history.jsx";

// Search the displayed projection, not raw messages or collapsed tool output.
// Inline Markdown can split a phrase across nodes; unrelated blocks cannot.
function indexText(root) {
  const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT);
  const nodes = [];
  let text = "", block;
  while (walker.nextNode()) {
    const node = walker.currentNode;
    const parent = node.parentElement;
    if (!node.length || !parent.closest(".message, .context-card")
      || parent.closest('[hidden], [aria-hidden="true"]') || !parent.getClientRects().length) continue;
    const closed = parent.closest("details:not([open])");
    if (closed && !closed.querySelector("summary")?.contains(node)) continue;
    const next = parent.closest("p, pre, li, th, td, h1, h2, h3, h4, h5, h6, summary, .message-head strong, .message-head, .message-body, .tool-row");
    if (next !== block) text += "\n";
    block = next;
    nodes.push({ node, start: text.length, end: text.length + node.length });
    text += node.data;
  }
  return { text, nodes };
}

const MATCH_LIMIT = 4096;

function matches({ text, nodes }, value) {
  const pattern = new RegExp(value.replace(/[.*+?^${}()|[\]\\]/g, "\\$&"), "giu");
  const ranges = [];
  let first = 0;
  for (const match of text.matchAll(pattern)) {
    if (ranges.length === MATCH_LIMIT) return { ranges, limited: true };
    const end = match.index + match[0].length;
    while (nodes[first].end <= match.index) first++;
    let last = first;
    while (nodes[last].end < end) last++;
    const range = document.createRange();
    range.setStart(nodes[first].node, match.index - nodes[first].start);
    range.setEnd(nodes[last].node, end - nodes[last].start);
    ranges.push(range);
  }
  return { ranges, limited: false };
}

function reveal(viewport, range) {
  // A single answer can be much taller than the viewport.
  const pre = range.startContainer.parentElement.closest("pre");
  for (const box of [pre, viewport]) {
    if (!box) continue;
    const hit = range.getBoundingClientRect();
    const bounds = box.getBoundingClientRect();
    if (hit.top < bounds.top || hit.bottom > bounds.bottom - (box === viewport ? 48 : 0))
      box.scrollTop += hit.top - bounds.top - (box.clientHeight - hit.height) / 2;
    if (hit.left < bounds.left || hit.right > bounds.right)
      box.scrollLeft += hit.left - bounds.left - (box.clientWidth - hit.width) / 2;
  }
}

export function TranscriptFind(props) {
  let bar, input, promptToggle, origin, index, ranges = [], pendingJump = false;
  const [count, setCount] = createSignal(0);
  const [limited, setLimited] = createSignal(false);
  const [open, setOpen] = createSignal(!props.collapsible);
  const query = createMemo(() => props.find?.query || "");
  const selected = createMemo(() => Math.min(props.find?.selected || 0, Math.max(0, count() - 1)));
  const active = createMemo(() => props.active && !props.disabled && open() && Boolean(query()));
  const promptId = createUniqueId();
  const promptScope = createMemo(() => {
    if (!open() || !props.active || props.disabled) return null;
    if (props.remotePrompts) return props.remotePrompts;
    if (!props.collapsible || !props.recallPrompt) return null;
    const s = props.snapshot;
    if (!s?.saved || sessionBusy(s)) return null;
    return JSON.stringify([props.scope, s.identity?.actor, s.revision, s.saved.branch_revision]);
  });
  const [review, setReview] = createSignal(null);
  const reviewing = () => review() !== null && review() === promptScope();
  const currentReview = () => reviewing() && (!props.remotePrompts || props.remotePrompts.current());
  createEffect(promptScope, () => setReview(null));

  function focus() {
    if (!props.active || props.disabled) return;
    if (props.collapsible && !bar.contains(document.activeElement)) origin = document.activeElement;
    setOpen(true);
    onSettled(() => {
      if (!props.active || !open()) return;
      input.focus();
      input.select();
    });
  }
  props.register?.(focus);

  function close() {
    if (!props.collapsible && reviewing()) {
      setReview(null);
      promptToggle?.focus();
      return;
    }
    pendingJump = false;
    props.onFind({ query: "", selected: 0 });
    if (props.collapsible) {
      setOpen(false);
      (origin?.isConnected && !bar.contains(origin) ? origin : props.viewport()).focus({ preventScroll: true });
      origin = null;
    }
  }
  function key(event) {
    if (event.defaultPrevented || event.isComposing || event.shiftKey || event.altKey
      || !(event.ctrlKey || event.metaKey) || event.key.toLowerCase() !== "f"
      || event.target.closest?.('dialog, [role="dialog"], .sidebar, .review-diff-pane, .review-terminal-pane')
      || bar.parentElement.closest("[hidden], [inert]")
      || document.querySelector('dialog[open], [aria-modal="true"]')) return;
    event.preventDefault();
    focus();
  }

  function jump(delta) {
    if (!ranges.length) return;
    const next = (selected() + delta + ranges.length) % ranges.length;
    props.onFind({ query: query(), selected: next });
    reveal(props.viewport(), ranges[next]);
    props.onReveal?.();
  }

  // Only the active transcript may own highlights. Drop DOM references when
  // switching views or losing access, even if the same tab will be reused.
  const highlights = globalThis.CSS?.highlights;
  let painted, fallback;
  function clear() {
    if (painted && highlights?.get("aw-agent-find") === painted) {
      highlights.delete("aw-agent-find");
      highlights.delete("aw-agent-find-current");
    }
    painted = null;
    fallback?.removeAttribute("data-find-current");
    fallback = null;
  }
  function paint() {
    const current = ranges[selected()];
    if (!current || !active()) return;
    if (highlights && typeof Highlight === "function") {
      if (!painted) {
        painted = new Highlight(...ranges);
        highlights.set("aw-agent-find", painted);
      }
      highlights.set("aw-agent-find-current", new Highlight(current));
    } else {
      fallback?.removeAttribute("data-find-current");
      fallback = current.startContainer.parentElement;
      fallback.setAttribute("data-find-current", "");
    }
  }
  function search() {
    if (!active()) return;
    index ??= indexText(props.viewport());
    const result = matches(index, query());
    clear();
    ranges = result.ranges;
    setCount(ranges.length);
    setLimited(result.limited);
    paint();
    if (pendingJump && ranges.length) {
      reveal(props.viewport(), ranges[0]);
      props.onReveal?.();
    }
    pendingJump = false;
  }
  createEffect(() => props.scope, (scope, previous) => {
    if (props.collapsible && scope !== previous) {
      setOpen(false);
      origin = null;
      props.onFind({ query: "", selected: 0 });
    }
  });
  createEffect(() => props.active && !props.disabled, enabled => {
    if (!enabled) return;
    document.addEventListener("keydown", key);
    return () => document.removeEventListener("keydown", key);
  });
  createEffect(active, enabled => {
    if (!enabled) return;
    const observer = new MutationObserver(() => { index = null; search(); });
    observer.observe(props.viewport(), { subtree: true, childList: true, characterData: true,
      attributes: true, attributeFilter: ["open", "hidden", "aria-hidden"] });
    return () => {
      observer.disconnect();
      pendingJump = false;
      index = null;
      ranges = [];
      setCount(0);
      clear();
    };
  });
  createEffect(() => active() && query(), search);
  createEffect(selected, paint);
  onCleanup(clear);

  return <div class="agent-view-find" ref={element => { bar = element; }} hidden={!open()} role="search"
    aria-label={`Find in ${props.title}`} onKeyDown={event => {
      if (event.isComposing) return;
      if (event.key === "Escape") { event.preventDefault(); close(); }
      else if (event.key === "Enter" && event.target === input) {
        event.preventDefault();
        jump(event.shiftKey ? -1 : 1);
      }
    }}>
    <input ref={element => { input = element; }} type="search" disabled={props.disabled} value={query()}
      aria-label={`Find in ${props.title}`} placeholder={props.collapsible ? "Find in conversation" : "Find in this view"}
      maxLength={1024} autocomplete="off" spellcheck="false" onInput={event => {
        const value = event.currentTarget.value.slice(0, 1024);
        pendingJump = Boolean(value);
        props.onFind({ query: value, selected: 0 });
      }} />
    <span role="status">{query() ? count() ? `${selected() + 1} of ${count()}${limited() ? "+" : ""}` : "No matches" : ""}</span>
    <button class="mini-icon" type="button" onClick={() => jump(-1)} disabled={!count()} aria-label={`Previous match in ${props.title}`}><Icon name="chevronDown" class="find-previous" size={13} /></button>
    <button class="mini-icon" type="button" onClick={() => jump(1)} disabled={!count()} aria-label={`Next match in ${props.title}`}><Icon name="chevronDown" size={13} /></button>
    <Show when={promptScope()}>
      <button ref={promptToggle} class="quiet prompt-toggle" type="button" aria-expanded={String(reviewing())}
        aria-controls={reviewing() ? promptId : undefined} onClick={() => setReview(reviewing() ? null : promptScope())}>
        <Icon name="clock" size={14} />Prompts
      </button>
    </Show>
    <Show when={props.collapsible}>
      <button class="mini-icon" type="button" onClick={close} aria-label="Close conversation search"><Icon name="close" size={13} /></button>
    </Show>
    <Show when={reviewing()}>
      <PromptHistory id={promptId} snapshot={props.snapshot} current={currentReview}
        remotePrompts={props.remotePrompts}
        jump={props.jump} recallPrompt={props.recallPrompt} close={() => setReview(null)} />
    </Show>
  </div>;
}
