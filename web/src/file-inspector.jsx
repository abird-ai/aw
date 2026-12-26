import { createMemo, createSignal, For, onSettled, Show } from "solid-js";
import { editFragments, eventKey, gitFileItems, observedCall } from "./file-activity.js";
import { navigateTabs } from "./workspace-explorer.jsx";
import { Icon } from "./icons.jsx";

const short = version => version?.slice(0, 10) || "Unknown";
const label = event => {
  const verb = { read: "Read", edit: "Edit", write: "Write", ls: "Listing" }[event.operation];
  return event.node ? verb + " · Batch node " + event.node.coordinate : verb;
};
const timestamp = new Intl.DateTimeFormat(undefined, { dateStyle: "medium", timeStyle: "medium" });
const status = {
  changed: "Current file matches the latest edit.",
  restored: "Restored to the version before the first edit.",
  unchanged: "No change to the starting version.",
  other: "Mixed or later changes. The current file is not attributed to the Agent.",
  unverified: "Edited · difference unavailable. No verified starting version.",
};
const gitBasis = { Staged: "HEAD → index", Unstaged: "Index → working tree", Untracked: "Untracked file", Conflicts: "Combined diff" };

function GitComparison(props) {
  const [lookup, setLookup] = createSignal(null);
  const view = () => props.inspector.gitView(lookup()?.id);
  const items = createMemo(() => gitFileItems(view(), props.document));
  async function check() {
    const pending = { busy: true };
    setLookup(pending);
    const id = await props.inspector.checkGit(props.document).catch(() => null);
    if (lookup() === pending) setLookup({ id });
  }
  return <div class="file-git" role="group" aria-label="Independent Git comparisons">
    <button type="button" class="quiet" onClick={check} disabled={lookup()?.busy}>
      {lookup()?.busy ? "Checking Git…" : lookup() ? "Refresh Git" : "Check Git"}
    </button>
    <Show when={lookup() && !lookup().busy} fallback={<span>Includes edits by others.</span>}>
      <For each={items()} fallback={<span>{view()?.inventory?.mode === "changes" && !view()?.error
        ? "No matching Git changes." : "Git comparison unavailable."}</span>}>
        {item => <button type="button" class="quiet" onClick={() => props.inspector.openGit(props.document, view(), item)}>
          {gitBasis[item.group] || item.group} ↗
        </button>}
      </For>
    </Show>
  </div>;
}

function EditReview(props) {
  const edits = createMemo(() => props.history.events.filter(event => event.after).reverse());
  const selected = () => props.selected ? edits().find(event => eventKey(event) === props.selected) : edits()[0];
  const fragments = createMemo(() => editFragments(props.inspector.snapshot(), selected()));
  const [whitespace, setWhitespace] = createSignal(false);
  const display = text => whitespace() ? text.replaceAll(" ", "·").replaceAll("\t", "⇥").replaceAll("\r", "␍").replaceAll("\n", "↵\n") : text;
  return <>
    <Show when={selected()} fallback={<p>
      {props.selected ? "This edit is no longer in the retained history." : "No edits in the retained history."}
      <Show when={edits().length}>
        <button type="button" class="quiet" onClick={() => props.select(eventKey(edits()[0]))}>Show latest edit</button>
      </Show>
    </p>}>{edit => <>
      <div class="file-edit-picker">
        <label>This edit
          <select value={eventKey(edit())} onChange={event => props.select(event.currentTarget.value)}>
            <For each={edits()}>{(event, index) => <option value={eventKey(event)}>
              {label(event)} {edits().length - index()} · Turn {event.turn} · {timestamp.format(event.at * 1000)} · {event.call}
            </option>}</For>
          </select>
        </label>
        <Show when={fragments()}><button type="button" class="quiet" aria-pressed={String(whitespace())}
          onClick={() => setWhitespace(value => !value)}>Whitespace</button></Show>
      </div>
      <div class="file-endpoints">
        <span title={edit().before}>Before <code>{short(edit().before)}</code></span> →
        <span title={edit().after}>After <code>{short(edit().after)}</code></span>
        <span>{edit().after === props.history.current ? "Matches current file" : "Historical version"}</span>
      </div>
      <Show when={fragments()} fallback={<p>{edit().before === edit().after ? "This call left the text unchanged."
        : edit().operation === "write" ? "Edited · difference unavailable. This write has no recorded replacement pair."
        : "Exact replacement text is unavailable or exceeds the display limit."}</p>}>
        <For each={fragments()}>{(pair, index) => <div class="file-replacement">
          <div>Replacement {index() + 1} · {pair.all ? "All matches" : "Single match"}</div>
          <pre class="removed" aria-label="Before replacement"><span>−</span><code>{display(pair.before)}</code></pre>
          <pre class="added" aria-label="After replacement"><span>+</span><code>{pair.after ? display(pair.after) : <em>Deleted</em>}</code></pre>
        </div>}</For>
      </Show>
    </>}</Show>
    <GitComparison document={props.document} inspector={props.inspector} />
  </>;
}

