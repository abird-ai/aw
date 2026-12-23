import { createSignal, For, Show } from "solid-js";
import { Icon } from "./icons.jsx";

const mediaTypes = ".png,.jpg,.jpeg,.gif,.webp,.wav,.mp3,.ogg,.opus,.flac,.m4a,.mp4,.webm";

export function encodeAttachment(file) {
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onerror = () => reject(new Error(`Could not read ${file.name}. Choose the file again.`));
    reader.onload = () => resolve(reader.result.slice(reader.result.indexOf(",") + 1));
    reader.readAsDataURL(file.slice());
  });
}

export function downloadAttachment(blob, part, index) {
  const extension = { "image/jpeg": "jpg", "audio/mpeg": "mp3", "audio/mp4": "m4a" }[part.mime_type]
    ?? part.mime_type.split("/")[1];
  const url = URL.createObjectURL(blob);
  try {
    const link = document.createElement("a");
    link.href = url;
    link.download = `attachment-${index + 1}.${/^[a-z0-9]+$/.test(extension) ? extension : "bin"}`;
    link.click();
  } finally {
    setTimeout(() => URL.revokeObjectURL(url), 1000);
  }
}

export async function readAnswerSchema(file) {
  let value;
  try { value = JSON.parse(await file.text(), preservePromptNumbers); }
  catch (error) { throw new Error(`Could not read the answer schema: ${error.message}`); }
  if (!value || typeof value !== "object" || Array.isArray(value)) {
    throw new Error("Choose a JSON Schema with an object root.");
  }
  return value;
}

// JSON Schema enums and validated values can contain exact 64-bit integers.
export function preservePromptNumbers(_, value, context) {
  if (typeof value !== "number" || (Number.isFinite(value) && (!Number.isInteger(value) || Number.isSafeInteger(value)))) return value;
  if (context?.source && JSON.rawJSON) return JSON.rawJSON(context.source);
  throw new Error("This browser cannot represent the large integers in this JSON exactly.");
}

const answerLabels = {
  validated: "Validated JSON answer",
  refused: "Provider refused the structured answer",
  incomplete: "Incomplete structured answer",
  invalid: "Answer failed schema validation",
};

export function StructuredAnswerReceipt(props) {
  const [expanded, setExpanded] = createSignal(false);
  const answer = () => props.receipt?.structured_answer;
  const usage = () => props.receipt?.usage;
  const tokens = count => count == null ? "unknown" : JSON.stringify(count);
  return <Show when={props.receipt?.output_schema_sha256}>
    <div class="structured-receipt">
      <Show when={answer()} fallback={usage() && <strong>Turn ended without a structured answer</strong>}>{result => (
        <Show when={result().status === "validated"} fallback={<strong>{answerLabels[result().status]}</strong>}>
          <details onToggle={event => setExpanded(event.currentTarget.open)}>
            <summary>{answerLabels.validated}</summary>
            <Show when={expanded()}><pre>{JSON.stringify(result().value, null, 2)}</pre></Show>
          </details>
        </Show>
      )}</Show>
      <Show when={usage()}>{total =>
        <div>Model calls · {tokens(total().model_calls)} · Input tokens · {tokens(total().input_tokens)} · Output tokens · {tokens(total().output_tokens)}</div>
      }</Show>
    </div>
  </Show>;
}

export function PromptAttachments(props) {
  let picker, schemaPicker;
  return <Show when={props.enabled || props.files.length || props.schemaEnabled || props.schema}>
    <div class="prompt-attachments">
      <Show when={props.enabled}>
        <input type="file" ref={element => { picker = element; }} hidden multiple accept={mediaTypes}
          onChange={event => {
            props.add(event.currentTarget.files);
            event.currentTarget.value = "";
          }} />
        <button class="quiet" type="button" disabled={props.locked} onClick={() => picker.click()}
          aria-label="Attach media" title="Choose images, audio or video. Static images up to 8 MiB, all media up to 32 MiB.">
          <Icon name="attach" size={16} /><span>Attach media</span>
        </button>
      </Show>
      <Show when={props.schemaEnabled && !props.schema}>
        <input type="file" ref={element => { schemaPicker = element; }} hidden accept=".json,application/json" aria-label="Choose answer schema"
          onChange={event => {
            const file = event.currentTarget.files[0];
            if (file) props.selectSchema(file);
            event.currentTarget.value = "";
          }} />
        <button class="quiet" type="button" disabled={props.locked} onClick={() => schemaPicker.click()}
          aria-label="Choose answer schema" title="Choose a JSON Schema for this Turn’s final answer from a Responses API profile.">
          <Icon name="schema" size={16} /><span>Choose answer schema</span>
        </button>
      </Show>
      <Show when={props.schema}>{file =>
        <button class="quiet attachment-file" type="button" title={`Remove answer schema ${file().name}`}
          disabled={props.locked} onClick={() => props.selectSchema(null)}>Answer schema · {file().name} ×</button>
      }</Show>
      <For each={props.files}>{(file, index) =>
        <button class="quiet attachment-file" type="button" title={`Remove ${file.name}`}
          disabled={props.locked} aria-label={`Remove attachment ${index() + 1}: ${file.name}`}
          onClick={() => props.remove(index())}>{file.name} ×</button>
      }</For>
    </div>
  </Show>;
}
