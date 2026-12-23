import { createMemo, createSignal, onCleanup, onSettled, Show } from "solid-js";
import { Portal } from "@solidjs/web";
import { utf8Bytes } from "../model.js";
import { FILE_QUESTION_LIMIT } from "./file-excerpt.js";
import { sideCommand } from "./side-question.jsx";

export function FileQuestion(props) {
  const review = props.review;
  const { source, recipient } = review;
  const [question, setQuestion] = createSignal(review.draft);
  const message = createMemo(() => question() + "\n\n" + source.attachment);
  const size = createMemo(() => utf8Bytes(message()));
  const problem = () => size() > FILE_QUESTION_LIMIT ? "Over 64 KiB. Shorten the question or select less code."
    : sideCommand(question()) !== null ? "Side questions can’t include files."
    : question().includes("\0") ? "Remove the null character from the question." : "";
  let dialog;
  onSettled(() => { if (dialog?.isConnected) dialog.showModal(); });
  onCleanup(() => dialog?.close());
  function submit() {
    if (question().trim() && !problem()) props.send(review, question(), message());
  }
  return <Portal>
    <dialog class="command-palette file-question" ref={element => { dialog = element; }}
      aria-labelledby="file-question-title" onClose={() => props.cancel(review)}>
      <header>
        <h1 id="file-question-title">Ask about {source.whole ? "file" : "selection"}</h1>
        <form method="dialog"><button class="quiet" type="submit">Cancel</button></form>
      </header>
      <dl>
        <dt>Send to</dt><dd><bdi>{recipient.model}</bdi> · <bdi>{recipient.account_id}</bdi> · <bdi>{recipient.inference_executor}</bdi></dd>
        <dt>Conversation</dt><dd><bdi>{review.destination}</bdi></dd>
        <dt>Working in</dt><dd>Owner · <bdi dir="ltr">{review.folder}</bdi></dd>
      </dl>
      <label>Question
        <textarea autofocus rows="3" value={question()} placeholder="What would you like to know?"
          onInput={event => setQuestion(event.currentTarget.value)} />
      </label>
      <div class="file-excerpt-meta">
        <strong>{source.label} · {source.bytes.toLocaleString()} bytes</strong>
        <span title={source.file.sha256}>SHA-256 · {source.file.sha256.slice(0, 12)}</span>
      </div>
      <pre dir="ltr" tabindex="0" role="region" aria-label="Text appended to your question">{source.attachment}</pre>
      <p>This text will be appended to your question and kept in the conversation. The Agent’s existing context and tool permissions still apply.</p>
      <Show when={problem()}><p class="error" role="alert">{problem()}</p></Show>
      <footer>
        <span>{size().toLocaleString()} bytes total</span>
        <button class="primary" type="button" disabled={!question().trim() || Boolean(problem())} onClick={submit}>
          {source.whole ? "Send with file" : "Send with selection"}
        </button>
      </footer>
    </dialog>
  </Portal>;
}
