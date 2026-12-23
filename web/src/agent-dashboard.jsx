import { createEffect, createMemo, createSignal, For, onSettled, Show } from "solid-js";
import { currentBranch } from "./session-catalog.js";
import { restoreResult, resultPosition } from "./workspace-explorer.jsx";
import { sessionTarget } from "../workspace-model.js";
import { Icon } from "./icons.jsx";
import { report, sessionReport } from "./session-report.js";
import { BranchSummary } from "./branch-summary.jsx";
import { DashboardEditor } from "./dashboard-editor.jsx";
import { activityState, toolPresentation } from "./tool-presentation.js";

function Tasks(props) {
  return <ul>
    <For each={props.items}>{task => <li class={task.done ? "done" : ""}>
      <span aria-label={task.done ? "Done" : "To do"} role="img">{task.done ? "✓" : "○"}</span>
      <span dir="auto">{task.label}</span>
    </li>}</For>
  </ul>;
}

export function AgentDashboard(props) {
  const turns = createMemo(() => props.snapshot?.turns);
  const latest = createMemo(() => sessionReport(turns()));
  const [dialogScope, setDialogScope] = createSignal(null);
  const [edit, setEdit] = createSignal(null);
  const view = () => props.views?.current();
  const branch = () => props.views?.branch();
  createEffect(branch, () => setEdit(null));
  const [showReply, setShowReply] = createSignal(false);
  const generated = createMemo(() => {
    const text = props.receipt?.text;
    return text ? report(text) || { summary: text, tasks: [], done: 0 } : null;
  });
  const visible = () => showReply() && latest() ? latest() : generated() || latest();
  createEffect(generated, () => setShowReply(false));
  createEffect(() => props.scope, () => setDialogScope(null));
  const tools = createMemo(() => props.snapshot?.pending
    ? props.snapshot.pending.tool_records : turns()?.at(-1)?.tool_records);
  const toolSummary = createMemo(() => {
    if (!props.snapshot?.pending && !turns()?.length) return "No turns yet";
    const count = tools()?.length || 0;
    const issues = tools()?.filter(tool => toolPresentation(tool).tone === "failure").length;
    return (props.snapshot?.pending ? "Current" : "Last turn") + " · " + count + (count === 1 ? " tool call" : " tool calls")
      + (issues ? " · " + issues + (issues === 1 ? " issue" : " issues") : "");
  });
  const [board, setBoard] = createSignal(view()?.board || false);
  const [remaining, setRemaining] = createSignal(false);
  let body, related;
  const [missed, setMissed] = createSignal(false);
  createEffect(() => props.restore, point => {
    if (!point) return;
    onSettled(() => {
      if (point !== props.restore || !body?.isConnected) return;
      if (related?.isConnected) related.open = true;
      setMissed(!restoreResult(body, point));
      props.restored();
    });
  });
  createEffect(() => JSON.stringify([sessionTarget(props.snapshot), view()?.id, view()?.board]), () => {
    setBoard(view()?.board || false);
    setRemaining(false);
    if (body) body.scrollTop = 0;
  });
  const tasks = createMemo(() => visible()?.tasks.filter(item => !remaining() || !item.done) || []);
  return <aside class="agent-dashboard" aria-label="Agent dashboard">
    <Show when={!props.presets || visible()?.tasks.length}>
      <header>
        <h2>{props.presets ? "Progress" : "Dashboard"}</h2>
        <Show when={visible()?.tasks.length}><span class="dashboard-count" role="status">
          {visible().done} of {visible().tasks.length} done
        </span></Show>
        <button hidden={props.presets} type="button" class="icon-button" aria-label="Close dashboard" onClick={props.close}><Icon name="close" /></button>
      </header>
    </Show>
    <Show when={visible()?.tasks.length}>{count =>
      <progress aria-label="Checklist items marked done" value={visible().done} max={count()} />
    }</Show>
    <div class="dashboard-body" ref={element => { body = element; }}>
      <Show when={branch()}>
        <div class="dashboard-picker">
          <select aria-label="Dashboard view" value={view()?.id || ""} onChange={event => props.views.select(event.currentTarget.value)}>
            <option value="">Default</option>
            <For each={props.views.list()} keyed={item => item.id}>{item =>
              <option value={item().id} selected={item().selected}>{item().name}</option>
            }</For>
          </select>
          <Show when={view()}>
            <button type="button" class="quiet" aria-label="Edit dashboard" disabled={Boolean(props.receipt)}
              onClick={() => setEdit({ branch: branch(), previous: view() })}>Edit</button>
          </Show>
          <button type="button" class="quiet" aria-label="New dashboard" disabled={Boolean(props.views.limit())}
            onClick={() => setEdit({ branch: branch() })}>+ New</button>
        </div>
        <Show when={props.views.limit()}><small>{props.views.limit()} · Remove a dashboard to add another.</small></Show>
        <Show when={view() && props.receipt}>
          <small>{generated() ? "Remove the separate summary" : "Check the request or stop tracking it"} before editing this dashboard.</small>
        </Show>
        <Show when={edit() && edit().branch === branch()}><DashboardEditor edit={edit()} views={props.views}
          saved={props.snapshot.saved} choices={props.choices} close={() => setEdit(null)} /></Show>
      </Show>
      <Show when={visible()} fallback={
        <section>
          <h3>Summary &amp; to-dos</h3>
          <p>{turns()?.length ? "No recent Agent report in this view." : "An Agent report will appear here after a reply includes a summary and checklist."}</p>
        </section>
      }>{update =>
        <section>
          <div class="dashboard-heading">
            <h3>{view() && update().turn ? "Agent report" : "Summary"}</h3>
            <Show when={update().turn} fallback={<small>{props.receipt?.source}</small>}>
              <button type="button" class="quiet dashboard-source" onClick={() => props.reveal(update().turn)}
                aria-label={"Show report from turn " + update().turn.id}>Turn {update().turn.id} ↗</button>
            </Show>
          </div>
          <p class="summary-prompt" dir="auto">{update().summary}</p>
        </section>
      }</Show>
      <button type="button" class="quiet dashboard-now" onClick={props.activity}>
        <span>{props.readonly ? "Read-only · Activity" : "Now · " + activityState(props.snapshot, props.account)}</span>
        <span>{toolSummary()}</span>
        <Icon name="chevronRight" />
      </button>
      <Show when={props.history}>
        <button type="button" class="quiet dashboard-draft" onClick={() => props.history()}>#automation · History</button>
      </Show>
      <Show when={missed()}><p role="status">That branch is no longer in this family.</p></Show>
      <Show when={props.family?.length}>
        <details class="dashboard-family" ref={element => { related = element; }}>
          <summary>Related branches · {props.family.length}</summary>
          <For each={props.family}>{row =>
            <button type="button" class="quiet" data-inspected={currentBranch(props.restore?.target, row.session, row.branch) ? "" : undefined}
              onClick={event => props.inspect(row, { from: "dashboard", ...resultPosition(body, event.currentTarget) })}>
              <small>{row.relation} · Inspect read-only</small>
              <span dir="auto">{row.session.title || "Untitled"} / {row.branch.name}</span>
            </button>
          }</For>
        </details>
      </Show>
      <Show when={props.scope}>
        <button type="button" class="quiet dashboard-draft" onClick={() => setDialogScope(props.scope)}>
          {generated() ? "View summary details" : props.receipt ? "Check summary status" : "Summarize with a model…"}
        </button>
        <Show when={generated() && latest()}>
          <button type="button" class="quiet dashboard-draft" onClick={() => setShowReply(!showReply())}>
            {showReply() ? "Show separate summary" : "Show Agent report"}
          </button>
        </Show>
        <Show when={dialogScope() === props.scope}>
          <BranchSummary scope={props.scope} view={view()} snapshot={props.snapshot} enabled={props.enabled}
            choices={props.choices} receipt={props.receipt} track={props.track} expire={props.expire}
            close={() => setDialogScope(null)} />
        </Show>
      </Show>
      <Show when={visible()?.tasks.length}><section>
        <div class="dashboard-heading">
          <h3>To-do</h3>
          <div class="segmented" role="group" aria-label="Checklist view">
            <button type="button" class={board() ? "" : "active"} aria-pressed={String(!board())} onClick={() => setBoard(false)}>List</button>
            <button type="button" class={board() ? "active" : ""} aria-pressed={String(board())} onClick={() => setBoard(true)}>Board</button>
          </div>
        </div>
        <Show when={board()} fallback={<>
          <label class="dashboard-filter">
            <input type="checkbox" checked={remaining()} onChange={event => setRemaining(event.currentTarget.checked)} />
            Remaining only
          </label>
          <Tasks items={tasks()} />
          <Show when={!tasks().length}><p>All items marked done.</p></Show>
        </>}>
          <div class="checklist-board">
            <For each={[false, true]}>{done => {
              const group = createMemo(() => visible()?.tasks.filter(task => task.done === done) || []);
              return <div>
                <strong>{done ? "Done" : "To do"} · {group().length}</strong>
                <Tasks items={group()} />
              </div>;
            }}</For>
          </div>
        </Show>
        <small>Reported by the model, not independently verified.</small>
      </section></Show>
      <Show when={!props.readonly}><details open={!visible()}>
        <summary>How to update this dashboard</summary>
        <p>Ask for a short <code>## Summary</code> followed by <code>## Todo</code> and a flat Markdown checklist at the end of the reply.</p>
        <p>The latest complete report replaces the previous one. Opening the dashboard sends nothing.</p>
        <Show when={view()}>{item => <p class="summary-prompt" dir="auto">{item().prompt}</p>}</Show>
        <Show when={props.canDraft}>
          <button type="button" class="quiet dashboard-draft" onClick={props.draft}>{view() ? "Draft dashboard prompt" : "Draft an update request"}</button>
        </Show>
      </details></Show>
    </div>
  </aside>;
}
