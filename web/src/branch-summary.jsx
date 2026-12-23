import { createMemo, createSignal, For, onCleanup, Show } from "solid-js";
import { Portal } from "@solidjs/web";
import { branchPreparation, matchesBranchPlan } from "../context-flow.js";
import { randomUUID, utf8Bytes } from "../model.js";
import progressRequest from "../../src/workspace/progress-request.txt?raw";
import { api } from "./api.js";
import { Icon } from "./icons.jsx";
import { preservePromptNumbers } from "./prompt-attachments.jsx";

const choiceKey = choice => JSON.stringify(choice);
const destination = choice => choice.account_id + " / " + choice.model;

export function SummaryFields(props) {
  const available = () => !props.selection || props.choices.some(item => choiceKey(item) === props.selection);
  return <>
    <label class="field">
      <span>Summary account and model</span>
      <select value={available() ? props.selection : ""} onChange={event => props.select(event.currentTarget.value)} disabled={props.disabled}>
        <option value="">{props.optional ? "Choose at review" : "Choose a model…"}</option>
        <For each={props.choices} keyed={choiceKey}>{item =>
          <option value={choiceKey(item())}>{destination(item())}</option>
        }</For>
      </select>
    </label>
    <Show when={!available()}><p role="status">Saved model or payer unavailable. Choose again before review.</p></Show>
    <label class="field">
      <span>Summary prompt · {utf8Bytes(props.prompt)} / 4096 bytes</span>
      <textarea required rows="5" value={props.prompt} disabled={props.disabled} onInput={event => props.input(event.currentTarget.value)} />
    </label>
  </>;
}

