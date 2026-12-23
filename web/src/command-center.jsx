import { createEffect, createMemo, createSignal, For, Show } from "solid-js";
import { sessionBusy } from "../model.js";
import { automationQuery, branchKey, currentBranch, machineBranches, matchingSessions, matchingViewIds, resultPage } from "./session-catalog.js";
import { Icon } from "./icons.jsx";
import { sessionReport } from "./session-report.js";
import { activityState } from "./tool-presentation.js";
import { navigateTabs, NavigatorSearch, ResultPages, restoreResult, resultPosition, resultViewport, textSelection } from "./workspace-explorer.jsx";

const lanes = ["Needs you", "Working", "Draft", "Last turn complete", "Run recorded", "Saved"];
const pageSize = 40;
const watchLimit = 128;

function currentStatus(snapshot) {
  const status = activityState(snapshot);
  if (snapshot?.pending?.approval || status === "Needs attention" || status === "Question pending") return "Needs you";
  if (status === "Working") return status;
  if (!snapshot?.saved) return "Draft";
  return snapshot.turns.at(-1)?.outcome === "completed" ? "Last turn complete" : "Saved";
}

// Only the current Agent supplies live status. A catalog entry isn't a running process.
function SessionCards(props) {
  const query = () => props.query;
  const busy = () => !props.snapshot || props.posting || sessionBusy(props.snapshot);
  const currentId = createMemo(() => props.snapshot?.saved?.session_id);
  const branchId = createMemo(() => props.snapshot?.saved?.branch_id);
  const status = createMemo(() => currentStatus(props.snapshot));
  const turns = createMemo(() => props.snapshot?.turns);
  const report = createMemo(() => sessionReport(turns()));
  const history = () => props.mode === "History";
  const automation = () => history() || automationQuery(query());
  const limited = () => props.mode === "Watch" || props.mode === "Drafts";
  // Scope only the library. Do not select the Workspace lens or a recipient.
  const [machineId, setMachineId] = createSignal("");
  const machine = createMemo(() => props.targets.find(t => t.id === machineId()));
  const remote = () => Boolean(machineId());
  const available = () => machine()?.expires_at > props.now * 1000;
  const loading = () => machineId() === props.catalog.selected() && props.catalog.pending();
  const recent = createMemo(() => machineBranches(props.catalog.listing(), machine(), query(), props.now));
  const filtered = createMemo(() => matchingSessions(props.sessions, query(), history() ? "history" : limited() ? "watch" : "sessions"));
  const rows = createMemo(() => {
    if (remote()) return recent() || [];
    const saved = { session_id: currentId(), branch_id: branchId() };
    const keys = props.mode === "Watch" ? props.watch : props.mode === "Drafts" ? props.drafts : null;
    const result = [];
    let hasCurrent = false;
    for (const session of filtered()) {
      for (const branch of session.branches) {
        const key = branchKey(props.source, session, branch);
        if (keys && !keys.has(key)) continue;
        const current = currentBranch(saved, session, branch);
        const row = { key, session, branch, current };
        if (current) { result.unshift(row); hasCurrent = true; }
        else result.push(row);
      }
    }
    if (!hasCurrent && !keys && !automation() && !query().trim() && !props.sessions.some(s => s.id === saved.session_id && s.automation)) {
      result.unshift({ key: "agent", current: true });
    }
    return result;
  });
  const pins = createMemo(() => remote() || limited() || automation() ? []
    : matchingViewIds(props.pins.map(props.pin), query(), props.machine, props.inspections));
  const count = () => rows().length + pins().length;
  const initial = props.restore;
  const position = initial ? rows().findIndex(row => row.key === initial.key) : -1;
  const [page, setPage] = createSignal(position < 0 ? initial?.page ?? 0 : Math.floor(position / pageSize));
  const windowed = createMemo(() => resultPage(rows(), page(), pageSize));
  const visible = () => windowed().rows;
  const lane = row => row.current ? status() : row.branch.active_run ? "Run recorded" : "Saved";
  const board = () => props.mode === "Board";
  let results;
  function goToPage(index) {
    props.clearNotice();
    resultViewport(results).scrollTop = 0;
    setPage(index);
  }
  function search(value) {
    goToPage(0);
    props.setQuery(value);
    if (value.trim()) results.querySelector(".center-pins")?.setAttribute("open", "");
  }

  function filterMachine(id) {
    goToPage(0);
    setMachineId(id);
    void props.catalog.load(id);
  }

  function act(row, action, button) {
    if (action === "focus" || action === "dashboard") {
      if (!row.current || (row.session && !currentBranch(props.snapshot?.saved, row.session, row.branch))) return;
      if (action === "dashboard") props.visit(props.dashboard, "dashboard");
      else props.visit(props.chat);
      return;
    }
    if (!row.session) return;
    const session = props.sessions.find(s => s.id === row.session.id);
    const branch = session?.branches.find(b => b.id === row.branch.id);
    if (!branch || branchKey(props.source, session, branch) !== row.key) return;
    if (action === "resume") {
      if (!busy()) props.visit(() => props.resume(session.id, branch.id, session.shared));
    } else if (props.source && !session.shared) {
      if (action === "inspect") {
        const point = {
          from: "center", mode: props.mode, query: query(), key: row.key, page: windowed().index,
          pinsOpen: results.querySelector(".center-pins")?.open, ...resultPosition(results, button),
        };
        props.visit(() => props.inspect(session, branch, point), "tab");
      }
      if (action === "watch") {
        const next = new Set(props.watch);
        if (!next.delete(row.key) && next.size < watchLimit) next.add(row.key);
        props.setWatch(next);
      }
    }
  }

  function cards(items) {
    return <For each={items()} keyed={row => row.key}>{row => {
      const session = () => row().session;
      const branch = () => row().branch;
      const open = createMemo(() => Boolean(session() && props.inspected(session(), branch())));
      const watched = () => props.watch.has(row().key);
      const full = () => !watched() && props.watch.size >= watchLimit;
      const title = () => session() ? session().title || "Untitled" : "Current Agent";
      const label = () => title() + (branch() ? " · " + branch().name : "");
      return <article class="session-card" aria-label={label()} aria-current={String(row().current)}>
        <div class="session-summary">
          <div class="session-kicker" data-state={lane(row())}>
            <Show when={!board()}><span>{lane(row())}</span></Show>
            <Show when={row().current && session()}>Current</Show>
            <Show when={props.drafts.has(row().key)}><span class="draft-badge">Draft</span></Show>
            <Show when={session()?.automation}>#automation</Show>
            <Show when={session()?.parent}>{parent => <span>Child · {parent().state}</span>}</Show>
            <Show when={session()?.shared || session()?.imported}>{session()?.shared ? "Shared" : "Imported"}</Show>
          </div>
          <strong title={title()}>{title()}</strong>
          <Show when={branch()} fallback={<small>{currentId() ? "Active conversation" : "Not saved yet"}</small>}>
            <small><Icon name="branch" size={13} />{branch().name}</small>
            <Show when={session()?.directory}><small title={session().directory}>{session().directory}</small></Show>
          </Show>
          <Show when={row().current && report()}>{update =>
            <div class="session-progress">
              <p dir="auto">{update().summary}</p>
              <small>Agent report · Turn {update().turn.id} · {update().done} of {update().tasks.length} done</small>
              <progress aria-label="Reported checklist progress" value={update().done} max={update().tasks.length} />
            </div>
          }</Show>
        </div>
        <div class="session-actions">
          <Show when={session() && !session().shared && props.source}>
            <button class="quiet" aria-pressed={String(watched())} disabled={full()}
              title={full() ? "Watch is full. Remove a branch first." : "Remember this branch in this browser tab"}
              onClick={() => act(row(), "watch")}>{watched() ? "Watching" : "Watch"}</button>
            <Show when={!row().current || open()}>
              <button class="quiet inspect-branch" data-open={String(open())} data-inspected={props.restore?.key === row().key ? "" : undefined}
                title={open() ? "Go to the open read-only tab" : "Open a read-only Agent view"}
                onClick={event => act(row(), "inspect", event.currentTarget)}>{open() ? "Go to tab" : "Inspect"}</button>
            </Show>
          </Show>
          <Show when={row().current} fallback={
            <button class="quiet" disabled={busy()} title="Switch the current Agent to this branch"
              onClick={() => act(row(), "resume")}>Resume</button>
          }>
            <button class="quiet" disabled={!props.snapshot} onClick={() => act(row(), "dashboard")}>Dashboard</button>
            <button class="quiet" onClick={() => act(row(), "focus")}>Go to Agent</button>
          </Show>
        </div>
      </article>;
    }}</For>;
  }

  return <>
    <div class="center-tools">
      <Show when={!history() && !limited() && (props.targets.length || remote())}>
        <div class="center-machine-filter">
          <label for="session-machine">Filter</label>
          <select id="session-machine" aria-label="Filter Sessions by machine" value={machineId()}
            onChange={event => filterMachine(event.currentTarget.value)}>
            <option value="">Local + open views</option>
            <Show when={remote() && !machine()}><option value={machineId()}>Unavailable machine</option></Show>
            <For each={props.targets}>{t =>
              <option value={t.id} disabled={t.expires_at <= props.now * 1000}>
                {t.expires_at <= props.now * 1000 ? "Expired machine" : "Remote · " + t.label}
              </option>
            }</For>
          </select>
          <Show when={remote()}>
            <button type="button" class="quiet" disabled={loading() || !available()} onClick={() => filterMachine(machineId())}>Refresh</button>
          </Show>
        </div>
      </Show>
      <NavigatorSearch value={query()} onInput={search} placeholder={remote() ? "Search recent title or branch" : history() ? "Search automation history" : !limited() && props.pins.length
        ? "Search title, folder, branch or machine" : "Search title, folder or branch"} />
      <Show when={!history() && !remote()}>
        <div class="center-modes" role="group" aria-label="Session view">
          <For each={["List", "Board", "Watch", "Drafts"]}>{mode =>
            <button class="quiet" aria-pressed={String(props.mode === mode)}
              onClick={() => { goToPage(0); props.setMode(mode); }}>{mode}{mode === "Watch" ? " " + props.watch.size : mode === "Drafts" ? " " + props.drafts.size : ""}</button>
          }</For>
        </div>
        <button class="quiet center-new" disabled={busy()} onClick={() => props.visit(props.newChat)}>
          <Icon name="plus" />New Agent
        </button>
      </Show>
    </div>
    <div class="center-results" ref={element => { results = element; }}>
      <Show when={pins().length}>
        <details open class="center-pins">
          <summary>Open views ({pins().length}) · Read only</summary>
          <div class="pin-grid">
            <For each={pins()}>{id => {
              const view = () => props.pin(id);
              const data = createMemo(() => view()?.snapshot);
              const update = createMemo(() => sessionReport(data()?.turns));
              const title = () => data()?.title || "Untitled";
              const detail = () => props.inspections.get(id)?.detail;
              return <Show when={data()}>
                <article class="session-card" aria-label={[props.machine(view()), title(), data().branch_name, detail()].filter(Boolean).join(" · ")}>
                  <div class="session-summary" id={"summary-" + id}>
                    <small>{props.machine(view())}</small>
                    <strong dir="auto">{title()}</strong>
                    <small><Icon name="branch" size={13} />{data().branch_name}</small>
                    <Show when={detail()}><small dir="auto">{detail()}</small></Show>
                    <Show when={update()}>{report =>
                      <small>Report · Turn {report().turn.id} · {report().done} of {report().tasks.length} done</small>
                    }</Show>
                  </div>
                  <div class="session-actions">
                    <button class="quiet" aria-describedby={"summary-" + id} onClick={() => props.visitPin(id, true)}>Dashboard</button>
                    <button class="quiet" aria-describedby={"summary-" + id} onClick={() => props.visitPin(id)}>Go to view</button>
                  </div>
                </article>
              </Show>;
            }}</For>
          </div>
        </details>
      </Show>
      <Show when={remote()}>
        <div class="center-list">
          <For each={visible()}>{item =>
            <article class="session-card">
              <div class="session-summary">
                <small>{machine()?.label} · Read only</small>
                <strong dir="auto">{item.title || "Untitled"}</strong>
                <small><Icon name="branch" size={13} />{item.branch_name}</small>
              </div>
              <div class="session-actions">
                <button class="quiet inspect-branch" aria-label={["Inspect", item.title || "Untitled", item.branch_name, machine()?.label].join(" · ")}
                  onClick={() => {
                    if (recent()?.includes(item)) props.visit(() => props.inspectRemote(item), "tab");
                  }}>{props.remoteOpen(item) ? "Go to tab" : "Inspect"}</button>
              </div>
            </article>
          }</For>
          <Show when={!count()}>
            <div class="navigator-empty" role="status">{!available() ? "Machine access unavailable. Choose another filter."
              : loading() ? "Checking authorized branches…"
              : !recent() ? (machineId() === props.catalog.selected() && props.catalog.error()) || "Listing unavailable. Refresh to check access."
              : query().trim() ? "No matches in recent branches." : "No recent branches returned."}</div>
          </Show>
        </div>
      </Show>
      <Show when={!remote() && !automation() && !limited() && !query().trim() && props.pins.length > pins().length}>
        <p class="pin-notice">Some views are unavailable. Open their tabs to check access.</p>
      </Show>
      <Show when={!remote() && !count()}>
        <div class="navigator-empty">{query().trim() ? "No matches." : history() ? "No automation sessions yet."
          : props.mode === "Drafts" ? "No drafts set aside in this tab."
          : props.mode === "Watch" ? "Watch a branch from List or Board to see it here." : "No regular sessions yet."}</div>
      </Show>
      <Show when={!remote() && visible().length}>
        <Show when={board()} fallback={<div class="center-list">{cards(visible)}</div>}>
          <div class="center-board">
            <For each={lanes}>{name => {
              const items = createMemo(() => visible().filter(row => lane(row) === name));
              return <Show when={items().length}>
                <section class={items().length > 1 ? "multi-lane" : ""}><h3 data-state={name}>{name} <span>{items().length}</span></h3>{cards(items)}</section>
              </Show>;
            }}</For>
          </div>
        </Show>
      </Show>
    </div>
    <footer class="center-foot">
      <span role={props.missed ? "status" : undefined}>{remote() ? "Recent branches only. Inspect leaves your draft, tools and Workspace view here."
        : props.missed ? "The original Inspect action is no longer in these results."
        : history() ? "Sessions started by automated work. Inspect reads history; Resume switches the Agent."
        : props.mode === "Drafts" ? "Private drafts set aside in this tab. Resume to continue editing. Reload clears them."
        : props.mode === "Watch" ? "Watch lasts until you reload this tab or access changes."
        : props.sessions.length ? "Inspect and Go to tab are read-only. Resume switches the Agent."
        : "Saved sessions will appear here."}</span>
      <Show when={windowed().last} fallback={<span role="status">{remote() && !recent() ? "Partial" : count() + (count() === 1 ? " entry" : " entries")}</span>}>
        <ResultPages page={windowed()} label="Session branches" go={goToPage} />
      </Show>
    </footer>
  </>;
}

