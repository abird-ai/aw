import { createEffect, createMemo, createSignal, For, onCleanup, Show } from "solid-js";
import { api } from "./api.js";
import { canAnswerQuestion } from "../model.js";

const statusLabels = {
  opening: "Opening the required question…",
  closing: "Ending the Turn…",
  skipped: "Question skipped. The Turn ended.",
  expired: "The wait for an answer expired.",
  staged: "The original answer was staged. Submit the same text to finish sending it.",
  accepted: "Answer accepted for this Turn.",
  applied: "Answer delivered to this Turn.",
  closed: "This question is closed.",
  unknown: "Answer delivery is uncertain.",
};

function Question(props) {
  const ids = {request_id: props.target.request_id, call_id: props.callId};
  const [receipt, setReceipt] = createSignal(null);
  const [answer, setAnswer] = createSignal("");
  const [busy, setBusy] = createSignal(false);
  const [checkedAt, setCheckedAt] = createSignal(null);
  const [error, setError] = createSignal("");
  let mounted = true;
  onCleanup(() => { mounted = false; });
  const current = () => mounted && props.current();
  const writable = status => status === "pending" || status === "waiting" || status === "staged";

  async function lookup() {
    setCheckedAt(props.sequence);
    const result = await api("/api/prompts/question", {action: "inspect", ...ids});
    if (current()) setReceipt(result);
    return result;
  }

  function failure(reason) {
    if (!current()) return;
    if (reason.status === 401) { props.expire(); return; }
    if (reason.status === 403 || reason.status === 409) setReceipt(null);
    setError(reason.message);
  }

  async function inspect() {
    if (!current() || busy()) return;
    setBusy(true);
    try {
      await lookup();
      if (current()) setError("");
    } catch (error) { failure(error); }
    finally { if (current()) setBusy(false); }
  }
  createEffect(() => props.online && props.callStatus, status => { if (status) void inspect(); });

  // Registration follows the running tool record and publishes a changed event.
  createEffect(
    () => props.online && receipt()?.status === "opening" && props.sequence !== checkedAt() && !busy(),
    ready => { if (ready) void inspect(); },
  );

  async function respond(action) {
    const text = answer();
    const eligible = status => !props.blocked && (action === "skip" ? status === "waiting" : writable(status));
    if (!current() || !props.online || busy() || !eligible(receipt()?.status)
      || (action === "answer" && !canAnswerQuestion(text))) return;
    setBusy(true);
    setError("");
    try {
      const plan = await lookup();
      if (!current() || !props.online || !eligible(plan.status)) return;
      const command = {action, ...props.target, call_id: props.callId};
      if (action === "answer") {
        if (!Number.isSafeInteger(plan.inputs_revision) || plan.inputs_revision < 1) throw new Error("Invalid Input plan revision.");
        command.inputs_revision = plan.inputs_revision;
        command.text = text;
      }
      const result = await api("/api/prompts/question", command);
      if (current()) setReceipt(result);
    } catch (reason) {
      if (!current()) return;
      failure(reason);
      if (reason.status !== 401) {
        try {
          const result = await lookup();
          if (current() && !writable(result.status)) setError("");
        } catch (error) { failure(error); }
      }
    } finally { if (current()) setBusy(false); }
  }

  return <Show when={receipt()?.question || error()}>
    <form class="turn-question" aria-label="Agent question" onSubmit={event => { event.preventDefault(); void respond("answer"); }}>
      <Show when={receipt()?.question}>{question => <>
        <label>
          <strong>{question().question}</strong>
          <Show when={question().wait_for && writable(receipt()?.status)}>
            <span>Waiting for your answer before “{question().wait_for}”</span>
          </Show>
          <Show when={writable(receipt()?.status)}>
            <textarea value={answer()} aria-label="Your answer" rows="2" disabled={busy()}
              onInput={event => setAnswer(event.currentTarget.value)} />
          </Show>
        </label>
        <Show when={writable(receipt()?.status)}>
          <div class="question-actions">
            <For each={question().options}>{option =>
              <button class="quiet" type="button" disabled={busy()} aria-pressed={String(answer() === option)}
                onClick={() => setAnswer(option)}>{option}</button>
            }</For>
            <Show when={receipt()?.status === "waiting"}>
              <button class="quiet" type="button" disabled={busy() || !props.online}
                onClick={() => void respond("skip")}>Skip and end Turn</button>
            </Show>
            <button class="send" type="submit" disabled={busy() || props.blocked || !props.online || !canAnswerQuestion(answer())}>Send answer</button>
          </div>
        </Show>
      </>}</Show>
      <Show when={error() || statusLabels[receipt()?.status]}><div class="question-actions" role="status">
        <span>{error() || statusLabels[receipt()?.status]}</span>
        <Show when={error() || ["staged","accepted","unknown"].includes(receipt()?.status)}>
          <button class="quiet" type="button" disabled={busy() || !props.online} onClick={inspect}>Check answer status</button>
        </Show>
      </div></Show>
    </form>
  </Show>;
}

export function TurnQuestions(props) {
  return <Show keyed when={props.target}>{target => {
    const ids = createMemo(() => props.calls.map(r => r.call.id));
    return <Show when={ids().length}>
      <div class="turn-questions"><For each={ids()}>{callId =>
        <Question target={target} callId={callId} callStatus={props.calls.find(r => r.call.id === callId)?.status}
          blocked={Boolean(props.waiting && props.waiting !== callId)}
          current={() => props.target === target && ids().includes(callId)}
          online={props.online} sequence={props.sequence} expire={props.expire} />
      }</For></div>
    </Show>;
  }}</Show>;
}