// Never retry generation after an aborted fetch or an unrecognized acknowledgement.
export function BranchSummary(props) {
  const view = props.view;
  const [focus, setFocus] = createSignal(view?.prompt || progressRequest.trim());
  const [selection, setSelection] = createSignal(view?.selection || "");
  const [review, setReview] = createSignal(null);
  const [lookup, setLookup] = createSignal("");
  const [busy, setBusy] = createSignal(false);
  const [error, setError] = createSignal("");
  const [status, setStatus] = createSignal("");
  const choice = createMemo(() => props.choices.find(item => choiceKey(item) === selection()));
  const validFocus = () => focus().trim() && utf8Bytes(focus()) <= 4096;
  const scope = props.scope;
  const control = new AbortController();
  let dialog, timer, pollUntil, running = false;
  const live = () => dialog?.open && !control.signal.aborted && scope === props.scope && view === props.view;
  const current = value => live() && props.enabled && value.revision === props.snapshot?.revision
    && value.choice === selection() && choice() && matchesBranchPlan(props.snapshot, value.plan);
  onCleanup(() => {
    clearTimeout(timer);
    control.abort();
    dialog?.close();
  });
  // The native close event is queued. Retire this dialog before a rapid
  // reopen can be mistaken for a second click on the previous instance.
  function close() {
    dialog.close();
    props.close();
  }
  function mount(element) {
    dialog = element;
    queueMicrotask(() => { if (element.isConnected) element.showModal(); });
  }
  const post = (path, body) => api(path, body, 15000, { signal: control.signal, reviver: preservePromptNumbers });
  const action = command => post("/api/context/action", { expected_revision: props.snapshot.revision, command });
  async function run(work, polling = false) {
    if (running || !live()) return;
    clearTimeout(timer);
    running = true;
    if (!polling) pollUntil = performance.now() + 120000;
    setBusy(true);
    setError("");
    try {
      await work();
    } catch (e) {
      if (!live()) return;
      if (e.status === 401) { props.expire(); return; }
      if (e.status === 403) setReview(null);
      setStatus("");
      setError(e.message || "The owner did not return a result.");
    } finally {
      running = false;
      if (live()) setBusy(false);
    }
  }
  async function prepare() {
    if (!props.enabled || !choice() || !validFocus() || review() || props.receipt) return;
    const revision = props.snapshot.revision;
    const value = await action(branchPreparation(props.snapshot, focus()));
    if (!live()) return;
    const next = { ...value, revision, choice: selection() };
    if (!current(next) || next.plan.focus !== focus() || !/^[a-f0-9]{64}$/.test(next.input_sha256)) {
      throw new Error("The review no longer matches this branch and prompt. Prepare it again.");
    }
    setReview(next);
  }
  async function generate() {
    const value = review();
    if (props.receipt || !value || !current(value)) return;
    const { account_id, model } = choice();
    const request = { id: randomUUID(), plan: value.plan.id, account_id, model };
    props.track(request);
    setReview(null);
    setStatus("Submitting…");
    const ack = await action({ op: "generate", plan_id: request.plan, request_id: request.id,
      account_id, model, confirmed_disclosure: true });
    if (!live()) return;
    if (ack.request_id !== request.id || ack.state !== "accepted") throw new Error("Submission not confirmed.");
    await inspect(request);
  }
  async function inspect(request) {
    const op = await action({ op: "operation", id: request.id });
    if (!live()) return;
    if (op.request_id !== request.id) throw new Error("No matching request receipt.");
    if (op.state === "started") {
      setStatus("Generating…");
      if (performance.now() >= pollUntil) throw new Error("Still pending. Check status again later.");
      timer = setTimeout(() => run(() => inspect(request), true), 1200);
      return;
    }
    if (op.state !== "ready" || !op.artifact_id || !op.plan_id) {
      setStatus("");
      throw new Error(op.error || "Summary not ready: " + op.state);
    }
    const result = await action({ op: "artifact", artifact_id: op.artifact_id });
    if (!live()) return;
    const identity = result.identity;
    if (result.id !== op.artifact_id || result.method !== "model" || result.imported_unverified ||
        result.plan?.id !== op.plan_id || !matchesBranchPlan(props.snapshot, result.plan) ||
        identity?.actor !== result.plan.actor || !identity.account_id || !identity.model ||
        (request.plan && (op.plan_id !== request.plan || identity.account_id !== request.account_id || identity.model !== request.model)) ||
        typeof result.text !== "string" || !result.text.trim()) {
      throw new Error("This result does not match the current branch, request or model.");
    }
    props.track({ id: request.id, text: result.text, source: destination(identity), artifact: result.id });
    setStatus("Summary ready.");
  }
  async function cancel(request) {
    await post("/api/context/cancel", { request_id: request.id });
    if (live()) setStatus("Cancellation requested. Check status to confirm the outcome.");
  }
  function forget() {
    clearTimeout(timer);
    setStatus("");
    setError("");
    setLookup("");
    props.track(null);
  }

  return <Portal>
    <dialog class="command-palette summary-dialog" ref={mount} aria-labelledby="summary-title"
      onCancel={event => { event.preventDefault(); close(); }}>
      <header class="command-palette-head">
        <h2 id="summary-title">{view ? view.name + " · Summary" : "Branch summary"}</h2>
        <button class="icon-button" type="button" aria-label="Close summary" onClick={close}><Icon name="close" /></button>
      </header>
      <div class="summary-content">
        <strong>{props.snapshot?.saved?.title} · {props.snapshot?.saved?.branch_name}</strong>
        <Show when={props.receipt} fallback={
          <Show when={review()} fallback={<>
            <p>Use a separate model without tools. This won’t change the conversation or your draft.</p>
            <SummaryFields choices={props.choices} selection={selection()} select={setSelection}
              prompt={focus()} input={setFocus} disabled={busy()} />
            <p>Review saves the prompt and branch evidence with the owner. No model runs yet.</p>
            <button class="primary" type="button" disabled={!props.enabled || !validFocus() || !choice() || busy()}
              onClick={() => run(prepare)}>Review evidence</button>
            <details>
              <summary>Look up a previous summary</summary>
              <label class="field"><span>Request ID for this branch revision</span>
                <input value={lookup()} maxLength="128" onInput={event => setLookup(event.currentTarget.value)} />
              </label>
              <button class="quiet" type="button" disabled={busy() || !lookup().trim()}
                onClick={() => run(async () => {
                  const request = { id: lookup().trim() };
                  props.track(request);
                  await inspect(request);
                })}>Check status</button>
            </details>
          </>}>{value => <>
            <h3>Branch revision {value().plan.target.revision} · {value().plan.evidence.length} evidence {value().plan.evidence.length === 1 ? "record" : "records"}</h3>
            <p class="summary-prompt" dir="auto">{value().plan.focus}</p>
            <details>
              <summary>Review source, conversation and tool evidence</summary>
              <pre tabindex="0">{JSON.stringify(value().plan, null, 2)}</pre>
            </details>
            <small>Input SHA-256 for device consent: <code>{value().input_sha256}</code></small>
            <Show when={current(value())} fallback={<p role="alert">Session or model changed. Review again before sending.</p>}>
              <p>Send this prompt and the reviewed evidence to <strong>{destination(choice())}</strong> for one separate, potentially billable call?</p>
              <p>Inference: {choice().inference_executor} · Payer: {choice().payer ? choice().payer.kind + " " + choice().payer.id : "not reported"}</p>
              <small>Output limit: {value().plan.max_output_bytes} bytes · Timeout: {value().plan.timeout_seconds} s</small>
            </Show>
            <div class="summary-actions">
              <button class="quiet" type="button" disabled={busy()} onClick={() => { setError(""); setReview(null); }}>Back</button>
              <button class="primary" type="button" disabled={busy() || !current(value())} onClick={() => run(generate)}>Send evidence &amp; generate</button>
            </div>
          </>}</Show>
        }>{receipt => <>
          <p>Request ID: <code>{receipt().id}</code></p>
          <Show when={receipt().text} fallback={<>
            <p>Keep this ID for recovery. Closing stops status checks, not the model. If the outcome is unknown, check before starting another call.</p>
            <div class="summary-actions">
              <Show when={receipt().plan}>
                <button class="quiet" type="button" disabled={busy()} onClick={() => run(() => cancel(receipt()))}>Request cancellation</button>
              </Show>
              <button class="primary" type="button" disabled={busy()} onClick={() => run(() => inspect(receipt()))}>Check status</button>
            </div>
          </>}>
            <p>{receipt().source} · Saved result <code>{receipt().artifact}</code></p>
            <pre tabindex="0" dir="auto">{receipt().text}</pre>
            <button class="primary" type="button" onClick={close}>View on dashboard</button>
          </Show>
          <button type="button" class="quiet" disabled={busy()} onClick={forget}>
            {receipt().text ? "Remove from dashboard" : "Stop tracking"}
          </button>
        </>}</Show>
        <div role="status">{status()}</div>
        <Show when={error()}><p class="error" role="alert">{error()}</p></Show>
      </div>
    </dialog>
  </Portal>;
}
