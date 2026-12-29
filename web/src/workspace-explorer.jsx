import { createEffect, createMemo, createSignal, For, onCleanup, onSettled, Show } from "solid-js";
import { sessionTarget } from "../workspace-model.js";
import { toolRecordLabel } from "../model.js";
import { currentBranch, resultPage } from "./session-catalog.js";
import { TranscriptFind } from "./transcript-find.jsx";
import { Icon } from "./icons.jsx";
import { activityHistory, activityNowTools, activityState, toolCallNumbers, toolPresentation } from "./tool-presentation.js";
import { sessionReport } from "./session-report.js";

// Closing a modal may reset selection before its action reads the composer.
export function textSelection(element) {
  if ((element instanceof HTMLTextAreaElement || element instanceof HTMLInputElement) && element.selectionStart !== null) {
    return [element.selectionStart, element.selectionEnd, element.selectionDirection];
  }
}

// Keyboard and pointer use the same activation path.
export function navigateTabs(event) {
  if (event.altKey || event.ctrlKey || event.metaKey || event.isComposing) return;
  const tabs = [...event.currentTarget.querySelectorAll('[role="tab"]')];
  const index = tabs.indexOf(event.target);
  if (index < 0) return;
  let next;
  switch (event.key) {
    case "ArrowLeft": next = (index + tabs.length - 1) % tabs.length; break;
    case "ArrowRight": next = (index + 1) % tabs.length; break;
    case "Home": next = 0; break;
    case "End": next = tabs.length - 1; break;
    default: return;
  }
  event.preventDefault();
  tabs[next].focus();
  tabs[next].click();
}

// Keep ordinary controls, document Find and terminal input out of row navigation.
export function navigateRows(event, selector = "button:is(.nav-row, .git-group, .activity-item, .activity-tool):enabled") {
  if (event.defaultPrevented || event.isComposing || event.altKey || event.ctrlKey || event.metaKey || event.shiftKey) return;
  const row = event.target;
  if (!row.matches(selector)) return;
  const key = event.key;
  if (key === "ArrowLeft" || key === "ArrowRight") {
    if (row.getAttribute("aria-expanded") === String(key === "ArrowLeft")) {
      event.preventDefault();
      row.click();
    }
    return;
  }
  if (!["ArrowUp", "ArrowDown", "Home", "End"].includes(key)) return;
  const rows = [...event.currentTarget.querySelectorAll(selector)].filter(button => button.getClientRects().length);
  const index = rows.indexOf(row);
  const next = key === "Home" ? 0 : key === "End" ? rows.length - 1 : index + (key === "ArrowUp" ? -1 : 1);
  if (!rows[next]) return;
  event.preventDefault();
  rows[next].focus({ preventScroll: true });
  rows[next].scrollIntoView({ block: "nearest" });
}

// Each presentation keeps its own reading position. ResizeObserver covers
// streaming, async Markdown, composer growth and re-showing a hidden tab.
export function Transcript(props) {
  let viewport, content, observer, followTop;
  const [find, setFind] = createSignal(null);
  const [paused, setPaused] = createSignal(false);
  function latest() {
    setPaused(false);
    if (viewport?.clientHeight) {
      viewport.scrollTop = props.empty ? 0 : viewport.scrollHeight;
      followTop = viewport.scrollTop;
    }
  }
  function track() {
    // Appends may arrive before the scroll event from Jump to latest.
    if (props.empty || !viewport.clientHeight || (!paused() && viewport.scrollTop === followTop)) return;
    setPaused(viewport.scrollHeight - viewport.clientHeight - viewport.scrollTop > 24);
  }
  function jump(turn) {
    props.jump(turn);
    // Closing Prompts resizes the viewport. Track the jump before auto-follow runs.
    onSettled(track);
  }
  createEffect(() => [sessionTarget(props.snapshot), props.empty], ([target, empty], previous) => {
    if (!previous || target !== previous[0] || empty !== previous[1]) latest();
  });
  onSettled(() => {
    observer = new ResizeObserver(() => {
      if (!viewport.clientHeight || props.empty) return;
      if (!paused()) latest();
      else if (viewport.scrollHeight <= viewport.clientHeight) setPaused(false);
    });
    observer.observe(content);
    observer.observe(viewport);
  });
  onCleanup(() => observer?.disconnect());
  return <div class="transcript-viewport">
    <TranscriptFind collapsible title="conversation" active={props.active} scope={sessionTarget(props.snapshot)}
      snapshot={props.snapshot} jump={props.jump && jump} recallPrompt={props.recallPrompt}
      viewport={() => viewport} register={props.registerFind} find={find()} onFind={setFind} onReveal={track} />
    <div class={props.class} ref={element => { viewport = element; }} tabindex="0"
      role="region" aria-label="Conversation" onScroll={track}>
      <div class={props.contentClass} ref={element => { content = element; }}>{props.children}</div>
    </div>
    <Show when={paused()}>
      <button type="button" class="jump-latest" onClick={() => { latest(); viewport.focus({ preventScroll: true }); }}>
        Jump to latest ↓
      </button>
    </Show>
  </div>;
}

