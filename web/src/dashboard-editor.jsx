import { createMemo, createSignal, onCleanup, Show } from "solid-js";
import { Portal } from "@solidjs/web";
import { utf8Bytes } from "../model.js";
import progressRequest from "../../src/workspace/progress-request.txt?raw";
import { SummaryFields } from "./branch-summary.jsx";
import { Icon } from "./icons.jsx";

export function DashboardEditor(props) {
  const { branch, previous } = props.edit;
  const [name, setName] = createSignal(previous?.name || "");
  const [prompt, setPrompt] = createSignal(previous?.prompt || progressRequest.trim());
  const [selection, setSelection] = createSignal(previous?.selection || "");
  const [board, setBoard] = createSignal(previous?.board ?? true);
  const [removing, setRemoving] = createSignal(false);
  const duplicate = createMemo(() => {
    const normalized = name().trim().toLowerCase();
    return normalized === "default" || props.views.list().some(view =>
      view !== previous && view.name.toLowerCase() === normalized);
  });
  const valid = () => name().trim() && !duplicate() && prompt().trim() && utf8Bytes(prompt()) <= 4096;
  let dialog;
  function mount(element) {
    dialog = element;
    queueMicrotask(() => { if (element.isConnected) element.showModal(); });
  }
  onCleanup(() => dialog?.close());
  function close() {
    dialog.close();
    props.close();
  }
  function save(event) {
    event.preventDefault();
    if (removing() || !valid()) return;
    const fields = { name: name().trim(), prompt: prompt(), selection: selection(), board: board() };
    if (props.views.save(branch, previous, fields)) close();
  }

  return <Portal>
    <dialog class="command-palette summary-dialog dashboard-editor" ref={mount} aria-labelledby="dashboard-editor-title"
      onCancel={event => { event.preventDefault(); close(); }}>
      <header class="command-palette-head">
        <h2 id="dashboard-editor-title">{previous ? "Edit dashboard" : "New dashboard"}</h2>
        <button type="button" class="icon-button" aria-label="Close editor" onClick={close}><Icon name="close" /></button>
      </header>
      <form class="summary-content" onSubmit={save}>
        <strong>{props.saved.title || "Untitled"} · {props.saved.branch_name}</strong>
        <p>Only for this branch in this tab, until reload. Saving sends nothing.</p>
        <label class="field">
          <span>Dashboard name</span>
          <input autofocus required maxLength="48" placeholder="Release readiness" value={name()}
            onInput={event => setName(event.currentTarget.value)} />
        </label>
        <Show when={duplicate()}><p class="error" role="alert">Choose a different name for this branch.</p></Show>
        <label class="field">
          <span>Checklist layout</span>
          <select value={board() ? "board" : "list"} onChange={event => setBoard(event.currentTarget.value === "board")}>
            <option value="list">List</option>
            <option value="board">Board · To do / Done</option>
          </select>
        </label>
        <SummaryFields optional choices={props.choices} selection={selection()} select={setSelection}
          prompt={prompt()} input={setPrompt} />
        <p>Use <code>## Summary</code> and <code>## Todo</code> with Markdown checkboxes for progress.
          Draft the prompt in Conversation or review it separately with a model.</p>
        <Show when={removing()} fallback={
          <div class="summary-actions">
            <Show when={previous}><button type="button" class="quiet" onClick={() => setRemoving(true)}>Remove…</button></Show>
            <button type="button" class="quiet" onClick={close}>Cancel</button>
            <button type="submit" class="primary" disabled={!valid()}>Save dashboard</button>
          </div>
        }>
          <p role="alert">Remove “{previous?.name}” and its prompt from this tab? The conversation stays intact.</p>
          <div class="summary-actions">
            <button type="button" class="quiet" onClick={() => setRemoving(false)}>Keep dashboard</button>
            <button type="button" class="quiet" onClick={() => { if (props.views.remove(previous)) close(); }}>Remove dashboard</button>
          </div>
        </Show>
      </form>
    </dialog>
  </Portal>;
}