function interval(seconds) {
  for (const [factor, unit] of [[86400, "day"], [3600, "hour"], [60, "minute"], [1, "second"]]) {
    if (seconds % factor === 0) return seconds === factor ? "Every " + unit : "Every " + seconds / factor + " " + unit + "s";
  }
}

function Rules(props) {
  const [query, setQuery] = createSignal("");
  const matches = createMemo(() => {
    const needle = query().trim().toLowerCase();
    return (props.rules || []).filter(rule => [rule.name, rule.pipeline, rule.binding]
      .some(value => value.toLowerCase().includes(needle)));
  });
  return <>
    <Show when={props.rules?.length}>
      <div class="center-tools">
        <NavigatorSearch value={query()} onInput={setQuery} placeholder="Search rule, pipeline or binding" />
      </div>
    </Show>
    <div class="center-results rule-results">
      <Show when={matches().length} fallback={
        <div class="navigator-empty">{props.rules === null ? "Rules require a local or trusted owner with schedules enabled."
          : query().trim() ? "No matching rules." : "No schedules defined for this owner."}</div>
      }>
        <For each={[false, true]}>{paused => {
          const group = createMemo(() => matches().filter(rule => rule.paused === paused));
          return <Show when={group().length}>
            <section>
              <h3>{paused ? "Paused" : "Upcoming"} · {group().length}</h3>
              <For each={group()}>{rule =>
                <details class="rule-card">
                  <summary><strong>{rule.name}</strong> · {interval(rule.interval_seconds)}
                    <small>{paused ? "Paused" : "Due " + new Date(rule.next_due_ms).toLocaleString()} · Last: {rule.last_state || "no occurrences"}</small>
                  </summary>
                  <dl>
                    <dt>Pipeline</dt><dd>{rule.pipeline}</dd>
                    <dt>Binding</dt><dd>{rule.binding}</dd>
                    <dt>Overlap</dt><dd>{rule.overlap === "skip" ? "Skip overlaps" : "Wait for prior run"}</dd>
                  </dl>
                </details>
              }</For>
            </section>
          </Show>;
        }}</For>
      </Show>
    </div>
    <footer class="center-foot">
      <span>Read only. Pause or resume in native <code>/automations</code>. Viewing a rule never runs it.</span>
    </footer>
  </>;
}