export function NavigatorSearch(props) {
  let input;
  function clear() {
    props.onInput("");
    input.focus();
  }
  return (
    <div class="navigator-search">
      <Icon name="search" size={13} />
      <input
        ref={element => { input = element; }}
        value={props.value}
        onKeyDown={event => {
          if (event.key === "Escape" && !event.isComposing && props.value) {
            event.preventDefault();
            clear();
          }
        }}
        onInput={event => props.onInput(event.currentTarget.value)}
        placeholder={props.placeholder || "Search"}
        aria-label={props.placeholder || "Search"}
      />
      <Show when={props.value}>
        <button
          type="button"
          class="search-clear"
          onClick={clear}
          aria-label="Clear search"
        >
          <Icon name="close" size={12} />
        </button>
      </Show>
    </div>
  );
}

// On short screens Command Center scrolls as a whole.
export function resultViewport(list) {
  return getComputedStyle(list).overflowY === "visible" ? list.closest("dialog") || list : list;
}

// Keep the action at the same reading position even if a pin was added above it.
export function resultPosition(list, button) {
  const viewport = resultViewport(list);
  return { scroll: viewport.scrollTop, offset: button.getBoundingClientRect().top - viewport.getBoundingClientRect().top };
}

export function restoreResult(list, point) {
  const viewport = resultViewport(list);
  const button = list.querySelector("button[data-inspected]:enabled");
  if (!button) {
    viewport.scrollTop = point.scroll;
    list.parentElement.querySelector(".navigator-search input")?.focus();
    return false;
  }
  const delta = button.getBoundingClientRect().top - viewport.getBoundingClientRect().top - point.offset;
  viewport.scrollTop += delta;
  button.focus({ preventScroll: true });
  button.scrollIntoView({ block: "nearest" });
  return true;
}

export function ResultPages(props) {
  const page = () => props.page;
  return <Show when={page().last > 0}>
    <div class="result-pages" role="group" aria-label={props.label}>
      <button class="quiet" disabled={!page().index} onClick={() => props.go(page().index - 1)}
        aria-label="Previous page">Prev</button>
      <span role="status">{page().start + 1}–{page().start + page().rows.length} of {page().total}</span>
      <button class="quiet" disabled={page().index === page().last} onClick={() => props.go(page().index + 1)}
        aria-label="Next page">Next</button>
    </div>
  </Show>;
}

