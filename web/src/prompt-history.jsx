import { createMemo, createSignal, onCleanup, onSettled, Show } from "solid-js";
import { api } from "./api.js";

function preview(text, search) {
  const hit = text.indexOf(search);
  const start = Math.max(0, hit - 48);
  const end = start + 360;
  if (!search || hit < 0) return text.slice(0, 360) + (text.length > 360 ? "…" : "");
  const after = Math.min(end, hit + search.length);
  return <>{start ? "…" : ""}{text.slice(start, hit)}<mark>{text.slice(hit, after)}</mark>{text.slice(after, end)}{text.length > end ? "…" : ""}</>;
}

export function PromptHistory(props) {
  // Bind once for this review. Losing the pin can never select the local API.
  const remote = props.remotePrompts;
  const [tagged, setTagged] = createSignal(false);
  const [busy, setBusy] = createSignal(false);
  const [result, setResult] = createSignal(null);
  const [index, setIndex] = createSignal(0);
  const [notice, setNotice] = createSignal("");
  const match = createMemo(() => result()?.matches[index()]);
  const turn = () => props.snapshot?.turns?.[match()?.turn_index];
  const text = createMemo(() => {
    if (!match()) return;
    if (remote || match().message_index === 0) return turn()?.prompt;
    return turn()?.context_messages?.[match().message_index]?.content;
  });
  let input, pending;
  onSettled(() => { if (input.isConnected && props.current()) input.focus(); });
  onCleanup(() => pending?.abort());

  function clear() {
    pending?.abort();
    setBusy(false);
    setResult(null);
    setIndex(0);
    setNotice("");
  }
  function read(query, signal) {
    if (remote) return remote.search(query, { signal });
    if (!props.recallPrompt) throw new Error("Prompt history unavailable.");
    const { instance, revision, saved } = props.snapshot;
    return api("/api/prompts/history", {
      expected_instance: instance, expected_revision: revision,
      session_id: saved.session_id, branch_id: saved.branch_id, ...query,
    }, 15000, { signal });
  }
  async function submit(event) {
    event.preventDefault();
    if (!props.current() || busy()) return;
    const { filter, tag, search } = Object.fromEntries(new FormData(event.currentTarget));
    if (filter === "tag" && !/^(?!origin:)[a-z0-9._-]+:[a-z0-9._-]+$/i.test(tag)) {
      const field = event.currentTarget.elements.tag;
      field.setCustomValidity("Use namespace:name, such as plugin:ralph. The origin namespace is reserved.");
      field.reportValidity();
      return;
    }
    clear();
    pending = new AbortController();
    const { signal } = pending;
    const current = () => !signal.aborted && props.current();
    setBusy(true);
    try {
      const { matches, more } = await read({ filter: filter === "tag" ? tag : filter, search }, signal);
      if (!current()) return;
      if (!Array.isArray(matches)) throw new Error();
      setResult({ matches, more, search });
    } catch (error) {
      if (!current()) return;
      if ([401, 403, 409].includes(error.status)) {
        input.form.reset();
        setTagged(false);
        setNotice(remote
          ? error.status === 409 ? "Remote history changed. Refresh this view." : "Private prompt search unavailable for this remote view."
          : "Prompt history unavailable. Refresh the conversation.");
      } else setNotice("Could not search prompts. Try again.");
    } finally {
      if (current()) setBusy(false);
    }
  }
  function move(delta) {
    const next = index() + delta;
    if (!props.current() || !result()?.matches[next]) return;
    setNotice("");
    setIndex(next);
  }
  function showTurn() {
    const original = turn();
    if (!props.current() || !original || !props.jump) return;
    props.close();
    props.jump(original);
  }
  function recall() {
    if (remote || !props.current() || !text()) return;
    if (props.recallPrompt?.(text()) === true) props.close();
    else setNotice("Draft unchanged. Use an empty private draft.");
  }

  return <form id={props.id} class="prompt-history" aria-label="Prompt history" autocomplete="off" method="post"
    onSubmit={submit} onInput={clear}>
    <Show when={remote}>
      <p id={`${props.id}-scope`}>Search sends the filter and text to the remote machine. Only opening prompts shown here are searched.</p>
    </Show>
    <div class="prompt-fields">
      <label for={`${props.id}-filter`}>Show
        <select id={`${props.id}-filter`} name="filter" onChange={event => {
          clear();
          setTagged(event.currentTarget.value === "tag");
        }}>
          <option value="all">All prompts</option>
          <option value="human">Human messages</option>
          <option value="mine">My messages</option>
          <option value="turns">All-human Turns</option>
          <option value="automation">Automation</option>
          <option value="agent">Other Agents</option>
          <option value="unknown">Unknown origin</option>
          <option value="tag">Namespaced tag</option>
        </select>
      </label>
      <Show when={tagged()}>
        <label for={`${props.id}-tag`}>Tag (required)
          <input id={`${props.id}-tag`} name="tag" required maxLength={96} placeholder="plugin:ralph"
            spellcheck={false} autocorrect="off" autocapitalize="none" onInput={event => event.currentTarget.setCustomValidity("")} />
        </label>
      </Show>
      <label for={`${props.id}-text`}>Prompt text
        <input id={`${props.id}-text`} ref={input} name="search" type="search" maxLength={1024} placeholder="Optional"
          aria-describedby={remote ? `${props.id}-scope` : undefined}
          spellcheck={false} autocorrect="off" autocapitalize="none" />
      </label>
      <button class="primary" type="submit" aria-disabled={String(busy())}>{busy() ? "Searching…" : "Search"}</button>
    </div>
    <div class="prompt-results">
      <span role="status">{notice() || (match()
        ? `${index() + 1} of ${result().matches.length}${result().more ? "+" : ""} · Turn ${turn()?.id ?? match().turn_index + 1}${remote ? "" : ` · ${match().origin}`}`
        : result() ? "No matching prompts" : "Newest first")}</span>
      <Show when={match()}>
        <button type="button" class="quiet" aria-label="Previous prompt" aria-disabled={String(!index())} onClick={() => move(-1)}>Previous</button>
        <button type="button" class="quiet" aria-label="Next prompt" aria-disabled={String(index() + 1 === result().matches.length)} onClick={() => move(1)}>Next</button>
        <button type="button" class="quiet" disabled={!turn() || !props.jump} onClick={showTurn}>Show Turn</button>
        <Show when={!remote && props.recallPrompt}>
          <button type="button" class="quiet" disabled={!text()} onClick={recall}>Use as draft</button>
        </Show>
      </Show>
    </div>
    <Show when={match()}>
      <div class="prompt-preview" dir="auto">{text() ? preview(text(), result().search) : "No prompt text available."}</div>
    </Show>
  </form>;
}