export function FileInspector(props) {
  const Editor = props.editor;
  const doc = () => props.document;
  const data = () => doc()?.data;
  const owner = () => props.inspector.target(doc());
  const scope = createMemo(() => JSON.stringify([doc()?.id, owner()?.source_id, owner()?.scope_id,
    owner()?.instance, owner()?.session_id, owner()?.branch_id]));
  const [choice, setChoice] = createSignal(null);
  const current = () => choice()?.scope === scope() ? choice() : null;
  const panel = () => owner() && current()?.panel || "Source";
  const select = (panel, edit = current()?.edit) => setChoice({ scope: scope(), panel, edit });
  let changesTab;
  const projection = props.inspector.history(() => props.active && panel() !== "Source"
    ? { target: owner(), path: doc().target.path } : null, refreshSource);
  const history = () => {
    const result = projection.read();
    return result?.path === data()?.path && Array.isArray(result?.events) ? result : null;
  };
  function refreshSource() {
    select("Source");
    void props.inspector.refresh(doc().id);
  }
  return <div class="file-inspector">
    <Show when={owner()}>
      <div class="file-perspectives">
        <div role="tablist" aria-label="File perspective" onKeyDown={navigateTabs}>
          <For each={["Source", "Changes", "Activity"]}>{name =>
            <button type="button" role="tab" ref={node => { if (name === "Changes") changesTab = node; }}
              tabindex={panel() === name ? 0 : -1} aria-selected={String(panel() === name)} onClick={() => select(name)}>{name}</button>}
          </For>
        </div>
        <Show when={panel() === "Source"}>
          <span class="file-version" title={data()?.file_sha256}>Snapshot {short(data()?.file_sha256)}</span>
        </Show>
        <button type="button" class="mini-icon" aria-label={panel() === "Source" ? "Refresh source" : "Refresh file history"}
          title={panel() === "Source" ? "Read the current file" : "Recheck the file and its activity"}
          onClick={() => panel() === "Source" ? refreshSource() : projection.refresh()}><Icon name="refresh" size={13} /></button>
      </div>
    </Show>
    <div class="file-source" role={owner() ? "tabpanel" : undefined} aria-label={owner() ? "Source" : undefined} hidden={panel() !== "Source"}>
      <Editor path={data()?.path || ""} text={data()?.text || ""} active={props.active && panel() === "Source"}
        onCheckAccess={props.onCheckAccess} onAsk={props.onAsk} onPresentationReady={props.onPresentationReady} />
    </div>
    <Show when={panel() !== "Source"}>
      <div class="file-history" role="tabpanel" aria-label={panel()} tabindex="0">
        <Show when={history()} fallback={<p role="status">{projection.read()?.error || "Checking file history…"}</p>}>{info => <>
          <Show when={info().current !== data()?.file_sha256}>
            <div class="file-stale" role="status">Source snapshot is out of date.
              <button type="button" class="quiet" onClick={refreshSource}>Refresh source</button>
            </div>
          </Show>
          <div class="file-history-meta">
            <span>{info().actor}</span><span title={info().current}>Current <code>{short(info().current)}</code></span>
          </div>
          <Show when={info().status}><p>{status[info().status]}</p></Show>
          <Show when={panel() === "Changes"} fallback={
            <ol class="file-events">
              <For each={[...info().events].reverse()} fallback={<li>No file activity recorded.</li>}>{event => <li>
                <strong>{label(event)}</strong>
                <span>{timestamp.format(event.at * 1000)}</span>
                <Show when={observedCall(props.inspector.snapshot(), event)} fallback={<span>Turn {event.turn}</span>}>
                  <button type="button" class="quiet" onClick={() => props.inspector.jump(event)}>Turn {event.turn} ↗</button>
                </Show>
                <code>{event.call}</code>
                <Show when={event.node}>{node => <code>Job {node().job}</code>}</Show>
                <Show when={event.after}><button type="button" class="quiet" onClick={() => {
                  select("Changes", eventKey(event));
                  onSettled(() => changesTab?.focus());
                }}>View edit</button></Show>
              </li>}</For>
            </ol>
          }>
            <EditReview history={info()} document={doc()} inspector={props.inspector} selected={current()?.edit}
              select={key => select("Changes", key)} />
          </Show>
          <p class="file-coverage">Local calls and Batch nodes observed during this run or earlier runs in this view. No shell, late background work or restored history.
            <Show when={info().omitted}> Showing the latest {info().events.length} observations.</Show>
            <Show when={info().incomplete}> Some activity could not be recorded.</Show>
          </p>
        </>}</Show>
      </div>
    </Show>
  </div>;
}