export function Machines(props) {
  const rows = createMemo(() => {
    const all = [...props.targets];
    if (props.local) all.unshift({ id: "local", label: "Local", files: props.local.files, git: props.local.git_read });
    return all;
  });
  return <>
    <p>Choose where to browse. The Agent and its tools stay on the current owner.</p>
    <For each={rows()}>{target => {
      const expired = () => target.expires_at != null && target.expires_at <= props.now;
      const pins = createMemo(() => props.pins.filter(id => {
        const view = props.pin(id);
        return view?.snapshot && !view.delegated && (view.remote
          ? target.agents && view.remoteTargetId === target.id : target.id === "local");
      }));
      const permissions = () => [target.files && "Files", target.git && "Git", target.agents && "Agents"].filter(Boolean).join(" · ");
      return <section class="machine">
        <div><strong>{target.label}</strong> {props.selected === target.id ? "· Current view" : ""}</div>
        <span>{permissions() || "No views granted"}
          <Show when={target.expires_at != null}> · {expired() ? "Expired" : "Read only · expires " + new Date(target.expires_at / 1000).toLocaleString()}</Show>
        </span>
        <div class="machine-actions">
          <button class="quiet" disabled={expired() || !(target.files || target.git) || props.selected === target.id}
            onClick={() => { props.close(); void props.select(target.id); }}>Use view</button>
          <Show when={target.agents}>
            <button class="quiet" disabled={expired()} onClick={() => { props.close(); props.agents(target.id); }}>Browse Agents</button>
          </Show>
          <For each={pins()}>{id =>
            <Show when={props.pin(id)?.snapshot}>{data =>
              <button class="quiet" disabled={expired()} aria-description={target.label} onClick={() => props.visitPin(id)}>
                Go to {[data().title || "Untitled", data().branch_name, props.inspections.get(id)?.hint, "Read only"].filter(Boolean).join(" · ")}
              </button>
            }</Show>
          }</For>
          <For each={props.documents.filter(doc => doc.data && !doc.delegated && (doc.remoteTargetId || "local") === target.id)}>{doc =>
            <button class="quiet" disabled={expired()} onClick={() => { props.close(); props.activate(doc.id); }}>Go to {props.labels.get(doc.id)}</button>
          }</For>
        </div>
      </section>;
    }}</For>
    <Show when={!rows().length}><div class="navigator-empty">No machine views available.</div></Show>
  </>;
}

// The lower navigator is independent of the session library and editor.
export function DockDivider(props) {
  const [share, setShare] = createSignal(60);
  function resize(element, value) {
    const next = Math.max(25, Math.min(75, Math.round(value)));
    element.parentElement.style.setProperty("--library-share", next + "%");
    setShare(next);
  }
  return <div class="dock-divider" role="separator" aria-label="Resize navigators" aria-orientation="horizontal"
    tabindex="0" aria-valuenow={share()} aria-valuemin="25" aria-valuemax="75" hidden={props.hidden}
    title="Resize navigators · Drag or use ↑ and ↓"
    onPointerDown={event => event.currentTarget.setPointerCapture(event.pointerId)}
    onPointerMove={event => {
      const element = event.currentTarget;
      if (!element.hasPointerCapture(event.pointerId)) return;
      const bounds = element.parentElement.getBoundingClientRect();
      resize(element, 100 * (event.clientY - bounds.top) / bounds.height);
    }}
    onKeyDown={event => {
      const value = { ArrowUp: share() - 5, ArrowDown: share() + 5, Home: 25, End: 75 }[event.key];
      if (value === undefined) return;
      event.preventDefault();
      resize(event.currentTarget, value);
    }} />;
}

