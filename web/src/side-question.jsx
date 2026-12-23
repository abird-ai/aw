import { createEffect, createSignal, onSettled, Show } from "solid-js";
import { api } from "./api.js";
import { renderMarkdown } from "./markdown.js";
import { canAnswerQuestion, isSubmitKey } from "../model.js";

export function sideCommand(text) {
  const match = /^\/btw(?:\s+([\s\S]*))?$/.exec(text);
  return match ? (match[1] || "").trim() : null;
}

export function createSideQuestion({ target, generation, visible, online, expire }) {
  const [draft, setDraft] = createSignal("");
  const [receipt, setReceipt] = createSignal(null);
  const [opened, setOpened] = createSignal(null);
  const [busy, setBusy] = createSignal(false);
  const [error, setError] = createSignal("");
  const source = () => visible() && online() && target();
  let epoch = 0, read = 0, refreshPending = false;
  let editor;

  function clear() {
    epoch++;
    read++;
    refreshPending = false;
    setReceipt(null);
    setError("");
    setBusy(false);
  }

  async function lookup() {
    const original = source();
    if (!original) return;
    const id = ++read;
    try {
      const result = await api("/api/prompts/side", {action: "inspect", ...original});
      if (id !== read || source() !== original) return;
      setReceipt(result);
      setError("");
      return result;
    } catch (reason) {
      if (id !== read || source() !== original) return;
      if (reason.status === 401) expire();
      else { setReceipt(null); setError(reason.message); }
    }
  }

  function inspect() {
    if (!opened() && !generation()) return;
    if (busy()) { refreshPending = true; return; }
    return lookup();
  }

  createEffect(target, () => { clear(); setDraft(""); setOpened(null); });
  createEffect(() => [target(), visible(), online(), generation()], () => {
    if (source()) void inspect();
    else clear();
  });

  async function submit(action, text) {
    const original = source();
    const initial = receipt();
    if (!original || busy() || !initial || !Number.isSafeInteger(initial.generation)
      || (action === "ask" ? !canAnswerQuestion(text) || initial.status === "running" : initial.status !== "running")) return false;
    const active = ++epoch;
    read++;
    setBusy(true);
    setError("");
    let result, failure;
    const current = () => active === epoch && source() === original;
    try {
      const body = {action, ...original, generation: initial.generation};
      if (action === "ask") body.text = text;
      try {
        result = await api("/api/prompts/side", body);
        if (current()) setReceipt(result);
      } catch (reason) {
        if (!current()) return false;
        if (reason.status === 401) { expire(); return false; }
        failure = reason.message;
      }
      if (!current()) return false;
      // Completion can race the POST or its reply can be lost. Inspect never starts inference.
      refreshPending = false;
      const latest = await lookup() || result;
      if (!current()) return false;
      const accepted = action === "ask" && latest?.generation === initial.generation + 1 && latest.question === text;
      if (failure && !accepted && !(action === "cancel" && latest?.status === "cancelled")) setError(failure);
      return accepted;
    } finally {
      if (active === epoch) {
        setBusy(false);
        if (refreshPending) {
          refreshPending = false;
          onSettled(() => { if (active === epoch) void inspect(); });
        }
      }
    }
  }

  const expanded = () => opened() ?? Boolean(receipt()?.question);
  function open(focus = false) {
    setOpened(true);
    setReceipt(null);
    if (focus) onSettled(() => { if (editor?.isConnected) editor.focus(); });
    if (busy()) { refreshPending = true; return; }
    return lookup();
  }
  return {
    target, draft, setDraft, expanded, receipt, error, busy, clear, inspect, source,
    open, toggle: () => expanded() ? setOpened(false) : open(true),
    editorRef: element => { editor = element; },
    async ask(text = draft()) {
      if (await submit("ask", text)) {
        if (draft() === text) setDraft("");
        return true;
      }
      return false;
    },
    cancel: () => submit("cancel"),
  };
}

export function SideQuestion(props) {
  const side = props.side;
  const result = side.receipt;
  const ready = () => side.source() && !side.busy() && result() && result().status !== "running" && canAnswerQuestion(side.draft());
  return <Show when={props.active && side.target() && side.expanded()}>
    <section class="turn-questions" aria-label="Side question">
      <form class="turn-question side-question" onSubmit={e => { e.preventDefault(); if (ready()) void side.ask(); }}>
        <Show when={result()?.question}>{question => <strong>{question()}</strong>}</Show>
        <Show when={result()?.answer}>{answer => <div class="message-body" innerHTML={renderMarkdown(answer())} />}</Show>
        <Show when={result()?.status === "cancelled"}><p role="status">Side question cancelled.</p></Show>
        <Show when={side.error() || result()?.error || (result()?.status === "failed" && "The side question failed.")}>
          {message => <p role="status">{message()}</p>}
        </Show>
        <Show when={result()?.status === "running"} fallback={<label>
          {result()?.question ? "Ask another side question" : "Ask a side question"}
          <textarea ref={side.editorRef} aria-label="Side question text" value={side.draft()} rows="2"
            onInput={e => side.setDraft(e.currentTarget.value)}
            onKeyDown={e => { if (isSubmitKey(e)) { e.preventDefault(); if (ready()) void side.ask(); } }} />
        </label>}>
          <p role="status">Answering side question…</p>
        </Show>
        <div class="question-actions">
          <button class="quiet" type="button" onClick={side.toggle}>Hide</button>
          <Show when={side.error()}><button class="quiet" type="button" disabled={!side.source() || side.busy()}
            onClick={() => void side.inspect()}>Check status</button></Show>
          <Show when={result()?.status === "running"} fallback={<button class="send" type="submit" disabled={!ready()}>Ask</button>}>
            <button class="quiet" type="button" disabled={!side.source() || side.busy()} onClick={() => void side.cancel()}>Cancel side question</button>
          </Show>
        </div>
      </form>
    </section>
  </Show>;
}