export function CommandCenter(props) {
  const [mode, setMode] = createSignal("List");
  const [historyQuery, setHistoryQuery] = createSignal("");
  const [query, setQuery] = createSignal("");
  const [missed, setMissed] = createSignal(false);
  createEffect(() => props.page, page => {
    if (!page) { setQuery(""); setHistoryQuery(""); }
    if (page !== "Sessions" && page !== "Automations") setMissed(false);
  });
  let dialog, invoker, selection;
  function mount(element) {
    dialog = element;
    queueMicrotask(() => {
      if (!element.isConnected) return;
      invoker = document.activeElement;
      selection = textSelection(invoker);
      element.showModal();
      const point = props.restore;
      if (point) {
        const results = element.querySelector(".center-results");
        const pins = results?.querySelector(".center-pins");
        if (pins && point.pinsOpen === false) pins.open = false;
        setMissed(!results || !restoreResult(results, point));
        if (point.mode === "History") setHistoryQuery(point.query);
        else { setMode(point.mode); setQuery(point.query); }
        props.restored();
        return;
      }
      const search = element.querySelector(".navigator-search input");
      if (search && matchMedia("(pointer: fine)").matches) search.focus();
      else element.querySelector('[aria-selected="true"]')?.focus();
    });
  }
  function close() {
    // Native close events are queued. Retire this instance before another
    // action can reopen the center on the same page.
    dialog.close();
    if (selection && document.activeElement === invoker) invoker.setSelectionRange(...selection);
    invoker = selection = dialog = null;
    props.setPage(null);
  }
  async function visit(action, surface = "chat") {
    close();
    const origin = document.activeElement;
    if (await action() !== false && document.activeElement === origin) props.focusSurface(surface);
  }
  function visitPin(id, dashboard = false) {
    if (!props.pin(id)?.snapshot) return;
    visit(() => {
      if (props.activate(id) === false) return false;
      if (dashboard) props.dashboard(id);
    }, dashboard ? "dashboard" : "tab");
  }
  return <Show when={props.page}>
    <dialog class="command-palette command-center" data-compact={String(props.page === "Machines" || (props.page === "Sessions" && !props.sessions.length))}
      ref={mount} aria-label="Command Center" onCancel={event => { event.preventDefault(); close(); }}>
      <header class="command-palette-head">
        <h2>Command Center</h2>
        <div role="tablist" aria-label="Command Center" onKeyDown={navigateTabs}>
          <For each={["Sessions", "Automations", "Machines"]}>{name =>
            <button class="quiet" id={"center-" + name} role="tab" aria-selected={String(props.page === name)}
              tabindex={props.page === name ? 0 : -1} aria-controls="center-content"
              onClick={() => props.setPage(name)}>{name}</button>
          }</For>
        </div>
        <button class="icon-button" aria-label="Close Command Center" onClick={close}><Icon name="close" size={18} /></button>
      </header>
      <div role="tabpanel" id="center-content" aria-labelledby={"center-" + props.page}>
        <Show when={props.page === "Sessions"}>
          <SessionCards {...props} missed={missed()} clearNotice={() => setMissed(false)}
            mode={props.restore?.mode ?? mode()} setMode={setMode}
            query={props.restore?.query ?? query()} setQuery={setQuery} visit={visit} visitPin={visitPin} />
        </Show>
        <Show when={props.page === "Automations"}>
          <div class="automation-tools">
            <div class="center-modes" role="group" aria-label="Automation view">
              <For each={["Rules", "History"]}>{name =>
                <button type="button" class="quiet" aria-pressed={String(props.automationMode === name)}
                  onClick={() => { setMissed(false); props.setAutomationMode(name); }}>{name}</button>
              }</For>
            </div>
            <button type="button" class="quiet" disabled={props.catalogStatus === "loading" || props.catalogStatus === "refreshing"} onClick={props.refresh}>
              <Icon name="refresh" size={14} /> {props.catalogStatus === "refreshing" ? "Refreshing…" : "Refresh"}
            </button>
          </div>
          <Show when={props.catalogStatus === "ready" || props.catalogStatus === "refreshing" || props.restore} fallback={
            <div class="navigator-empty" role="status">{props.catalogStatus === "loading"
              ? "Loading automations…" : "Could not refresh automations. Try again."}</div>
          }>
            <Show when={props.automationMode === "History"} fallback={<Rules rules={props.rules} />}>
              <SessionCards {...props} mode="History" missed={missed()} clearNotice={() => setMissed(false)}
                query={props.restore?.query ?? historyQuery()} setQuery={setHistoryQuery} visit={visit} />
            </Show>
          </Show>
        </Show>
        <Show when={props.page === "Machines"}>
          <div class="machines">{props.children(close, visitPin)}</div>
        </Show>
      </div>
    </dialog>
  </Show>;
}