function FamilyActivity(props) {
  const family = props.family;
  const pageSize = 8;
  const [selection, setSelection] = createSignal(null);
  const [page, setPage] = createSignal(0);
  const [missed, setMissed] = createSignal(false);
  const descendants = createMemo(() => family.rows().filter(row => row.descendant));
  const mode = () => selection() || (descendants().length ? "descendants" : "self");
  const rows = createMemo(() => mode() === "family" ? family.rows() : mode() === "descendants" ? descendants() : []);
  const visible = createMemo(() => resultPage(rows(), page(), pageSize));
  const refreshing = () => ["loading", "refreshing"].includes(family.status());
  const matches = (row, point) => currentBranch(point?.target, row.session, row.branch);
  let scope, refresh;
  function choose(next) {
    setSelection(next);
    setPage(0);
    setMissed(false);
  }
  createEffect(family.origin, () => choose(null));
  createEffect(family.restore, point => {
    if (!point) return;
    const candidates = point.mode === "family" ? family.rows() : descendants();
    const index = candidates.findIndex(row => matches(row, point));
    setSelection(point.mode);
    setPage(index < 0 ? point.page : Math.floor(index / pageSize));
    onSettled(() => {
      const list = props.viewport();
      if (point !== family.restore() || !list?.isConnected) return;
      const restored = restoreResult(list, point);
      setMissed(!restored);
      if (!restored) (scope?.isConnected ? scope : refresh)?.focus();
      family.restored();
    });
  });
  function inspect(row, button) {
    family.inspect(row, { from: "activity", mode: mode(), page: visible().index,
      ...resultPosition(props.viewport(), button) });
  }
  return <Show when={family.origin()}>
    <section class="activity-family" aria-label="Agent family">
      <div class="family-controls">
        <Show when={family.rows().length} fallback={<strong>This Agent</strong>}>
          <select aria-label="Activity scope" ref={element => { scope = element; }} value={mode()}
            onChange={event => choose(event.currentTarget.value)}>
            <option value="self">This Agent</option>
            <option value="descendants" disabled={!descendants().length}>With descendants</option>
            <option value="family">Entire family</option>
          </select>
        </Show>
        <button type="button" class="quiet" ref={element => { refresh = element; }}
          disabled={refreshing()} onClick={() => family.refresh()}>
          <Icon name="refresh" size={13} />{refreshing() ? "Refreshing…" : "Refresh family"}
        </button>
      </div>
      <Show when={family.status() === "unavailable"}>
        <p role="status">Could not refresh. Showing the last available records.</p>
      </Show>
      <Show when={missed()}><p role="status">That branch is no longer in this scope.</p></Show>
      <Show when={rows().length}>
        <p>Recorded delegations · {rows().length} related {rows().length === 1 ? "branch" : "branches"}. Inspect opens a read-only view.</p>
        <ResultPages page={visible()} label="Family branches" go={setPage} />
        <div class="family-list" onKeyDown={event => navigateRows(event, ".family-member")}>
          <For each={visible().rows} keyed={row => JSON.stringify([row.session.id, row.branch.id])}>{row => {
            const pin = createMemo(() => family.pin(row()));
            const report = createMemo(() => sessionReport(pin()?.snapshot?.turns));
            const via = () => row().via;
            return <button type="button" class="family-member" style={{ "--family-depth": Math.min(row().depth, 5) }}
              data-inspected={matches(row(), family.restore()) ? "" : undefined}
              onClick={event => inspect(row(), event.currentTarget)}>
              <span>
                <small>{row().relation}
                  <Show when={row().session.parent?.state}>{state => " · " + state()}</Show>
                </small>
                <strong><bdi>{row().session.title || "Untitled"}</bdi> / <bdi>{row().branch.name}</bdi></strong>
                <Show when={via()}>{parent =>
                  <small>From <bdi>{parent().session.title || "Untitled"}</bdi> / <bdi>{parent().branch.name}</bdi></small>
                }</Show>
                <Show when={report()}>{update =>
                  <small>Open report · {update().done} of {update().tasks.length} done</small>
                }</Show>
              </span>
              <span>{pin() ? "Go to tab" : "Inspect"} ↗</span>
            </button>;
          }}</For>
        </div>
      </Show>
    </section>
  </Show>;
}

export function ActivityNavigator(props) {
  let viewport;
  const [problems, setProblems] = createSignal(false);
  const history = createMemo(() => activityHistory(props.snapshot?.turns, problems()));
  const report = createMemo(() => props.dashboard && sessionReport(props.snapshot?.turns));
  const pendingTools = createMemo(() => props.showTools && !props.readonly ? props.snapshot?.pending?.tool_records : null);
  const nowTools = createMemo(() => pendingTools() ? activityNowTools(pendingTools()) : []);
  const scope = createMemo(() => sessionTarget(props.snapshot));
  function Tools(list) {
    const numbers = createMemo(() => toolCallNumbers(list.turn?.tool_records));
    const key = record => numbers().get(record.call?.id)
      ? JSON.stringify([scope(), list.turn.run_id, list.turn.id, record.call.id]) : record;
    return <For each={list.records} keyed={key}>{tool => {
      const state = createMemo(() => toolPresentation(tool()));
      const label = () => [toolRecordLabel(tool()), state().status, tool().execution_site].filter(Boolean).join(" · ");
      const id = tool().call?.id;
      if (numbers().get(id)) {
        return <button type="button" class={"activity-tool " + state().tone} data-activity-call={id}
          title={"Show in conversation · " + label()} onClick={() => props.jump(list.turn, id)}>
          Call {numbers().get(id)} · {label()} ↗
        </button>;
      }
      return <span class={"activity-tool " + state().tone} title={label()}>{label()}</span>;
    }}</For>;
  }
  return <div class="navigator activity-log" ref={element => { viewport = element; }}>
    <div class="navigator-caption">
      <span>{props.readonly ? "Read-only · " + (props.snapshot?.title || "Agent") :
          props.snapshot?.pending || props.snapshot?.saved || props.snapshot?.turns?.length ? "Now · " + activityState(props.snapshot, props.account, props.showTools) : "Now"}</span>
      <Show when={props.dashboard && props.snapshot}>
        <button type="button" class="quiet navigator-status" onClick={() => props.dashboard()}>
          Dashboard<Show when={report()}>{update => " · " + update().done + " of " + update().tasks.length + " done"}</Show>
        </button>
      </Show>
    </div>
    <Show when={!props.readonly && (props.snapshot?.pending || props.snapshot?.saved || props.snapshot?.turns?.length)}>
      <div class="activity-turn activity-now" onKeyDown={navigateRows}>
        <button class="activity-item" type="button" onClick={() => props.jump(props.dashboard ? props.snapshot?.pending : null)}>
          <strong>{props.snapshot?.saved?.title || "Agent"}<Show when={props.dashboard && props.snapshot?.pending}> · View prompt ↗</Show></strong>
          <span>{props.snapshot?.pending?.prompt || props.snapshot?.model || "Open conversation"}</span>
          <Show when={!props.dashboard && nowTools().length}><Tools records={nowTools()} /></Show>
        </button>
        <Show when={props.dashboard && nowTools().length}>
          <Show when={pendingTools()?.length > nowTools().length}>
            <p class="activity-coverage">{nowTools().length} of {pendingTools()?.length} calls · Running calls and issues first. See all in Conversation.</p>
          </Show>
          <Tools records={nowTools()} turn={props.snapshot?.pending} />
        </Show>
      </div>
    </Show>
    <Show when={props.showTools && props.dashboard && !props.readonly && props.snapshot}>
      <p class="activity-coverage">Turn and tool history only. Background jobs and waits aren’t shown.</p>
    </Show>
    <Show when={props.family}><FamilyActivity family={props.family} viewport={() => viewport} /></Show>
    <Show when={props.snapshot} fallback={<div class="navigator-empty">History unavailable for this view.</div>}>
      <Show when={props.snapshot.turns?.length || props.snapshot.omitted_turns} fallback={
        <Show when={!props.snapshot.pending}><div class="navigator-empty">No activity yet.</div></Show>
      }>
        <div class="navigator-toolbar">
          <Show when={props.family}><strong>This Agent’s history</strong></Show>
          <div class="segmented" role="group" aria-label="Recent turns">
            <button type="button" class={problems() ? "" : "active"} aria-pressed={String(!problems())}
              onClick={() => setProblems(false)}>All turns</button>
            <button type="button" class={problems() ? "active" : ""} aria-pressed={String(problems())}
              onClick={() => setProblems(true)}>Problems</button>
          </div>
        </div>
        <div class="tree-list" onKeyDown={navigateRows}>
          <Show when={history().rows.length} fallback={<div class="navigator-empty">
            {problems() ? "No problems in recent turns." : "No recorded turns in this conversation."}
          </div>}>
            <For each={history().rows} keyed={row => Number.isSafeInteger(row.turn.id) ? row.turn.id : row.turn}>{row =>
              <div class="activity-turn">
                <button class="activity-item" type="button" data-activity-index={row().index} onClick={() => props.jump(row().turn)}>
                  <Show when={!props.readonly}><strong>{row().turn.prompt || "Turn"}</strong></Show>
                  <span>{Number.isSafeInteger(row().turn.id) ? "Turn " + row().turn.id + " · " : "Turn · "}
                    {row().turn.needs_reconciliation ? "Needs inspection" : row().turn.outcome || "Recorded"}</span>
                  <Show when={props.showTools && !props.readonly && !props.dashboard}><Tools records={row().tools} /></Show>
                </button>
                <Show when={props.showTools && !props.readonly && props.dashboard}>
                  <Tools records={row().tools} turn={row().turn} />
                </Show>
              </div>
            }</For>
          </Show>
          <Show when={history().omitted || props.snapshot?.omitted_turns}>
            <div class="navigator-empty">Earlier history omitted from this view.</div>
          </Show>
        </div>
      </Show>
    </Show>
  </div>;
}

export function RevealButton(props) {
  const label = () => props.kind === "file" ? "Reveal in Files" : "Reveal in Git";
  return <button class="quiet reveal-document" type="button" disabled={!props.available}
    aria-label={label()} title={props.available ? label() : "Original view or exact inventory row unavailable"}
    onClick={() => props.reveal(props.id)}>Reveal</button>;
}
