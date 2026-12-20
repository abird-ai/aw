import { batch, createEffect, createMemo, createSignal, For, on, onCleanup, onMount, Show, untrack } from "solid-js";
import { render } from "solid-js/web";
import { api, workspaceAction } from "./api.js";
import { renderMarkdown } from "./markdown.js";
import { Icon } from "./icons.jsx";
import { toolPresentation } from "./tool-presentation.js";
import { AgentViewPanel } from "./agent-view-panel.jsx";
import { AGENT_VIEW_LIMITS, createAgentViews } from "./agent-views.js";
import { discoverRemoteAgents, remoteAgentReader } from "./remote-agent-views.js";
import { createWorkspaceViews } from "./workspace-views.js";
import {
  createAgentDocking, createDelegatedSurfaceDocking, createDocumentDocking,
  takeAgentDockTicket, takeDelegatedSurfaceDockTicket, takeDocumentDockTicket,
} from "./document-docking.js";
import { applyThemePreference, finishBoot } from "./theme.js";
import { BuildLayout, TerminalPane } from "./terminal-layout.jsx";

let codeSurfaceModule = null;
let codeSurfaceLoad = null;
async function preloadCodeSurfaces() {
  if (codeSurfaceModule) return codeSurfaceModule;
  codeSurfaceLoad ||= import("./code-surface.jsx")
    .then(module => codeSurfaceModule = module)
    .catch(error => { codeSurfaceLoad = null; throw error; });
  return codeSurfaceLoad;
}
function CodeFile(props) {
  const Component = codeSurfaceModule?.CodeFile;
  return Component ? <Component {...props} /> : null;
}
function CodeDiff(props) {
  const Component = codeSurfaceModule?.CodeDiff;
  return Component ? <Component {...props} /> : null;
}
import { createTurnInput } from "./steering.js";
import { TurnQuestions } from "./questions.jsx";
import { createSideQuestion, sideCommand, SideQuestion } from "./side-question.jsx";
import { createToolApproval, ToolApproval } from "./tool-approval.jsx";
import { downloadAttachment, encodeAttachment, PromptAttachments, preservePromptNumbers, readAnswerSchema, StructuredAnswerReceipt } from "./prompt-attachments.jsx";
import { acceptDelta, acceptSnapshot, accountChoices, canSend, MAX_INPUT_PARTS, MAX_MEDIA_BYTES, canSteerText, canAnswerQuestion, turnQuestionCalls, pendingSteerTarget, followupResumeTarget, followupInspectionTarget, pendingCancelTarget, sessionBusy, draftTargetChanged, isSubmitKey, needsDraftPublicationConsent, submission, toolRecordLabel, promptReceiptStorageKey, restorePromptId, confirmedPromptReceipt, canRetryPrompt } from "../model.js";
import "./styles.css";

const MARK = "/abird-round-trip-mark.svg";

function Mark() {
  return <img src={MARK} alt="" aria-hidden="true" />;
}

function Message(props) {
  const assistant = () => props.role === "assistant";
  return (
    <article class={"message " + props.role} aria-label={assistant() ? "Assistant" : "Your prompt"}>
      <div class="message-head">
        <strong>{assistant() ? "aw" : "You"}</strong>
        <Show when={props.outcome}><span>{props.outcome}</span></Show>
      </div>
      <Show when={assistant()} fallback={<div class="message-body">{props.text}</div>}>
        <Show when={props.showThinking && props.outcome === "streaming" && !String(props.text || "").trim()}>
          <div class="thinking-row">Thinking…</div>
        </Show>
        <div class="message-body" innerHTML={renderMarkdown(props.text || "")} />
      </Show>
      <Show when={props.tools?.length}>
        <div class="tool-stack">
          <For each={props.tools}>
            {tool => {
              const state = () => toolPresentation(tool);
              return (
                <div class={"tool-row " + state().tone}>
                  <span class="tool-symbol" aria-hidden="true">{state().symbol}</span>
                  <div class="tool-label">
                    <Show when={props.showTools !== false} fallback={<>tool {toolRecordLabel(tool)} · {state().status} · hidden</>}>
                      {toolRecordLabel(tool)}<span class="tool-status"> · {state().status}</span>
                      <Show when={props.commandOutput && tool.call?.name === "bash" && typeof tool.output?.content === "string" && tool.output.content}>
                        {output => <details class="command-output">
                          <summary>Command output{(tool.output.truncated || output().length > 8192) && " (truncated)"}</summary>
                          <pre dir="auto">{output().slice(0, 8192)}</pre>
                        </details>}
                      </Show>
                    </Show>
                  </div>
                </div>
              );
            }}
          </For>
        </div>
      </Show>
    </article>
  );
}

function ContextCard(props) {
  return (
    <details class="context-card">
      <summary>
        {props.block.kind === "compaction" ? "Compacted" : "Imported"} context ·{" "}
        {(props.block.sources || []).length} sources
      </summary>
      <div class="message-body" innerHTML={renderMarkdown(props.block.text || "")} />
    </details>
  );
}


function ResourceHeader(props) {
  const context = () => [
    ...(props.snapshot?.resources?.context || []),
    ...((props.snapshot?.context_blocks || []).map(block => {
      const count = (block.sources || []).length;
      return `${block.kind || "context"} · artifact ${block.artifact_id || "unknown"} · ${count} source${count === 1 ? "" : "s"}`;
    })),
  ];
  const skills = () => props.snapshot?.resources?.skills || [];
  return (
    <Show when={context().length || skills().length}>
      <section class="agent-resources" aria-label="Loaded Agent resources">
        <Show when={context().length}>
          <div class="resource-section"><strong>Context</strong>
            <For each={context()}>{item => <span>{item}</span>}</For>
          </div>
        </Show>
        <Show when={skills().length}>
          <div class="resource-section"><strong>Skills</strong>
            <For each={skills()}>{item => <span>{item}</span>}</For>
          </div>
        </Show>
      </section>
    </Show>
  );
}

function statusValue(item, snapshot) {
  if (!snapshot) return "";
  switch (item) {
    case "model": return snapshot.model || "";
    case "profile": return snapshot.profile || "";
    case "agent": return snapshot.saved?.title || "Agent";
    case "branch": return snapshot.saved?.branch_name || "";
    case "tools": return snapshot.tools?.length ? `${snapshot.tools.length} tools` : "tools off";
    case "session": return snapshot.saved?.session_id || "";
    case "state": return sessionBusy(snapshot) ? "running" : snapshot.needs_reconciliation ? "inspect" : "ready";
    default: return "";
  }
}

function AgentStatus(props) {
  const items = () => {
    const seen = new Set();
    return (props.ui?.status_lines || [])
      .flatMap(line => [...(line.items || []), ...(line.right_items || [])])
      .filter(item => {
        if (seen.has(item) || !statusValue(item, props.snapshot)) return false;
        seen.add(item);
        return true;
      });
  };
  return <Show when={items().length}><div class="browser-agent-status"><For each={items()}>{item => <span>{statusValue(item, props.snapshot)}</span>}</For></div></Show>;
}

function basename(path = "") {
  const parts = String(path).split("/").filter(Boolean);
  return parts.at(-1) || path || "";
}

function dirname(path = "") {
  const parts = String(path).split("/").filter(Boolean);
  return parts.length > 1 ? parts.slice(0, -1).join("/") : "";
}

function isTreeNoise(path = "") {
  return String(path).split("/").some(part =>
    [".git", "target", "node_modules", ".direnv", ".next", ".cache", "__pycache__"].includes(part)
  );
}

function ViewToggle(props) {
  return (
    <div class="view-toggle" role="group" aria-label="View style">
      <button
        class={props.value === "tree" ? "active" : ""}
        onClick={() => props.onChange("tree")}
        title="Tree view"
        aria-label="Tree view"
      >
        <Icon name="tree" size={13} />
      </button>
      <button
        class={props.value === "list" ? "active" : ""}
        onClick={() => props.onChange("list")}
        title="List view"
        aria-label="List view"
      >
        <Icon name="list" size={13} />
      </button>
    </div>
  );
}

function NavigatorSearch(props) {
  return (
    <label class="navigator-search">
      <Icon name="search" size={13} />
      <input
        value={props.value}
        onInput={event => props.onInput(event.currentTarget.value)}
        placeholder={props.placeholder || "Search"}
        aria-label={props.placeholder || "Search"}
      />
      <Show when={props.value}>
        <button
          type="button"
          class="search-clear"
          onClick={() => props.onInput("")}
          aria-label="Clear search"
        >
          <Icon name="close" size={12} />
        </button>
      </Show>
    </label>
  );
}

function CommandBar(props) {
  const categories = [
    [">", "Actions"], ["!", "Windows"], ["@", "Files"], ["#", "Sessions"],
    ["$", "Terminals"], ["/", "Commands"], ["&", "Agents"],
  ];
  const [query, setQuery] = createSignal("");
  const [open, setOpen] = createSignal(false);
  const [files, setFiles] = createSignal({ state: "idle", entries: [] });
  // undefined awaits a new nonempty query's first match; null is deliberately
  // unarmed (blank query or a removed target); a string pins an actual row.
  const [selectedKey, setSelectedKey] = createSignal(null);
  let input;
  let dialog;
  let launcher;
  let invokingFocus;
  let timer;
  let request = {};
  let searchAbort;
  let fileSearchContainer = null;

  const parsed = createMemo(() => {
    const value = query().trimStart();
    const category = categories.find(([prefix]) => value.startsWith(prefix))?.[0] || "";
    return { category, body: (category ? value.slice(1) : value).trimStart() };
  });

  const commands = () => [
    { key: "new", label: "New Agent", meta: "Action", icon: "plus", target: "chat", run: props.newChat },
    { key: "chat", label: "Go to Agent", meta: "View", icon: "chat", target: "chat", run: props.chat },
    { key: "sessions", label: "Show Sessions", meta: "Explorer", icon: "tree", target: "nav", run: () => props.nav("sessions") },
    ...(props.workspaceEnabled ? [
      { key: "files", label: "Show Files", meta: "Explorer", icon: "file", target: "nav", run: () => props.nav("files") },
      { key: "git", label: "Show Git", meta: "Explorer", icon: "git", target: "nav", run: () => props.nav("git") },
    ] : []),
    { key: "settings", label: "Open Settings", meta: "Action", icon: "settings", target: "settings", run: props.settings },
  ];

  createEffect(() => {
    const { category, body } = parsed();
    const value = body.trim();
    props.workspaceToken;
    clearTimeout(timer);
    searchAbort?.abort();
    const token = request = {};
    if (!open() || !props.workspaceEnabled || value.length < 2 || (category && category !== "@")) {
      setFiles({ state: "idle", entries: [] });
      return;
    }
    try { fileSearchContainer ||= untrack(() => props.fileSearchContainer()); }
    catch (error) { setFiles({ state: "error", entries: [], error: error.message }); return; }
    searchAbort = new AbortController();
    const signal = searchAbort.signal;
    setFiles({ state: "loading", entries: [] });
    timer = setTimeout(async () => {
      try {
        const result = await props.searchFiles(fileSearchContainer, value, { signal });
        if (token === request) setFiles({ state: "ready", entries: result.entries || [] });
      } catch (error) {
        if (token === request) setFiles({ state: "error", entries: [], error: error.message });
      }
    }, 120);
  });

  const items = createMemo(() => {
    const { category, body } = parsed();
    const needle = body.trim().toLowerCase();
    const match = value => !needle || String(value).toLowerCase().includes(needle);
    const includes = prefix => !category || category === prefix;
    const result = includes(">") ? commands().filter(item => match(item.label)) : [];

    if (includes("!")) {
      for (const tab of props.tabs || []) {
        if (match(tab.title) || match(tab.path || "")) {
          result.push({
            key: "tab:" + tab.id,
            label: tab.title,
            meta: "Window · " + (tab.path || "Agent"),
            icon: tab.kind === "chat" || tab.kind === "agent-view" ? "chat"
              : tab.kind === "review" || tab.kind === "git-container" ? "git"
              : tab.kind === "build-layout" ? "command" : "file",
            target: tab.id === "chat" ? "chat" : "tab",
            run: () => props.activateTab(tab.id),
          });
        }
      }
    }
    if (includes("#")) {
      for (const session of props.sessions || []) {
        for (const branch of session.branches || []) {
          if (!match(session.title) && !match(session.directory) && !match(branch.name)) continue;
          result.push({
            key: "session:" + session.id + ":" + branch.id,
            label: session.title || "Untitled",
            meta: "Session · " + branch.name + (session.shared ? " · shared" : ""),
            icon: "chat",
            target: "chat",
            run: () => props.openSession(session.id, branch.name, Boolean(session.shared)),
          });
        }
      }
    }
    if (includes("&") && props.agent && match(props.agent.title)) {
      result.push({ key: "agent:chat", label: props.agent.title, meta: "Current Agent",
        icon: "chat", target: "chat", run: props.chat });
    }
    if (includes("@")) {
      for (const file of files().entries) {
        if (file.kind === "file") {
          result.push({
            key: "file:" + file.containerId + ":" + file.path,
            label: basename(file.path),
            meta: "File · " + (dirname(file.path) || "."),
            icon: "file",
            target: "tab",
            run: () => props.openFile(file.containerId, file.path),
          });
        }
      }
    }
    return result.slice(0, 60);
  });

  // A blank palette is for browsing. Opening it must never arm an effectful
  // first row; arrows or a click deliberately select one.
  createEffect(on(query, () => setSelectedKey(parsed().body.trim() ? undefined : null)));
  createEffect(() => {
    const rows = items();
    const key = selectedKey();
    if (key === undefined && rows.length) setSelectedKey(rows[0].key);
    else if (typeof key === "string" && !rows.some(item => item.key === key)) setSelectedKey(null);
  });
  const selected = createMemo(() => {
    const index = items().findIndex(item => item.key === selectedKey());
    return index < 0 ? null : index;
  });
  createEffect(() => {
    const index = selected();
    if (index !== null) queueMicrotask(() =>
      dialog?.querySelector(`#command-option-${index}`)?.scrollIntoView({ block: "nearest" }));
  });

  const status = createMemo(() => {
    const { category, body } = parsed();
    if (category === "$") return "Terminals are available in the native workspace.";
    if (category === "/") return "Slash commands are available in the native app.";
    if (category === "@" && !props.workspaceEnabled) return "File browsing is unavailable for this owner.";
    if (!category || category === "@") {
      if (files().state === "loading") return "Searching files…";
      if (files().state === "error") return files().error || "File search unavailable. Change the query to try again.";
      if (category === "@" && body.trim().length < 2) return "Type at least two characters to search files.";
    }
    return items().length ? "" : "No matches";
  });

  function show() {
    if (open()) { input?.focus(); return; }
    const element = document.activeElement;
    invokingFocus = { element };
    if (element instanceof HTMLTextAreaElement || element instanceof HTMLInputElement) {
      invokingFocus.selection = [element.selectionStart, element.selectionEnd, element.selectionDirection];
    }
    setQuery("");
    fileSearchContainer = null;
    setSelectedKey(null);
    setOpen(true);
  }

  function close() {
    clearTimeout(timer);
    request = {};
    searchAbort?.abort();
    dialog?.close();
    setOpen(false);
    const { element, selection } = invokingFocus || {};
    if (element?.isConnected) {
      element.focus({ preventScroll: true });
      if (selection && selection[0] !== null) element.setSelectionRange(...selection);
    } else launcher?.focus({ preventScroll: true });
  }

  async function choose(index = selected()) {
    if (index === null) return;
    const item = items()[index];
    if (!item) return;
    close();
    const origin = document.activeElement;
    const succeeded = await item.run();
    // A slow read must not take focus from a control the user chose meanwhile.
    const focusUnchanged = document.activeElement === origin ||
      (!origin?.isConnected && document.activeElement === document.body);
    if (succeeded !== false && !open() && focusUnchanged) props.focusSurface(item.target);
  }

  function category(prefix) {
    setQuery((parsed().category === prefix ? "" : prefix) + parsed().body);
    input?.focus();
  }

  function onKeyDown(event) {
    if (event.isComposing) return;
    if (event.key === "ArrowDown" || event.key === "ArrowUp") {
      event.preventDefault();
      const length = items().length;
      const forward = event.key === "ArrowDown";
      const value = selected();
      const next = value === null ? (forward ? 0 : length - 1) :
        (value + (forward ? 1 : -1) + length) % length;
      setSelectedKey(length ? items()[next].key : null);
    } else if (event.key === "Enter") {
      event.preventDefault();
      void choose();
    }
  }

  function globalKey(event) {
    if (event.defaultPrevented || event.isComposing || event.altKey) return;
    const modifier = event.ctrlKey || event.metaKey;
    const key = event.key.toLowerCase();
    if ((key === "f1" && !modifier && !event.shiftKey) ||
        (modifier && ((key === "p" && event.shiftKey) || (key === "k" && !event.shiftKey)))) {
      // Settings and other modal inputs own their keyboard interaction.
      if (document.querySelector('[aria-modal="true"]') && !open()) return;
      event.preventDefault();
      show();
    }
  }

  onMount(() => window.addEventListener("keydown", globalKey));
  onCleanup(() => {
    clearTimeout(timer);
    request = {};
    searchAbort?.abort();
    window.removeEventListener("keydown", globalKey);
  });

  return (
    <>
      <button class={props.compact ? "palette-launcher" : "command-bar"} ref={launcher} onClick={show}
        aria-haspopup="dialog" aria-expanded={open()} aria-label="Open Command Palette"
        title={props.compact ? "Command Palette · Ctrl+Shift+P / F1" : undefined}>
        <Icon name="search" size={14} />
        <Show when={!props.compact}>
          <span class="command-label">Search or run a command…</span><kbd>Ctrl K</kbd>
        </Show>
      </button>
      <Show when={open()}>
        <dialog class="command-palette" aria-modal="true" aria-labelledby="command-title"
          ref={element => {
            dialog = element;
            queueMicrotask(() => {
              if (!element.isConnected || !open()) return;
              element.showModal();
              input?.focus();
            });
          }}
          onCancel={event => { event.preventDefault(); close(); }}
          onKeyDown={event => {
            if (event.key !== "Tab" || event.ctrlKey || event.metaKey || event.altKey) return;
            const controls = [...event.currentTarget.querySelectorAll('button:not(:disabled), input:not(:disabled)')];
            const first = controls[0];
            const last = controls.at(-1);
            if ((event.shiftKey && event.target === first) || (!event.shiftKey && event.target === last)) {
              event.preventDefault();
              (event.shiftKey ? last : first)?.focus();
            }
          }}
          onClick={event => {
            if (event.target !== event.currentTarget) return;
            const bounds = event.currentTarget.getBoundingClientRect();
            if (event.clientX < bounds.left || event.clientX > bounds.right || event.clientY < bounds.top || event.clientY > bounds.bottom) close();
          }}>
          <header class="command-palette-head"><h2 id="command-title">Command Palette</h2>
            <button class="icon-button" onClick={close} aria-label="Close Command Palette"><Icon name="close" size={14} /></button>
          </header>
          <div class="command-search"><Icon name="search" size={16} />
            <input ref={input} value={query()} onInput={event => setQuery(event.currentTarget.value)} onKeyDown={onKeyDown}
              role="combobox" aria-label="Search commands and resources" aria-autocomplete="list" aria-expanded="true"
              aria-controls="command-results" aria-activedescendant={selected() === null ? undefined : `command-option-${selected()}`}
              placeholder="Search, or type a category prefix…" autocomplete="off" spellcheck={false} />
          </div>
          <div class="command-categories" role="group" aria-label="Search category">
            <button aria-pressed={!parsed().category} onClick={() => { setQuery(parsed().body); input?.focus(); }}>All</button>
            <For each={categories}>{([prefix, label]) =>
              <button aria-pressed={parsed().category === prefix} onClick={() => category(prefix)}><span>{prefix}</span> {label}</button>
            }</For>
          </div>
          <div class="command-menu" id="command-results" role="listbox" aria-label="Command Palette results" aria-busy={files().state === "loading"}>
            <For each={items()}>{(item, index) => (
              <div id={`command-option-${index()}`} role="option" aria-selected={index() === selected()}
                class={index() === selected() ? "selected" : ""}
                onMouseDown={event => event.preventDefault()} onClick={() => void choose(index())}>
                <Icon name={item.icon} size={14} /><span class="command-label">{item.label}</span><span class="command-meta">{item.meta}</span>
              </div>
            )}</For>
          </div>
          <Show when={status()}><div class="command-empty" role="status">{status()}</div></Show>
          <footer class="command-footer"><span>↑ ↓ choose · Enter open · Esc cancel</span><span>F1 · Ctrl Shift P</span></footer>
        </dialog>
      </Show>
    </>
  );
}

function SessionNavigator(props) {
  const [expanded, setExpanded] = createSignal(new Set());
  const [view, setView] = createSignal("tree");
  const [query, setQuery] = createSignal("");

  const filtered = createMemo(() => {
    const needle = query().trim().toLowerCase();
    if (!needle) return props.sessions;
    return (props.sessions || []).filter(session =>
      String(session.title || "").toLowerCase().includes(needle)
      || String(session.directory || "").toLowerCase().includes(needle)
      || (session.branches || []).some(branch => String(branch.name || "").toLowerCase().includes(needle))
    );
  });

  createEffect(() => {
    const current = props.snapshot?.saved?.session_id;
    if (current && !expanded().has(current)) {
      const next = new Set(expanded());
      next.add(current);
      setExpanded(next);
    }
  });

  function toggle(id) {
    const next = new Set(expanded());
    next.has(id) ? next.delete(id) : next.add(id);
    setExpanded(next);
  }

  return (
    <div class="navigator">
      <div class="navigator-toolbar">
        <NavigatorSearch value={query()} onInput={setQuery} placeholder="Search sessions" />
        <ViewToggle value={view()} onChange={setView} />
      </div>
      <div class="navigator-caption">Sessions</div>
      <Show
        when={view() === "tree"}
        fallback={
          <For each={filtered()}>
            {session => (
              <For each={session.branches || []}>
                {branch => {
                  const active = () =>
                    props.snapshot?.saved?.session_id === session.id
                    && (props.snapshot?.saved?.branch_id === branch.id
                      || props.snapshot?.saved?.branch_name === branch.name);
                  return (
                    <div class="session-branch-actions">
                    <button
                      class={"nav-row " + (active() ? "active" : "")}
                      onClick={() => props.openSession(session.id, branch.name, Boolean(session.shared))}
                      title={session.directory}
                    >
                      <Icon name="chat" size={13} />
                      <span class="nav-row-main">
                        <span class="nav-row-name">{session.title || "Untitled"}</span>
                        <span class="nav-row-detail">{branch.name}{session.shared ? " · shared" : ""}</span>
                      </span>
                    </button>
                    <button class="mini-icon nav-readonly" type="button" disabled={!props.canInspect || session.shared}
                      onClick={() => props.openReadonly(session, branch)}
                      aria-label={`Open read-only view of ${session.title || "Untitled"} · ${branch.name}`} title={session.shared ? "Read-only views of shared entries are unavailable." : "Open read-only view"}>View</button>
                    </div>
                  );
                }}
              </For>
            )}
          </For>
        }
      >
        <For each={filtered()}>
          {session => {
            const activeSession = () => props.snapshot?.saved?.session_id === session.id;
            const branches = () => session.branches || [];
            const open = () => expanded().has(session.id) || Boolean(query().trim());
            return (
              <>
                <button
                  class={"nav-row session-row " + (activeSession() ? "active-parent" : "")}
                  onClick={() => toggle(session.id)}
                  title={session.directory}
                >
                  <span class="chevron">
                    <Icon name={open() ? "chevronDown" : "chevronRight"} size={12} />
                  </span>
                  <Icon name="chat" size={13} />
                  <span class="nav-row-name">{session.title || "Untitled"}</span>
                  <Show when={session.shared}><span class="nav-row-shared">shared</span></Show>
                  <span class="nav-row-count">{branches().length}</span>
                </button>
                <Show when={open()}>
                  <For each={branches()}>
                    {branch => {
                      const active = () =>
                        activeSession()
                        && (props.snapshot?.saved?.branch_id === branch.id
                          || props.snapshot?.saved?.branch_name === branch.name);
                      return (
                        <div class="session-branch-actions">
                        <button
                          class={"nav-row branch-row " + (active() ? "active" : "")}
                          onClick={() => props.openSession(session.id, branch.name, Boolean(session.shared))}
                        >
                          <span class="tree-guide" />
                          <Icon name="branch" size={12} />
                          <span class="nav-row-name">{branch.name}</span>
                        </button>
                        <button class="mini-icon nav-readonly" type="button" disabled={!props.canInspect || session.shared}
                          onClick={() => props.openReadonly(session, branch)}
                          aria-label={`Open read-only view of ${session.title || "Untitled"} · ${branch.name}`} title={session.shared ? "Read-only views of shared entries are unavailable." : "Open read-only view"}>View</button>
                        </div>
                      );
                    }}
                  </For>
                </Show>
              </>
            );
          }}
        </For>
      </Show>
      <Show when={!filtered().length}>
        <div class="navigator-empty">{query() ? "No matching sessions" : "No saved sessions yet."}</div>
      </Show>
    </div>
  );
}

function sameEntries(left, right) {
  if (left === right) return true;
  if (!left || !right) return false;
  const keys = Object.keys(left);
  return keys.length === Object.keys(right).length && keys.every(key => left[key] === right[key]);
}

function FilesNavigator(props) {
  const listings = createMemo(() => props.state?.listings || {}, undefined, { equals: sameEntries });
  const nodes = createMemo(() => new Map(Object.entries(listings()).map(([path, result]) => [path, result.entries || []])));
  const expandedPaths = createMemo(() => props.state?.navigator.expanded || [""], undefined, { equals: sameEntries });
  const expanded = createMemo(() => new Set(expandedPaths()));
  const search = createMemo(() => props.state?.search);
  const view = createMemo(() => props.state?.navigator.view || "tree");
  const query = createMemo(() => props.state?.navigator.query || "");
  const searching = () => Boolean(query().trim() && props.state?.pending);
  const [appliedQuery, setAppliedQuery] = createSignal("");
  let timer;
  let request = {};

  function patch(value) {
    try { props.controller.patchNavigator(props.id, value); }
    catch (error) { props.fail(error.message); }
  }
  const setView = value => patch({ view: value });
  const setQuery = value => patch({ query: value });
  const setExpanded = value => patch({ expanded: [...value] });

  async function load(path = "", force = false) {
    if (!force && nodes().has(path)) return;
    await props.controller.loadNavigator(props.id, { op: "files", path });
  }

  onMount(() => { if (!props.passive) void load(""); });
  onCleanup(() => { request = {}; clearTimeout(timer); });

  createEffect(() => {
    const value = query().trim();
    clearTimeout(timer);
    const token = request = {};
    setAppliedQuery("");
    if (props.passive || !value) return;
    timer = setTimeout(async () => {
      const accepted = await props.controller.loadNavigator(props.id, { op: "file_search", query: value, limit: 120 });
      if (accepted && token === request) setAppliedQuery(value);
    }, 120);
  });

  async function toggle(entry) {
    if (entry.kind !== "directory") {
      if (entry.kind === "file") props.openFile(props.id, entry.path);
      return;
    }
    if (view() === "list" || query()) {
      await load(entry.path);
      return;
    }
    const next = new Set(expanded());
    if (next.has(entry.path)) {
      next.delete(entry.path);
      setExpanded(next);
    } else {
      next.add(entry.path);
      setExpanded(next);
      await load(entry.path);
    }
  }

  function treeRows(path = "", depth = 0, out = []) {
    for (const entry of nodes().get(path) || []) {
      if (isTreeNoise(entry.path)) continue;
      out.push({ entry, depth });
      if (entry.kind === "directory" && expanded().has(entry.path)) {
        treeRows(entry.path, depth + 1, out);
      }
    }
    return out;
  }

  const visible = createMemo(() => {
    if (query().trim()) {
      return (appliedQuery() === query().trim() ? search()?.entries || [] : [])
        .map(entry => ({ entry, depth: 0, search: true }));
    }
    if (view() === "tree") return treeRows("", 0, []);
    const seen = new Set();
    const rows = [];
    for (const entries of nodes().values()) {
      for (const entry of entries) {
        if (seen.has(entry.path) || isTreeNoise(entry.path)) continue;
        seen.add(entry.path);
        rows.push({ entry, depth: 0, search: false });
      }
    }
    rows.sort((a, b) => {
      if (a.entry.kind !== b.entry.kind) return a.entry.kind === "directory" ? -1 : 1;
      return a.entry.path.localeCompare(b.entry.path);
    });
    return rows;
  });
  const visibleByPath = createMemo(() => new Map(visible().map(row => [row.entry.path, row])));

  async function refreshFiles() {
    const originalQuery = query().trim();
    const accepted = await props.controller.refreshNavigator(props.id);
    if (accepted && originalQuery && query().trim() === originalQuery) setAppliedQuery(originalQuery);
    if (!originalQuery && !query().trim()) {
      for (const path of expanded()) {
        if (!props.state || props.state.unavailable) break;
        if (path) await load(path, true);
      }
    }
  }

  return (
    <div class={"navigator " + (props.passive ? "passive-navigator" : "")}>
      <Show when={!props.passive}>
        <div class="navigator-toolbar">
          <NavigatorSearch value={query()} onInput={setQuery} placeholder="Search files" />
          <ViewToggle value={view()} onChange={setView} />
          <button class="mini-icon" onClick={refreshFiles} title="Refresh files" aria-label="Refresh files">
            <Icon name="refresh" size={13} />
          </button>
        </div>
      </Show>
      <div class="navigator-caption">
        <span title={props.state?.label}>Files · {props.state?.label || "Unavailable"}</span>
        <Show when={searching()}><span class="navigator-status">searching…</span></Show>
      </div>
      <Show when={props.state?.error}><div class="navigator-empty" role="status">{props.state.error}</div></Show>
      <div class="tree-list">
        <For each={visible().map(row => row.entry.path)}>
          {path => {
            const row = () => visibleByPath().get(path);
            const entry = () => row()?.entry || { kind: "unavailable", path: "", name: "" };
            const directory = () => entry().kind === "directory";
            const open = () => directory() && expanded().has(path);
            const selected = () => props.activePath === path;
            return (
              <button
                class={"nav-row file-row " + (selected() ? "active" : "") + (directory() ? " directory" : "")}
                style={{ "--depth": String(row()?.depth || 0) }}
                onClick={() => toggle(entry())}
                title={entry().path}
              >
                <span class="tree-indent" />
                <span class="chevron">
                  <Show when={directory()}>
                    <Icon name={open() ? "chevronDown" : "chevronRight"} size={11} />
                  </Show>
                </span>
                <Icon name={directory() ? "folder" : "file"} size={13} />
                <span class="nav-row-main">
                  <span class="nav-row-name">{row()?.search || view() === "list" ? basename(entry().path) : entry().name}</span>
                  <Show when={row()?.search || view() === "list"}>
                    <span class="nav-row-detail">{dirname(entry().path)}</span>
                  </Show>
                </span>
              </button>
            );
          }}
        </For>
      </div>
      <Show when={!visible().length && !searching()}>
        <div class="navigator-empty">{query() ? "No matching files" : "This folder is empty."}</div>
      </Show>
    </div>
  );
}

function GitNavigator(props) {
  const mode = createMemo(() => props.state?.navigator.mode || "changes");
  const context = createMemo(() => props.state?.scope_id || "");
  const emptyInventory = { items: [] };
  const inventory = createMemo(() => props.state?.inventory || emptyInventory);
  const collapsedPaths = createMemo(() => props.state?.navigator.collapsed || [], undefined, { equals: sameEntries });
  const collapsed = createMemo(() => new Set(collapsedPaths()));
  const view = createMemo(() => props.state?.navigator.view || "tree");
  const query = createMemo(() => props.state?.navigator.query || "");
  const loading = () => Boolean(props.state?.pending);
  const unavailable = createMemo(() => Boolean(props.state?.unavailable));
  function patch(value) {
    try { props.controller.patchNavigator(props.id, value); }
    catch (error) { props.fail(error.message); }
  }
  const setMode = value => patch({ mode: value });
  const setView = value => patch({ view: value });
  const setQuery = value => patch({ query: value });
  const setCollapsed = value => patch({ collapsed: [...value] });

  const load = (nextMode = mode()) => props.controller.loadNavigator(props.id, { op: "git_list", mode: nextMode });

  createEffect(() => {
    const nextMode = mode();
    context();
    if (!props.passive && !untrack(unavailable)) void load(nextMode);
  });

  const items = createMemo(() => {
    const needle = query().trim().toLowerCase();
    const source = inventory().items || [];
    if (!needle) return source;
    return source.filter(item =>
      String(item.label || "").toLowerCase().includes(needle)
      || String(item.path || "").toLowerCase().includes(needle)
      || String(item.key || "").toLowerCase().includes(needle)
      || String(item.group || "").toLowerCase().includes(needle)
    );
  });

  const groups = createMemo(() => {
    if (mode() !== "changes") return [{ name: "", rows: items() }];
    const order = ["Conflicts", "Staged", "Unstaged", "Untracked"];
    const map = new Map(order.map(name => [name, []]));
    for (const item of items()) {
      const name = item.group || "Other";
      if (!map.has(name)) map.set(name, []);
      map.get(name).push(item);
    }
    return [...map]
      .filter(([, rows]) => rows.length)
      .map(([name, rows]) => ({ name, rows }));
  });

  function open(item) {
    try {
      patch({ selected: item.id });
      const target = { inventory_id: inventory().inventory_id, item_id: item.id };
      if (mode() === "worktrees") void props.controller.selectWorktree(props.id, target);
      else props.openReview(props.id, target);
    } catch (error) {
      props.fail(error.message);
    }
  }

  function fold(group) {
    const next = new Set(collapsed());
    next.has(group) ? next.delete(group) : next.add(group);
    setCollapsed(next);
  }

  function changeTreeRows(group) {
    const root = { dirs: new Map(), files: [] };
    for (const item of group.rows) {
      const parts = String(item.path || item.label || "").split("/").filter(Boolean);
      if (!parts.length) continue;
      let node = root;
      for (const part of parts.slice(0, -1)) {
        if (!node.dirs.has(part)) node.dirs.set(part, { dirs: new Map(), files: [] });
        node = node.dirs.get(part);
      }
      node.files.push(item);
    }
    const out = [];
    function walk(node, prefix, depth) {
      for (const [name, child] of [...node.dirs.entries()].sort((a, b) => a[0].localeCompare(b[0]))) {
        const path = prefix ? prefix + "/" + name : name;
        const key = "dir:" + group.name + ":" + path;
        out.push({ kind: "folder", key, name, path, depth });
        if (!collapsed().has(key)) walk(child, path, depth + 1);
      }
      for (const item of node.files.slice().sort((a, b) => String(a.path || "").localeCompare(String(b.path || "")))) {
        out.push({ kind: "item", item, depth });
      }
    }
    walk(root, "", 0);
    return out;
  }

  function rowName(item) {
    if (mode() === "changes") {
      const path = item.path || item.label || "";
      return view() === "tree" ? basename(path) : path;
    }
    if (mode() === "worktrees") {
      return view() === "tree" ? (item.label || basename(item.path || "")) : (item.path || item.label || "");
    }
    if (mode() === "branches") {
      const label = item.label || item.key || "";
      return view() === "tree" ? label.replace(/^refs\/heads\//, "") : label;
    }
    return item.label || item.path || item.key || "";
  }

  function rowDetail(item) {
    if (mode() === "worktrees") {
      return view() === "tree" ? (item.path || "") : (item.label || item.status || "");
    }
    if (mode() === "branches") return item.status || "";
    return "";
  }

  return (
    <div class={"navigator " + (props.passive ? "passive-navigator" : "")}>
      <Show when={!props.passive}>
        <div class="git-mode-row">
          <div class="segmented git-modes" role="tablist" aria-label="Git view">
            <For each={[["changes", "Changes"], ["worktrees", "Worktrees"], ["branches", "Branches"]]}>
              {entry => (
                <button
                  class={mode() === entry[0] ? "active" : ""}
                  onClick={() => setMode(entry[0])}
                  role="tab"
                  aria-selected={mode() === entry[0]}
                >
                  {entry[1]}
                </button>
              )}
            </For>
          </div>
          <ViewToggle value={view()} onChange={setView} />
        </div>
        <div class="navigator-toolbar git-toolbar">
          <NavigatorSearch value={query()} onInput={setQuery} placeholder={"Search " + mode()} />
          <button class="mini-icon" onClick={() => void props.controller.refreshNavigator(props.id)} title="Refresh Git" aria-label="Refresh Git">
            <Icon name="refresh" size={13} />
          </button>
        </div>
      </Show>
      <div class="navigator-caption git-context">
        <span class="branch-pill" title={props.state?.label}><Icon name="branch" size={11} />{inventory().branch || props.state?.label || "Unavailable"}</span>
        <Show when={loading()}><span class="navigator-status">refreshing…</span></Show>
      </div>
      <Show when={props.state?.error}><div class="navigator-empty" role="status">{props.state.error}</div></Show>
      <div class="tree-list">
        <For each={groups()}>
          {group => {
            const rows = createMemo(() => changeTreeRows(group));
            const byKey = createMemo(() => new Map(rows().map(row => [row.kind === "folder" ? row.key : row.item.id, row])));
            return (
            <>
              <Show when={group.name}>
                <button class="git-group" onClick={() => fold(group.name)}>
                  <Icon name={collapsed().has(group.name) ? "chevronRight" : "chevronDown"} size={11} />
                  <span>{group.name}</span>
                  <span class="nav-row-count">{group.rows.length}</span>
                </button>
              </Show>
              <Show when={!group.name || !collapsed().has(group.name)}>
                <Show
                  when={mode() === "changes" && view() === "tree"}
                  fallback={
                    <For each={group.rows}>
                      {item => (
                        <button class={"nav-row git-row " + (props.state?.navigator.selected === item.id ? "active" : "")} onClick={() => open(item)} title={item.path || item.key}>
                          <span class={"git-status status-" + (String(item.status || "").replace(/[^a-z0-9_-]+/gi, "_").toLowerCase() || "none")}>{item.status || "·"}</span>
                          <Icon name={mode() === "branches" ? "branch" : mode() === "worktrees" ? "folder" : "file"} size={13} />
                          <span class="nav-row-main">
                            <span class="nav-row-name">{rowName(item)}</span>
                            <Show when={rowDetail(item)}>
                              <span class="nav-row-detail">{rowDetail(item)}</span>
                            </Show>
                          </span>
                        </button>
                      )}
                    </For>
                  }
                >
                  <For each={rows().map(row => row.kind === "folder" ? row.key : row.item.id)}>
                    {key => {
                      const row = () => byKey().get(key);
                      return (
                      <Show
                        when={row()?.kind === "folder"}
                        fallback={
                          <button
                            class={"nav-row git-row git-tree-item " + (props.state?.navigator.selected === key ? "active" : "")}
                            style={{ "--git-depth": String(row()?.depth || 0) }}
                            onClick={() => { if (row()?.item) open(row().item); }}
                            title={row()?.item?.path || row()?.item?.key}
                          >
                            <span class={"git-status status-" + (String(row()?.item?.status || "").replace(/[^a-z0-9_-]+/gi, "_").toLowerCase() || "none")}>{row()?.item?.status || "·"}</span>
                            <Icon name="file" size={13} />
                            <span class="nav-row-name">{basename(row()?.item?.path || row()?.item?.label || "")}</span>
                          </button>
                        }
                      >
                        <button
                          class="nav-row git-row git-tree-folder"
                          style={{ "--git-depth": String(row()?.depth || 0) }}
                          onClick={() => fold(key)}
                          title={row()?.path}
                        >
                          <span class="git-status" />
                          <Icon name={collapsed().has(key) ? "chevronRight" : "chevronDown"} size={11} />
                          <Icon name="folder" size={13} />
                          <span class="nav-row-name">{row()?.name}</span>
                        </button>
                      </Show>
                    ); }}
                  </For>
                </Show>
              </Show>
            </>
          ); }}
        </For>
      </div>
      <Show when={!items().length && !loading()}>
        <div class="navigator-empty">{query() ? "No matching Git items" : "Nothing to show."}</div>
      </Show>
    </div>
  );
}

function PromptAction(props) {
  return <Show keyed when={props.target} fallback={<button class="send" type="submit" disabled={props.disabled}>Send ↑</button>}>
    {target => <>
      <Show when={props.side.target()}><button class="quiet side-toggle" type="button" aria-expanded={props.side.expanded()}
        title="Ask separately during this Turn (/btw)" onClick={props.side.toggle}>Side question</button></Show>
      <Show keyed when={props.steerTarget}>{turn => <>
        <button class="quiet" type="button" aria-label={`Queue follow-up after turn ${turn.turn_id}`}
          disabled={props.followupDisabled} onClick={() => props.followup(turn)}>Queue follow-up</button>
        <button class="send" type="button" aria-label={`Steer turn ${turn.turn_id}`} disabled={props.steerDisabled}
          onClick={() => props.steer(turn)}>Steer</button>
      </>}</Show>
      <button class="quiet stop" type="button" aria-label={`Stop run ${target.run_id}`}
        onClick={() => void props.cancel(target)}>Stop</button>
    </>}
  </Show>;
}

function InputReceiptNotice({ action, label, inspection, acknowledge }) {
  return <Show when={action.saved() || action.message()}>
    <div class="notice" role="status" aria-label={label}>
      <span>{action.message() || `Checking the original ${action.name}…`}</span>
      <Show when={action.saved()}>
        <button class="quiet" type="button" disabled={action.busy()} onClick={() => action.inspect(true)}>Check status</button>
        <Show when={action.canRetry()}>
          <button class="quiet" type="button" disabled={action.busy()} onClick={action.retry}>Retry original {action.name}</button>
        </Show>
        <Show when={inspection?.()}>
          <span>Review the Session’s interrupted effects and any imported history.</span>
          <button class="quiet" type="button" onClick={acknowledge}>Acknowledge inspected effects</button>
        </Show>
        <Show when={action.resumable()}>
          <button class="quiet" type="button" onClick={action.resume}>Resume follow-up</button>
        </Show>
      </Show>
      <button class="quiet" type="button" disabled={action.busy()} onClick={action.dismiss}>
        {action.name === "follow-up" && action.saved() && !action.canStart() ? "Forget follow-up receipt" : "Dismiss"}
      </button>
    </div>
  </Show>;
}

function ReviewLayout(props) {
  const maximized = () => props.maximized?.() || null;
  const review = () => props.review?.() || null;
  const data = () => review()?.data || null;
  const active = () => Boolean(props.active?.());

  return (
    <div class="review-layout" hidden={!active()}>
      <div class={"review-grid " + (maximized() ? "max-" + maximized() : "")}>
        <section class="review-pane review-agent-pane" hidden={maximized() && maximized() !== "agent"}>
          <div class="pane-bar">
            <span><span class="review-status-dot" /> {props.agentTitle?.() || "Agent"} · Agent</span>
            <button class="pane-icon" type="button" onClick={() => props.toggleMax("agent")}
              aria-label={maximized() === "agent" ? "Restore Agent pane" : "Maximize Agent pane"}>
              <span aria-hidden="true">{maximized() === "agent" ? "❐" : "⛶"}</span>
            </button>
          </div>
          <div class="review-agent-scroll">
            <For each={props.snapshot?.()?.turns || []}>{turn => <>
              <Message role="user" text={turn.prompt} />
              <Message role="assistant" text={turn.answer} outcome={turn.outcome} tools={turn.tool_records} commandOutput={props.commandOutput}
                showTools={props.ui?.()?.show_tool_calls} showThinking={props.ui?.()?.show_thinking} />
            </>}</For>
            <Show when={props.snapshot?.()?.pending}>{pending => <>
              <Message role="user" text={pending().prompt} />
              <Message role="assistant" text={pending().answer} outcome="streaming" tools={pending().tool_records} commandOutput={props.commandOutput}
                showTools={props.ui?.()?.show_tool_calls} showThinking={props.ui?.()?.show_thinking} />
            </>}</Show>
            <Show when={!props.snapshot?.()?.turns?.length && !props.snapshot?.()?.pending}>
              <div class="review-pane-empty">Current Agent · same Session and draft. No duplicate runtime.</div>
            </Show>
          </div>
          <TurnQuestions target={active() && props.questionTarget()} sequence={props.snapshot()?.sequence}
            calls={props.questionCalls()} waiting={props.waitingQuestion()}
            online={props.online()} expire={props.expire} />
          <ToolApproval active={active()} approval={props.approval} />
          <SideQuestion active={active()} side={props.side} />
          {props.promptFileControls()}
          <form class="review-composer" onSubmit={event => { event.preventDefault(); void props.send(); }}>
            <textarea value={props.prompt?.() || ""} placeholder="Message Agent…" onPaste={props.pasteFiles}
              disabled={props.posting?.()}
              onInput={event => props.setPrompt(event.currentTarget.value)}
              onKeyDown={event => {
                if (isSubmitKey(event)) { event.preventDefault(); void props.send(); }
              }} />
            <PromptAction side={props.side} target={props.cancelTarget()} cancel={props.cancel} disabled={props.sendDisabled()}
              steerTarget={props.steerTarget()} steer={props.steer} steerDisabled={props.steerDisabled()}
              followup={props.followup} followupDisabled={props.followupDisabled()} />
          </form>
        </section>

        <section class="review-pane review-diff-pane" hidden={maximized() && maximized() !== "diff"}>
          <div class="pane-bar">
            <span>{data() ? "Diff · " + basename(data().path || "review") : "Diff"}</span>
            <button class="pane-icon" type="button" onClick={() => props.toggleMax("diff")}
              aria-label={maximized() === "diff" ? "Restore Diff pane" : "Maximize Diff pane"}>
              <span aria-hidden="true">{maximized() === "diff" ? "❐" : "⛶"}</span>
            </button>
          </div>
          <div class="review-diff-body">
            <Show when={data()} fallback={
              <div class="review-pane-empty">Select a change in Git to project its exact immutable Review here.</div>
            }>
              <CodeDiff review={data()} active={active()} onCheckAccess={() => props.canRead(review()?.id)} />
            </Show>
          </div>
        </section>

        <section class="review-pane review-terminal-pane" hidden={maximized() && maximized() !== "terminal"}>
          <div class="pane-bar">
            <span><span class="terminal-status-dot" /> Terminal · local PTY</span>
            <button class="pane-icon" type="button" onClick={() => props.toggleMax("terminal")}
              aria-label={maximized() === "terminal" ? "Restore Terminal pane" : "Maximize Terminal pane"}>
              <span aria-hidden="true">{maximized() === "terminal" ? "❐" : "⛶"}</span>
            </button>
          </div>
          <TerminalPane enabled={props.terminals?.()} active={active} request={props.request} />
        </section>
      </div>
    </div>
  );
}

function WorkspaceContainerPanel(props) {
  const container = () => typeof props.container === "function" ? props.container() : props.container;
  const document = () => typeof props.document === "function" ? props.document() : props.document || null;
  const active = () => props.activeTab?.() === props.tabId;
  const maximized = () => typeof props.maximized === "function" ? props.maximized() : props.maximized || null;
  const kind = () => container()?.kind || "files";
  const data = () => document()?.data || null;
  const previewTitle = () => {
    const value = data();
    if (!value) return kind() === "files" ? "Preview" : "Diff preview";
    const name = basename(value.path || value.file || "");
    return kind() === "files" ? (name || "Preview") : "Diff · " + (name || "review");
  };
  const activePath = () => document()?.kind === "file" ? data()?.path || "" : "";
  const checkAccess = () => Boolean(props.controller.getDocument(document()?.id)?.data);

  return (
    <div class="contained-surface">
      <div class={"contained-layout " + (maximized() ? "max-" + maximized() : "")}>
        <section class="contained-pane contained-navigator-pane" hidden={maximized() === "preview"}>
          <div class="pane-bar">
            <span>{kind() === "files" ? "Explorer · Files" : "Changes · Git"}</span>
            <div class="pane-actions">
              <button class="pane-icon" type="button" onClick={() => props.toggleMax("navigator")}
                aria-label={maximized() === "navigator" ? "Restore navigator pane" : "Maximize navigator pane"}
                title={maximized() === "navigator" ? "Restore" : "Maximize"}>
                <span aria-hidden="true">{maximized() === "navigator" ? "❐" : "⛶"}</span>
              </button>
            </div>
          </div>
          <div class="contained-pane-body navigator-pane-body">
            <Show when={kind() === "files"}
              fallback={<GitNavigator passive id={container()?.id} state={container()} controller={props.controller}
                fail={props.fail} openReview={props.previewReview} />}>
              <FilesNavigator passive id={container()?.id} state={container()} controller={props.controller}
                fail={props.fail} openFile={props.previewFile} activePath={activePath()} />
            </Show>
          </div>
        </section>

        <section class="contained-pane contained-preview-pane" hidden={maximized() === "navigator"}>
          <div class="pane-bar">
            <span>{previewTitle()}</span>
            <div class="pane-actions">
              <Show when={document()?.unavailable && !document()?.blocked}>
                <button class="pane-icon" type="button" aria-label="Retry exact preview" disabled={document()?.pending}
                  onClick={() => void props.controller.refreshDocument(document().id)}><Icon name="refresh" size={13} /></button>
              </Show>
              <Show when={document()}>
                <button class="pane-icon" type="button" onClick={() => props.breakOut(document().id)}
                  aria-label={document()?.kind === "review" ? "Break out Diff into a standalone tab" : "Break out File into a standalone tab"}
                  title="Break out">
                  <Icon name="popout" size={12} />
                </button>
              </Show>
              <button class="pane-icon" type="button" onClick={() => props.toggleMax("preview")}
                aria-label={maximized() === "preview" ? "Restore preview pane" : "Maximize preview pane"}
                title={maximized() === "preview" ? "Restore" : "Maximize"}>
                <span aria-hidden="true">{maximized() === "preview" ? "❐" : "⛶"}</span>
              </button>
            </div>
          </div>
          <div class="contained-pane-body preview-pane-body">
            <Show when={document()} fallback={
              <div class="contained-empty">
                {kind() === "files"
                  ? "Select a file to preview it here. Break out opens the exact same read-only document as a standalone tab."
                  : "Select a changed file to preview its immutable diff here. Staging remains an explicit Git action."}
              </div>
            }>
              <Show when={document()?.pending}><div class="document-state" role="status">Loading…</div></Show>
              <Show when={document()?.error}><div class="document-state" role="status">{document().error}</div></Show>
              <Show when={data()} fallback={<div class="contained-empty">{document()?.pending ? "" : "This preview is unavailable."}</div>}>
                <Show when={document()?.kind === "file"} fallback={
                  <CodeDiff review={data()} active={active()} onCheckAccess={checkAccess} />
                }>
                  <CodeFile text={data()?.text || ""} path={data()?.path || ""} active={active()} onCheckAccess={checkAccess} />
                </Show>
              </Show>
            </Show>
          </div>
        </section>
      </div>
    </div>
  );
}

const STATUS_ITEMS = ["model", "provider", "profile", "effort", "directory", "agent", "branch", "tools", "session", "session-tps", "state"];
const STATUS_REGIONS = [
  ["above-composer", "Above composer"],
  ["below-composer", "Below composer"],
  ["fullscreen-status", "Fullscreen"],
];

function normalizedUi(value = {}) {
  return {
    status_lines: (value.status_lines || []).map(line => ({
      region: line.region,
      items: [...(line.items || [])],
      right_items: [...(line.right_items || [])],
    })),
    tui_mode: value.tui_mode || "inline",
    theme: value.theme || "system",
    editor_padding_x: Number(value.editor_padding_x ?? 0),
    output_padding: Number(value.output_padding ?? 0),
    workspace_editor_padding_x: Number(value.workspace_editor_padding_x ?? 1),
    workspace_output_padding: Number(value.workspace_output_padding ?? 1),
    autocomplete_max_visible: Number(value.autocomplete_max_visible ?? 5),
    show_performance: value.show_performance ?? true,
    show_ttft: value.show_ttft ?? false,
    show_waterfall: value.show_waterfall ?? false,
    show_thinking: value.show_thinking ?? true,
    show_tool_calls: value.show_tool_calls ?? true,
  };
}

function Settings(props) {
  let dialogNode;
  let returnFocus;
  // Settings is rendered as an aria-modal surface, so it must own focus
  // until Close/Cancel has actually completed (including remote revocation).
  function modalKeyDown(event) {
    if (event.key === "Escape") {
      event.preventDefault();
      event.stopPropagation();
      void closeSettings();
    }
    if (event.key !== "Tab" || event.altKey || event.ctrlKey || event.metaKey) return;
    const controls = [...dialogNode.querySelectorAll(
      'button:not(:disabled), input:not(:disabled), select:not(:disabled), textarea:not(:disabled), a[href], [tabindex]:not([tabindex="-1"])'
    )].filter(element => element.getClientRects().length && !element.closest('[hidden]'));
    if (!controls.length) {
      event.preventDefault();
      dialogNode.focus();
      return;
    }
    const first = controls[0], last = controls.at(-1);
    if (event.shiftKey && (document.activeElement === first || !dialogNode.contains(document.activeElement))) {
      event.preventDefault();
      last.focus();
    } else if (!event.shiftKey && (document.activeElement === last || !dialogNode.contains(document.activeElement))) {
      event.preventDefault();
      first.focus();
    }
  }
  onMount(() => {
    returnFocus = document.activeElement;
    queueMicrotask(() => dialogNode?.isConnected && dialogNode.querySelector(".modal-head button")?.focus());
  });
  onCleanup(() => {
    if (returnFocus?.isConnected) returnFocus.focus({ preventScroll: true });
  });
  const [state, setState] = createSignal(null);
  const [selected, setSelected] = createSignal("");
  let connectionName;
  const [draft, setDraft] = createSignal({
    name: "",
    kind: "ollama",
    dialect: "",
    base_url: "http://127.0.0.1:11434",
    default_model: "",
    models: "",
    api_key_env: "",
    allow_insecure_http: false,
    make_default: false,
  });
  const [error, setError] = createSignal("");
  const [chatSetup, setChatSetup] = createSignal(null);
  const [chatModel, setChatModel] = createSignal("");
  const [uiDraft, setUiDraft] = createSignal(normalizedUi());
  const selectedProfile = createMemo(() =>
    state()?.profiles?.find(profile => profile.name === selected()) || null
  );
  const oauthSelected = createMemo(() => Boolean(selectedProfile()?.profile?.oauth_connector));
  const dialects = createMemo(() =>
    state()?.dialects?.find(([kind]) => kind === draft().kind)?.[1] || []
  );
  const [inspection, setInspection] = createSignal(null);
  const savedModel = createMemo(() => {
    const entry = selectedProfile();
    const p = entry?.profile;
    const d = draft();
    return entry?.local && entry.name === d.name && entry.dialect === d.dialect &&
      p.kind === d.kind && p.base_url === d.base_url && p.model === d.default_model &&
      (p.api_key_env || "") === d.api_key_env ? entry : null;
  });
  const modelDetail = () => savedModel() && inspection()?.entry === savedModel() ? inspection().detail : null;
  const modelCaps = () => modelDetail()?.projected || savedModel()?.local.capabilities;
  const capability = value => value == null ? "unknown" : value ? "yes" : "no";

  async function inspectModel() {
    const entry = savedModel();
    if (!entry) return;
    setError("");
    setInspection({ entry });
    try {
      const detail = await api("/api/settings/model", { name: entry.name });
      if (savedModel() !== entry) return;
      if (detail.info.id !== entry.profile.model || detail.local.dialect !== entry.dialect ||
          detail.local.protocol !== entry.local.protocol) {
        setError("The saved selection changed. Reopen Settings to inspect it.");
        return;
      }
      setInspection({ entry, detail });
    } catch (e) {
      if (savedModel() === entry) setError(e.message);
    }
  }
  let chatPoll;

  onCleanup(() => {
    if (chatPoll) clearTimeout(chatPoll);
  });

  async function pollChatGpt(operationId) {
    try {
      const value = await api("/api/settings/chatgpt/status");
      const setup = value.setup;
      if (!setup || setup.operation_id !== operationId) return;
      setChatSetup(setup);
      if (setup.status === "ready") {
        if (!chatModel() && setup.models?.length) setChatModel(setup.models[0].slug);
        return;
      }
      if (["failed", "configured", "cancelled", "expired"].includes(setup.status)) return;
      chatPoll = setTimeout(() => void pollChatGpt(operationId), 900);
    } catch (e) {
      setError(e.message);
    }
  }

  async function beginChatGpt() {
    setError("");
    if (chatPoll) clearTimeout(chatPoll);
    const popup = window.open("about:blank", "aw-chatgpt-signin", "popup,width=720,height=760");
    try {
      const started = await api("/api/settings/chatgpt/start", {});
      setChatSetup({
        operation_id: started.operation_id,
        status: "waiting",
        authorization_url: started.authorization_url,
        models: [],
      });
      if (popup) popup.location.href = started.authorization_url;
      void pollChatGpt(started.operation_id);
    } catch (e) {
      popup?.close();
      setError(e.message);
    }
  }

  async function finishChatGpt() {
    const setup = chatSetup();
    if (!setup || setup.status !== "ready" || !chatModel()) return;
    setError("");
    try {
      const next = await api("/api/settings/chatgpt/finish", {
        operation_id: setup.operation_id,
        model: chatModel(),
      });
      setState(next);
      setSelected(next.default_profile || "");
      fill(next.default_profile || "", next);
      setChatSetup({ ...setup, status: "configured" });
      await props.changed();
    } catch (e) {
      setError(e.message);
    }
  }

  async function closeSettings() {
    const setup = chatSetup();
    if (setup && ["starting", "waiting", "ready"].includes(setup.status)) {
      if (chatPoll) clearTimeout(chatPoll);
      try {
        const result = await api("/api/settings/chatgpt/cancel", {
          operation_id: setup.operation_id,
        });
        if (result.remote_revocation_confirmed === false) {
          setError("Local ChatGPT credentials were cleared, but remote revocation was not confirmed. You can review app access in ChatGPT settings.");
          return;
        }
      } catch (e) {
        setError(e.message);
        return;
      }
    }
    applyThemePreference(state()?.ui?.theme || "system", { persist: false });
    props.close();
  }

  async function load() {
    try {
      const value = await api("/api/settings");
      setState(value);
      setUiDraft(normalizedUi(value.ui));
      applyThemePreference(value.ui?.theme || "system", { persist: true });
      const name = value.default_profile || value.profiles?.[0]?.name || "";
      setSelected(name);
      fill(name, value);
    } catch (e) {
      setError(e.message);
    }
  }
  onMount(load);

  function fill(name, value = state()) {
    const entry = value?.profiles?.find(item => item.name === name);
    if (!entry) return;
    const p = entry.profile;
    setDraft({
      name: entry.name,
      kind: p.kind,
      dialect: entry.dialect,
      base_url: p.base_url,
      default_model: p.model || "",
      models: (p.models || []).join("\n"),
      api_key_env: p.api_key_env || "",
      allow_insecure_http: Boolean(p.allow_insecure_http),
      make_default: Boolean(entry.is_default || (entry.builtin && !value.default_profile)),
    });
  }

  function changeDestination(kind, base_url) {
    setDraft({
      ...draft(), kind, base_url, dialect: kind === draft().kind ? draft().dialect : "",
      api_key_env: "", allow_insecure_http: false,
      default_model: "", models: "",
    });
  }

  function anotherConnection() {
    // Models and credentials need a fresh choice.
    const { name, kind, dialect, base_url } = draft();
    const taken = new Set(state().profiles.map(profile => profile.name));
    let suffix = 2;
    while (taken.has(name + "-" + suffix)) suffix++;
    customProfile(kind, name + "-" + suffix, base_url, dialect);
    connectionName?.select();
  }

  function customProfile(kind, name, base_url = "", dialect = "") {
    setSelected("");
    setError("");
    setDraft({
      name, kind, dialect, base_url, default_model: "", models: "", api_key_env: "",
      allow_insecure_http: false, make_default: !state()?.default_profile,
    });
  }

  async function save(event) {
    event.preventDefault();
    setError("");
    try {
      const body = {
        ...draft(),
        dialect: draft().dialect || null,
        create_only: selected() !== draft().name || Boolean(selectedProfile()?.builtin),
        default_model: draft().default_model.trim() || null,
        models: draft().models.split(/\r?\n/).map(value => value.trim()).filter(Boolean),
        api_key_env: draft().api_key_env.trim() || null,
      };
      const next = await api("/api/settings/profile", body);
      setState(next);
      setSelected(body.name);
      fill(body.name, next);
      await props.changed();
    } catch (e) {
      setError(e.message);
    }
  }

  async function makeSelectedDefault() {
    const profile = selectedProfile();
    if (!profile) return;
    setError("");
    try {
      const next = await api("/api/settings/default", { name: profile.name });
      setState(next);
      setSelected(profile.name);
      fill(profile.name, next);
      await props.changed();
    } catch (e) {
      setError(e.message);
    }
  }

  async function removeSelected() {
    const profile = selectedProfile();
    if (!profile || profile.builtin) return;
    const message = oauthSelected()
      ? "Disconnect this ChatGPT account from aw?"
      : "Remove profile " + profile.name + "?";
    if (!confirm(message)) return;
    setError("");
    try {
      const next = await api("/api/settings/profile/remove", { name: profile.name });
      setState(next);
      const name = next.default_profile || next.profiles?.[0]?.name || "";
      setSelected(name);
      fill(name, next);
      if (next.notice) setError(next.notice);
      await props.changed();
    } catch (e) {
      setError(e.message);
    }
  }


  function patchUi(patch) {
    setUiDraft(current => ({ ...current, ...patch }));
  }

  function patchStatusLine(index, patch) {
    setUiDraft(current => {
      const lines = current.status_lines.map((line, at) =>
        at === index ? { ...line, ...patch } : line
      );
      return { ...current, status_lines: lines };
    });
  }

  function toggleStatusItem(index, item, side) {
    setUiDraft(current => {
      const lines = current.status_lines.map((line, at) => {
        if (at !== index) return line;
        const field = side === "right" ? "right_items" : "items";
        const other = side === "right" ? "items" : "right_items";
        const enabled = line[field].includes(item);
        const next = enabled
          ? line[field].filter(value => value !== item)
          : [...line[field], item];
        return {
          ...line,
          [field]: next,
          [other]: enabled ? line[other] : line[other].filter(value => value !== item),
        };
      });
      return { ...current, status_lines: lines };
    });
  }

  function addStatusLine() {
    setUiDraft(current => {
      if (current.status_lines.length >= 32) return current;
      return {
        ...current,
        status_lines: [
          ...current.status_lines,
          { region: "below-composer", items: ["model"], right_items: [] },
        ],
      };
    });
  }

  function removeStatusLine(index) {
    setUiDraft(current => ({
      ...current,
      status_lines: current.status_lines.filter((_, at) => at !== index),
    }));
  }

  function moveStatusLine(index, delta) {
    setUiDraft(current => {
      const next = index + delta;
      if (next < 0 || next >= current.status_lines.length) return current;
      const lines = current.status_lines.slice();
      [lines[index], lines[next]] = [lines[next], lines[index]];
      return { ...current, status_lines: lines };
    });
  }

  async function savePresentation() {
    setError("");
    try {
      const value = uiDraft();
      if (value.status_lines.some(line => !line.items.length && !line.right_items.length)) {
        setError("Each status row needs at least one left or right item, or remove the row.");
        return;
      }
      const next = await api("/api/settings/ui", {
        status_lines: value.status_lines,
        tui_mode: value.tui_mode,
        theme: value.theme,
        editor_padding_x: Number(value.editor_padding_x),
        output_padding: Number(value.output_padding),
        workspace_editor_padding_x: Number(value.workspace_editor_padding_x),
        workspace_output_padding: Number(value.workspace_output_padding),
        autocomplete_max_visible: Number(value.autocomplete_max_visible),
        show_performance: Boolean(value.show_performance),
        show_ttft: Boolean(value.show_ttft),
        show_waterfall: Boolean(value.show_waterfall),
        show_thinking: Boolean(value.show_thinking),
        show_tool_calls: Boolean(value.show_tool_calls),
      });
      setState(next);
      setUiDraft(normalizedUi(next.ui));
      applyThemePreference(next.ui?.theme || "system", { persist: true });
      await props.changed(next.ui);
    } catch (e) {
      setError(e.message);
    }
  }

  return (
    <div class="scrim" onMouseDown={event => event.target === event.currentTarget && void closeSettings()}>
      <section class="modal" role="dialog" aria-modal="true" aria-label="Settings"
        ref={dialogNode} tabIndex="-1" onKeyDown={modalKeyDown}>
        <header class="modal-head">
          <h2>Settings</h2>
          <button class="quiet" onClick={() => void closeSettings()}>Close</button>
        </header>
        <div class="settings">
          <h3>Providers & models</h3>
          <div class="provider-grid">
            <button class="provider-card" onClick={beginChatGpt}>
              <strong>ChatGPT subscription</strong>
              <span>Continue with ChatGPT using the supported OAuth + Responses flow. Tokens stay in local SecretStore.</span>
            </button>
            <button class="provider-card" onClick={() => customProfile("azure", "azure")}>
              <strong>Azure OpenAI</strong>
              <span>Use a resource origin and a deployment name.</span>
            </button>
            <button class="provider-card" onClick={() => customProfile("openai", "openai-compatible")}>
              <strong>Chat Completions compatible</strong>
              <span>Custom endpoint using the OpenAI-compatible streaming chat wire format.</span>
            </button>
            <button class="provider-card" onClick={() => customProfile("openai-responses", "responses-compatible")}>
              <strong>Responses API compatible</strong>
              <span>Custom endpoint using the streaming OpenAI Responses wire format.</span>
            </button>
          </div>

          <Show when={chatSetup()}>
            <div class="context-card">
              <strong>ChatGPT · {chatSetup().status}</strong>
              <Show when={chatSetup().status === "waiting"}>
                <p class="settings-note">
                  Finish sign-in in the browser window.
                  <Show when={chatSetup().authorization_url}>
                    {" "}<a href={chatSetup().authorization_url} target="_blank" rel="noopener noreferrer">Open sign-in again</a>
                  </Show>
                </p>
              </Show>
              <Show when={chatSetup().status === "ready"}>
                <div class="row">
                  <select value={chatModel()} onChange={event => setChatModel(event.currentTarget.value)}>
                    <For each={chatSetup().models || []}>
                      {model => <option value={model.slug}>{model.display_name} · {model.slug}</option>}
                    </For>
                  </select>
                  <button class="primary" type="button" onClick={finishChatGpt}>Use this model</button>
                </div>
              </Show>
              <Show when={chatSetup().status === "failed" || chatSetup().status === "expired"}>
                <div class="error">{chatSetup().error || (chatSetup().status === "expired" ? "ChatGPT setup expired. Start it again when ready." : "ChatGPT sign-in failed.")}</div>
              </Show>
              <Show when={chatSetup().status === "configured"}>
                <p class="settings-note">Connected. The profile is now available to this local owner.</p>
              </Show>
            </div>
          </Show>

          <label class="field profile-list">
            <span>Saved profiles & provider presets</span>
            <select value={selected()} onChange={event => {
              const name = event.currentTarget.value;
              setSelected(name);
              setError("");
              fill(name);
            }}>
              <option value="" disabled>New profile</option>
              <For each={[false, true]}>{builtin => (
                <optgroup label={builtin ? "Provider presets" : "Saved profiles"}>
                  <For each={state()?.profiles?.filter(p => p.builtin === builtin) || []}>
                    {p => <option value={p.name}>{p.name}{p.builtin && p.profile.kind === "openai-text" ? " · text only" : ""}{p.is_default ? " · default" : ""}</option>}
                  </For>
                </optgroup>
              )}</For>
            </select>
          </label>

          <Show
            when={!oauthSelected()}
            fallback={
              <div class="context-card">
                <strong>Connected with ChatGPT</strong>
                <p class="settings-note">
                  {selectedProfile()?.profile?.model || "No model selected"} · Responses API · credentials in local SecretStore
                </p>
                <div class="row">
                  <Show when={!selectedProfile()?.is_default}>
                    <button class="quiet" type="button" onClick={makeSelectedDefault}>Make default</button>
                  </Show>
                  <button class="quiet" type="button" onClick={removeSelected}>Disconnect</button>
                </div>
              </div>
            }
          >
            <form aria-label="Provider connection" onSubmit={save}>
              <Show when={selectedProfile()}>
                <div class="row">
                  <button class="quiet" type="button" onClick={anotherConnection}>Add another connection</button>
                  <span class="settings-note">Reuse the API, dialect and address with a separate name, models and key.</span>
                </div>
              </Show>
              <div class="settings-grid">
                <label class="field">
                  <span>Profile name</span>
                  <input ref={connectionName} required maxlength="128" value={draft().name} onInput={event => setDraft({ ...draft(), name: event.currentTarget.value })} />
                </label>
                <label class="field">
                  <span>API</span>
                  <select value={draft().kind} onChange={event => changeDestination(event.currentTarget.value, "")}>
                    <option value="ollama">Ollama</option>
                    <option value="anthropic">Anthropic Messages</option>
                    <option value="gemini">Google Gemini</option>
                    <option value="azure">Azure OpenAI</option>
                    <option value="openai">Chat Completions</option>
                    <Show when={draft().kind === "openai-text"}>
                      <option value="openai-text">Chat Completions · deterministic text only</option>
                    </Show>
                    <option value="openai-responses">Responses API</option>
                  </select>
                </label>
                <Show when={dialects().length > 1}>
                  <label class="field settings-wide">
                    <span>Request dialect</span>
                    <select aria-describedby="dialect-hint" value={draft().dialect}
                      onChange={event => setDraft({ ...draft(), dialect: event.currentTarget.value })}>
                      <Show when={!draft().dialect}><option value="">Use the endpoint default</option></Show>
                      <For each={dialects()}>{value => <option value={value} selected={value === draft().dialect}>{value}</option>}</For>
                    </select>
                    <small id="dialect-hint" class="settings-note">Controls request formatting, not authentication or discovery. Set native options in config.toml.</small>
                  </label>
                </Show>
                <label class="field settings-wide">
                  <span>{draft().kind === "azure" ? "Resource origin" : "Base URL"}</span>
                  <input type="url" required value={draft().base_url} onInput={event => changeDestination(draft().kind, event.currentTarget.value)}
                    placeholder={draft().kind === "azure" ? "https://RESOURCE.openai.azure.com" : "API base URL"} />
                  <Show when={draft().kind === "ollama" || draft().kind.startsWith("openai")}>
                    <small class="settings-note">{draft().kind === "ollama" ? "Use the server root, without /api/chat." : "Use the inference API prefix, including /v1 when required."}</small>
                  </Show>
                </label>
                <label class="field settings-wide">
                  <span>{draft().kind === "azure" ? "Deployment name" : "Default model"}</span>
                  <input required={draft().make_default || state()?.default_profile === draft().name} value={draft().default_model} onInput={event => setDraft({ ...draft(), default_model: event.currentTarget.value })} placeholder={draft().kind === "azure" ? "Deployment name" : "Explicit model ID"} />
                </label>
                <label class="field settings-wide">
                  <span>Additional {draft().kind === "azure" ? "deployments" : "models"} · one per line</span>
                  <textarea rows="3" value={draft().models} onInput={event => setDraft({ ...draft(), models: event.currentTarget.value })} />
                </label>
                <label class="field settings-wide">
                  <span>API-key environment variable</span>
                  <input autocapitalize="none" spellcheck={false} value={draft().api_key_env} onInput={event => setDraft({ ...draft(), api_key_env: event.currentTarget.value })} placeholder="Secret value is never saved here" />
                </label>
              </div>
              <Show when={savedModel()}>
                <div class="context-card">
                  <strong>{savedModel().profile.model} · {savedModel().local.protocol} / {savedModel().dialect}</strong>
                  <p class="settings-note" aria-live="polite">
                    {modelDetail() ? "Projected" : "Local"} · context {modelCaps().context_tokens ?? "unknown"} · tools {capability(modelCaps().tools)} · thinking {capability(modelCaps().thinking)}
                    {" · "}image {capability(modelCaps().image_input)} · audio {capability(modelCaps().audio_input)} · video {capability(modelCaps().video_input)}
                    <Show when={modelDetail()}>{detail => <>
                      <br />{detail().info.origin.replaceAll("_", " ")} · {detail().fresh == null ? "no discovery observation" : detail().fresh ? "fresh cache" : "stale cache"}
                      {" · "}{detail().pricing ? detail().pricing.origin.replaceAll("_", " ") + " rates" : "fixed token rates unknown"}
                    </>}</Show>
                  </p>
                  <button type="button" class="quiet" onClick={inspectModel} aria-describedby="model-cache-hint">Inspect cached model</button>
                  <small id="model-cache-hint" class="settings-note"> Local key verification only. No network request or model switch.</small>
                </div>
              </Show>
              <div class="row">
                <label><input type="checkbox" checked={draft().make_default} onChange={event => setDraft({ ...draft(), make_default: event.currentTarget.checked })} /> Make default</label>
                <label><input type="checkbox" checked={draft().allow_insecure_http} onChange={event => setDraft({ ...draft(), allow_insecure_http: event.currentTarget.checked })} /> Allow non-loopback HTTP</label>
                <button class="primary" type="submit">Save profile</button>
                <Show when={selectedProfile() && !selectedProfile().builtin}>
                  <button class="quiet" type="button" onClick={removeSelected}>Remove</button>
                </Show>
              </div>
            </form>
          </Show>
          <p class="settings-note">
            Saving configuration makes no provider/model request. Changing profile/model never imports old model context into the new endpoint.
          </p>
          <h3>Presentation</h3>
          <p class="settings-note">
            Status rows are owned by the status-line extension. Add, remove, reorder, or place rows above/below the inline composer or in fullscreen without changing the core renderer.
          </p>
          <div class="presentation-grid">
            <label class="field">
              <span>Theme</span>
              <select
                value={uiDraft().theme}
                onChange={event => {
                  const theme = event.currentTarget.value;
                  patchUi({ theme });
                  applyThemePreference(theme, { persist: false });
                }}
              >
                <option value="system">System</option>
                <option value="light">Light</option>
                <option value="dark">Dark</option>
              </select>
            </label>
            <label class="field">
              <span>TUI startup mode</span>
              <select value={uiDraft().tui_mode} onChange={event => patchUi({ tui_mode: event.currentTarget.value })}>
                <option value="inline">Inline</option>
                <option value="fullscreen">Fullscreen</option>
              </select>
            </label>
            <label class="field">
              <span>Autocomplete rows</span>
              <input
                type="number"
                min="3"
                max="20"
                value={uiDraft().autocomplete_max_visible}
                onInput={event => patchUi({ autocomplete_max_visible: Number(event.currentTarget.value) })}
              />
            </label>
            <label class="field">
              <span>Agent editor padding</span>
              <input
                type="number"
                min="0"
                max="3"
                value={uiDraft().editor_padding_x}
                onInput={event => patchUi({ editor_padding_x: Number(event.currentTarget.value) })}
              />
            </label>
            <label class="field">
              <span>Agent output padding</span>
              <input
                type="number"
                min="0"
                max="3"
                value={uiDraft().output_padding}
                onInput={event => patchUi({ output_padding: Number(event.currentTarget.value) })}
              />
            </label>
            <label class="field">
              <span>Workspace editor padding</span>
              <input
                type="number"
                min="0"
                max="3"
                value={uiDraft().workspace_editor_padding_x}
                onInput={event => patchUi({ workspace_editor_padding_x: Number(event.currentTarget.value) })}
              />
            </label>
            <label class="field">
              <span>Workspace output padding</span>
              <input
                type="number"
                min="0"
                max="3"
                value={uiDraft().workspace_output_padding}
                onInput={event => patchUi({ workspace_output_padding: Number(event.currentTarget.value) })}
              />
            </label>
          </div>

          <div class="presentation-toggles">
            <label><input type="checkbox" checked={uiDraft().show_performance} onChange={event => patchUi({ show_performance: event.currentTarget.checked })} /> TPS / performance</label>
            <label><input type="checkbox" checked={uiDraft().show_ttft} onChange={event => patchUi({ show_ttft: event.currentTarget.checked })} /> TTFT</label>
            <label><input type="checkbox" checked={uiDraft().show_waterfall} onChange={event => patchUi({ show_waterfall: event.currentTarget.checked })} /> Waterfall</label>
            <label><input type="checkbox" checked={uiDraft().show_thinking} onChange={event => patchUi({ show_thinking: event.currentTarget.checked })} /> Thinking activity</label>
            <label><input type="checkbox" checked={uiDraft().show_tool_calls} onChange={event => patchUi({ show_tool_calls: event.currentTarget.checked })} /> Tool details</label>
          </div>

          <div class="status-lines-editor">
            <div class="status-lines-head">
              <div>
                <strong>Status rows</strong>
                <span>{uiDraft().status_lines.length} / 32</span>
              </div>
              <button class="quiet" type="button" onClick={addStatusLine} disabled={uiDraft().status_lines.length >= 32}>+ Add row</button>
            </div>
            <For each={uiDraft().status_lines}>
              {(line, index) => (
                <div class="status-line-card">
                  <div class="status-line-head">
                    <select
                      value={line.region}
                      onChange={event => patchStatusLine(index(), { region: event.currentTarget.value })}
                      aria-label={"Status row " + (index() + 1) + " region"}
                    >
                      <For each={STATUS_REGIONS}>
                        {region => <option value={region[0]}>{region[1]}</option>}
                      </For>
                    </select>
                    <span class="status-line-number">Row {index() + 1}</span>
                    <div class="status-line-actions">
                      <button class="mini-icon" type="button" onClick={() => moveStatusLine(index(), -1)} disabled={index() === 0} aria-label="Move status row up">↑</button>
                      <button class="mini-icon" type="button" onClick={() => moveStatusLine(index(), 1)} disabled={index() === uiDraft().status_lines.length - 1} aria-label="Move status row down">↓</button>
                      <button class="mini-icon" type="button" onClick={() => removeStatusLine(index())} aria-label="Remove status row"><Icon name="close" size={12} /></button>
                    </div>
                  </div>
                  <div class="status-item-grid">
                    <div>
                      <div class="status-line-number">Left</div>
                      <For each={STATUS_ITEMS}>
                        {item => (
                          <label class={"status-item-chip " + (line.items.includes(item) ? "active" : "")}>
                            <input
                              type="checkbox"
                              checked={line.items.includes(item)}
                              onChange={() => toggleStatusItem(index(), item, "left")}
                            />
                            <span>{item}</span>
                          </label>
                        )}
                      </For>
                    </div>
                    <div>
                      <div class="status-line-number">Right</div>
                      <For each={STATUS_ITEMS}>
                        {item => (
                          <label class={"status-item-chip " + (line.right_items.includes(item) ? "active" : "")}>
                            <input
                              type="checkbox"
                              checked={line.right_items.includes(item)}
                              onChange={() => toggleStatusItem(index(), item, "right")}
                            />
                            <span>{item}</span>
                          </label>
                        )}
                      </For>
                    </div>
                  </div>
                </div>
              )}
            </For>
            <Show when={!uiDraft().status_lines.length}>
              <div class="navigator-empty">No status rows. Add one whenever you want status-line output again.</div>
            </Show>
          </div>
          <div class="row presentation-save">
            <button class="primary" type="button" onClick={savePresentation}>Save presentation</button>
          </div>
          <Show when={error()}><div class="error">{error()}</div></Show>
        </div>
      </section>
    </div>
  );
}

function CollaborationPanel(props) {
  const mode = () => props.collaboration?.policy?.mode || "off";
  const owner = () => !props.sharedSession;
  const granted = participant =>
    (props.collaboration?.grants || []).some(grant =>
      grant.status === "active"
      && participant?.user_id === grant.user_id
      && grant.grant?.can_read
    );

  return (
    <div class="collab-panel">
      <div class="collab-head">
        <div>
          <strong>{props.sharedSession ? "Shared prompt" : "Collaborate"}</strong>
          <span>
            {props.active
              ? `Live · r${props.draft?.accepted_revision ?? 0}`
              : props.sharedSession
                ? "Explicitly shared Session"
                : `Mode · ${mode()}`}
          </span>
        </div>
        <button class="mini-icon" type="button" onClick={props.close} aria-label="Close collaboration">
          <Icon name="close" size={13} />
        </button>
      </div>

      <Show when={owner()}>
        <div class="collab-mode">
          <span>Shared draft mode</span>
          <select value={mode()} onChange={event => props.setMode(event.currentTarget.value)}>
            <option value="off">Off</option>
            <option value="auto">Auto</option>
            <option value="on">On</option>
          </select>
        </div>
        <div class="collab-people">
          <For each={props.collaborators || []}>
            {participant => (
              <div class="collab-person">
                <span>{participant.display_name}</span>
                <button
                  class={granted(participant) ? "quiet active" : "quiet"}
                  type="button"
                  onClick={() => props.share(participant.id, !granted(participant))}
                >
                  {granted(participant) ? "Revoke" : "Share"}
                </button>
              </div>
            )}
          </For>
          <Show when={!props.collaborators?.length}>
            <span class="collab-muted">No other authenticated participants.</span>
          </Show>
        </div>
      </Show>

      <Show when={props.publishChoice}>
        <div class="collab-choice">
          <strong>Your current composer text is private.</strong>
          <span>Joining will not publish it unless you explicitly share it.</span>
          <div>
            <button class="primary" type="button" onClick={props.publishPrivate}>Share this draft</button>
            <button class="quiet" type="button" onClick={props.keepPrivate}>Keep private</button>
          </div>
        </div>
      </Show>

      <Show when={!props.publishChoice && !props.active && mode() !== "off"}>
        <button class="primary collab-join" type="button" onClick={props.join}>
          {props.sharedSession ? "Join shared prompt" : "Start shared prompt"}
        </button>
      </Show>

      <Show when={!props.publishChoice && !props.active && mode() === "off"}>
        <span class="collab-muted">
          {owner() ? "Choose Auto or On to enable shared prompt drafts." : "The Session owner has collaboration Off."}
        </span>
      </Show>

      <Show when={props.active}>
        <div class="collab-live">
          <div class="collab-presence">
            <span class="presence-dot" />
            <span>Shared text is live</span>
            <For each={props.presence || []}>
              {presence => <span class="presence-person">{presence.display_name}</span>}
            </For>
          </div>
          <button class="quiet" type="button" onClick={props.leave}>Leave · keep text private</button>
        </div>
      </Show>
    </div>
  );
}

function App() {
  const [snapshot, setSnapshot] = createSignal(null);
  const cancelTarget = createMemo(() => pendingCancelTarget(snapshot()), null, {
    equals: (a, b) => a?.run_id === b?.run_id && a?.expected_instance === b?.expected_instance,
  });
  const actorTarget = createMemo(() => pendingSteerTarget(snapshot()), null, {
    equals: (a, b) => a?.run_id === b?.run_id && a?.expected_instance === b?.expected_instance
      && a?.turn_id === b?.turn_id && a?.request_id === b?.request_id,
  });
  const questionCalls = createMemo(() => turnQuestionCalls(snapshot()?.pending?.tool_records));
  const waitingQuestion = createMemo(() => questionCalls().find(record => record.status === "running")?.call.id);
  const [paired, setPaired] = createSignal(false);
  const [pairCode, setPairCode] = createSignal("");
  const [connection, setConnection] = createSignal("Connecting…");
  const [online, setOnline] = createSignal(false);
  const [error, setError] = createSignal("");
  const [prompt, setPromptValue] = createSignal("");
  const [draftFiles, setDraftFiles] = createSignal({ media: [], schema: null });
  const hasDraftFiles = () => draftFiles().media.length > 0 || Boolean(draftFiles().schema);
  const [draftOrigin, setDraftOrigin] = createSignal(null);
  const [posting, setPosting] = createSignal(false);
  const [promptId, setPromptId] = createSignal((() => {
    try { return restorePromptId(sessionStorage); } catch { return null; }
  })());
  const [promptReceipt, setPromptReceipt] = createSignal(null);
  const [downloading, setDownloading] = createSignal(false);
  const [volatilePromptId, setVolatilePromptId] = createSignal(false);
  const awaitingPromptReceipt = () => Boolean(promptId() && !promptReceipt()?.receipt);
  let originalPrompt = null;
  let promptLookup = null;
  const [account, setAccount] = createSignal(null);
  const [sessions, setSessions] = createSignal([]);
  const [teamInfo, setTeamInfo] = createSignal(null);
  const [delegationRecipients, setDelegationRecipients] = createSignal([]);
  const [collaborators, setCollaborators] = createSignal([]);
  const [collaboration, setCollaboration] = createSignal(null);
  const [sharedDraft, setSharedDraft] = createSignal(null);
  const [sharedPresence, setSharedPresence] = createSignal([]);
  const [collabPanel, setCollabPanel] = createSignal(false);
  const [publishChoice, setPublishChoice] = createSignal(false);
  const [nav, setNav] = createSignal("sessions");
  const [mobileNav, setMobileNav] = createSignal(false);
  const [dockingDocument, setDockingDocument] = createSignal(null);
  const [dockingAgentView, setDockingAgentView] = createSignal(null);
  const [handoffLink, setHandoffLink] = createSignal(null);
  const [delegatedDocumentLink, setDelegatedDocumentLink] = createSignal(null);
  const [agentHandoffLink, setAgentHandoffLink] = createSignal(null);
  const [pairedBrowserMode, setPairedBrowserMode] = createSignal(false);
  const [browserInvite, setBrowserInvite] = createSignal(null);
  const [settings, setSettings] = createSignal(false);
  const [presentationUi, setPresentationUi] = createSignal(normalizedUi({}));
  const [workspaceEnabled, setWorkspaceEnabled] = createSignal(false);
  const [tabs, setTabs] = createSignal([{ id: "chat", kind: "chat", title: "Agent" }]);
  const [activeTab, setActiveTab] = createSignal("chat");
  const initialMode = (() => {
    try { return localStorage.getItem("aw.presentation.mode") === "minimal" ? "minimal" : "workspace"; }
    catch { return "workspace"; }
  })();
  const [appMode, setAppMode] = createSignal(initialMode);
  const [sidebarWidth, setSidebarWidth] = createSignal((() => {
    try { return Math.min(440, Math.max(240, Number(localStorage.getItem("aw.sidebar.width")) || 292)); }
    catch { return 292; }
  })());
  let workspaceReturnTab = "chat";
  let resizingSidebar = false;
  let browserInviteExpiry;
  // The correlation fragment is removed from history before any API request.
  // It is held only in this renderer's memory, never browser storage.
  let pendingDockTicket = takeDocumentDockTicket(window.location, window.history);
  let pendingSurfaceDockTicket = pendingDockTicket ? null : takeDelegatedSurfaceDockTicket(window.location, window.history);
  let pendingAgentDockTicket = pendingDockTicket || pendingSurfaceDockTicket ? null : takeAgentDockTicket(window.location, window.history);
  let source;
  let observationLifetime = {};
  let workspaceDiscoveryLifetime = {};
  let sharedClient = null;
  let sharedDraftOrigin = null;
  let composerTextarea = null;
  let presencePending = null;
  let presenceLastSent = 0;
  let sessionCatalogRequest = 0;
  let deniedCatalogRefresh = null;
  const tabTargets = new Map();
  const tabElementId = id => "workspace-tab-" + encodeURIComponent(id);
  const [viewChange, setViewChange] = createSignal(null);
  const [viewSource, setViewSource] = createSignal(null);
  const [workspaceChange, setWorkspaceChange] = createSignal(null);
  const [workspaceSource, setWorkspaceSource] = createSignal(null);
  const [workspaceSourceMode, setWorkspaceSourceMode] = createSignal(null);
  const [workspaceTargets, setWorkspaceTargets] = createSignal([]);
  const [remoteAgentTarget, setRemoteAgentTarget] = createSignal("");
  const [remoteAgentListing, setRemoteAgentListing] = createSignal(null);
  const [remoteAgentPending, setRemoteAgentPending] = createSignal(false);
  const [remoteAgentError, setRemoteAgentError] = createSignal("");
  const remoteAgentTargets = createMemo(() => workspaceTargets().filter(target => target.agents));
  let remoteAgentRequest = null;
  let remoteAgentDeadline = 0;
  const [workspaceLocalSource, setWorkspaceLocalSource] = createSignal(null);
  const [activeWorkspaceTarget, setActiveWorkspaceTarget] = createSignal(null);
  const [workspaceToken, setWorkspaceToken] = createSignal({});
  let workspaceTargetRequest = null;
  let workspaceRetargeting = false;
  const [selectedContainers, setSelectedContainers] = createSignal({ files: null, git: null });
  const [containedDocuments, setContainedDocuments] = createSignal({});
  const [brokenOutDocuments, setBrokenOutDocuments] = createSignal(new Set());
  const [maximizedPanes, setMaximizedPanes] = createSignal({});
  const [reviewMaximizedPane, setReviewMaximizedPane] = createSignal(null);
  const [immersiveDocumentId, setImmersiveDocumentId] = createSignal(null);
  let reviewDefaulted = false;
  const containerTabId = containerId => "workspace-container-tab-" + containerId;
  const containerTabKind = kind => kind === "git" ? "git-container" : "files-container";
  const presentationControllers = new Map();
  const bindPresentation = (documentId, controller) => {
    if (controller) presentationControllers.set(documentId, controller);
    else presentationControllers.delete(documentId);
  };
  function normalizeWorkspaceTargets(value) {
    if (!Array.isArray(value)) return Object.freeze([]);
    const targets = value.map(target => {
      if (!target || Object.keys(target).some(key => !["id", "kind", "label", "files", "git", "agents", "expires_at"].includes(key))
        || typeof target.id !== "string" || !/^[A-Za-z0-9_-]{1,128}$/u.test(target.id)
        || target.kind !== "machine" || typeof target.label !== "string" || target.label.length < 1
        || target.label.length > 256 || /[\u0000-\u001f\u007f-\u009f]/u.test(target.label)
        || typeof target.files !== "boolean" || typeof target.git !== "boolean"
        || (target.agents !== undefined && typeof target.agents !== "boolean")
        || !Number.isSafeInteger(target.expires_at) || target.expires_at < 0) {
        throw new Error("Invalid remote Workspace target descriptor.");
      }
      return Object.freeze({ ...target });
    });
    if (new Set(targets.map(target => target.id)).size !== targets.length) {
      throw new Error("Duplicate remote Workspace target descriptor.");
    }
    return Object.freeze(targets);
  }
  const workspaceReaderFor = (mode, targetId) => async (body, { signal } = {}) => {
    const lifetime = observationLifetime;
    try {
      if (mode === "team-delegated") {
        return await api("/api/team/delegation/surface/action", body, 15000, { signal });
      }
      if (mode === "remote") {
        if (!targetId || targetId === "local") throw new Error("Remote Workspace target unavailable.");
        return await api("/api/workspace/target/action", { target_id: targetId, command: body }, 15000, { signal });
      }
      return await workspaceAction(body, { signal });
    } catch (error) {
      if (lifetime === observationLifetime && error.status === 401) expireBrowserAccess();
      throw error;
    }
  };
  const workspaceViews = createWorkspaceViews({
    request: (body, options) => workspaceReaderFor(workspaceSourceMode(), activeWorkspaceTarget())(body, options),
    externalDocumentCount: () => tabs().filter(tab => tab.kind !== "file" && tab.kind !== "review").length,
    onChange: event => untrack(() => {
      if (event.type === "clear") presentationControllers.clear();
      setWorkspaceChange({});
      const documents = workspaceViews.listDocuments();
      const live = new Set(documents.map(document => document.id));
      const containers = workspaceViews.listContainers();
      const liveContainers = new Set(containers.map(container => container.id));
      for (const documentId of presentationControllers.keys()) if (!live.has(documentId)) presentationControllers.delete(documentId);
      setContainedDocuments(current => Object.fromEntries(Object.entries(current).filter(
        ([containerId, documentId]) => liveContainers.has(containerId) && live.has(documentId)
          && workspaceViews.getDocument(documentId)?.containerId === containerId
      )));
      setBrokenOutDocuments(current => new Set([...current].filter(documentId => live.has(documentId))));
      setMaximizedPanes(current => Object.fromEntries(Object.entries(current).filter(([containerId]) => liveContainers.has(containerId))));
      const broken = brokenOutDocuments();
      setTabs(current => {
        const kept = current.filter(tab => {
          if (tab.kind === "file" || tab.kind === "review") {
            const document = workspaceViews.getDocument(tab.id);
            return Boolean(document && (document.delegated || broken.has(tab.id)));
          }
          if (tab.kind === "files-container" || tab.kind === "git-container") return liveContainers.has(tab.containerId);
          return true;
        });
        for (const tab of current) if (!kept.includes(tab)) tabTargets.delete(tab.id);
        const present = new Set(kept.map(tab => tab.id));
        const containerTabs = containers.filter(container => !present.has(containerTabId(container.id))).map(container => ({
          id: containerTabId(container.id), kind: containerTabKind(container.kind),
          title: container.kind === "files" ? "Files" : "Git", containerId: container.id,
        }));
        const documentTabs = documents.filter(document => (document.delegated || broken.has(document.id)) && !present.has(document.id))
          .map(document => ({ id: document.id, kind: document.kind, title: document.kind === "file" ? "File" : "Diff" }));
        return [...kept, ...containerTabs, ...documentTabs];
      });
      if (activeTab().startsWith("workspace-document-") && !live.has(activeTab())) setActiveTab("chat");
      if (activeTab().startsWith("workspace-container-tab-")
        && !liveContainers.has(activeTab().slice("workspace-container-tab-".length))) setActiveTab("chat");
      const delegatedLink = delegatedDocumentLink();
      if (delegatedLink && !live.has(delegatedLink.documentId)) setDelegatedDocumentLink(null);
      const movingDocument = dockingDocument();
      if (movingDocument && !live.has(movingDocument)) setDockingDocument(null);
      setSelectedContainers(current => Object.fromEntries(["files", "git"].map(kind => [kind,
        containers.some(container => container.id === current[kind] && container.kind === kind)
          ? current[kind] : containers.find(container => container.kind === kind)?.id || null])));
      if (["clear", "source", "source-clear", "scope-denied", "remote-suspended", "refresh", "close-container"].includes(event.type)) setWorkspaceToken({});
      if (event.type === "clear" || (event.type === "source-clear" && !workspaceRetargeting)) {
        workspaceDiscoveryLifetime = {};
        setWorkspaceSource(null);
        setWorkspaceSourceMode(null);
        setWorkspaceEnabled(false);
      }
    }),
  });
  const workspaceContainers = createMemo(() => { workspaceChange(); return workspaceViews.listContainers(); });
  const workspaceDocumentIds = createMemo(() => { workspaceChange(); return workspaceViews.listDocuments().map(document => document.id); });
  const workspaceStandaloneDocumentIds = createMemo(() => {
    workspaceChange();
    const broken = brokenOutDocuments();
    return workspaceViews.listDocuments()
      .filter(document => document.delegated || broken.has(document.id))
      .map(document => document.id);
  });
  const workspaceDocument = id => { workspaceChange(); return workspaceViews.getDocument(id); };
  const workspaceContainer = id => { workspaceChange(); return workspaceViews.getContainer(id); };
  const reviewDocument = createMemo(() => {
    workspaceChange();
    const git = workspaceViews.listContainers().find(container => container.kind === "git");
    if (!git) return null;
    const documentId = containedDocuments()[git.id];
    const document = documentId ? workspaceViews.getDocument(documentId) : null;
    return document?.kind === "review" ? document : null;
  });
  createEffect(() => {
    const ordinary = workspaceEnabled()
      && ["ordinary", "remote"].includes(workspaceSourceMode()) && workspaceSource();
    if (!ordinary) {
      reviewDefaulted = false;
      setReviewMaximizedPane(null);
      setTabs(current => current.filter(tab => tab.id !== "review-layout" && tab.id !== "build-layout"));
      if (activeTab() === "review-layout" || activeTab() === "build-layout") setActiveTab("chat");
      return;
    }
    setTabs(current => current.some(tab => tab.id === "review-layout")
      ? current
      : [{ id: "review-layout", kind: "review-layout", title: "Review" }, ...current]);
    if (!reviewDefaulted && activeTab() === "chat") {
      reviewDefaulted = true;
      setActiveTab("review-layout");
    }
    for (const kind of ["files", "git"]) {
      if (workspaceContainers().some(container => container.kind === kind)) continue;
      try { ensureWorkspaceContainer(kind); }
      catch (error) { setError(error.message); }
    }
    const terminals = Boolean(workspaceLocalSource()?.terminals);
    setTabs(current => {
      const withoutBuild = current.filter(tab => tab.id !== "build-layout");
      return terminals
        ? [...withoutBuild, { id: "build-layout", kind: "build-layout", title: "Build" }]
        : withoutBuild;
    });
    if (!terminals && activeTab() === "build-layout") setActiveTab("review-layout");
  });
  function followerSnapshot() {
    return workspaceViews.listContainers().map(({ id, kind, navigator: { mode, view } }) => ({ id, kind, mode, view }));
  }
  function installWorkspaceSource(capabilities, mode, targetId, followers = followerSnapshot(), descriptor = null) {
    // Controller notifications may mount navigator effects immediately. Publish
    // the source, its reader route and follower replacement as one transition;
    // no navigator may dispatch a new source through the previous target.
    return batch(() => {
      const oldActive = activeTab();
      const oldContainerId = oldActive.startsWith("workspace-container-tab-")
        ? oldActive.slice("workspace-container-tab-".length) : null;
      const replacements = new Map();
      workspaceRetargeting = true;
      try {
        const changed = workspaceViews.setSource(capabilities, descriptor);
        if (changed) {
          for (const follower of followers) {
            const allowed = follower.kind === "files" ? Boolean(capabilities.files) : Boolean(capabilities.git_read);
            if (!allowed) continue;
            const next = workspaceViews.openContainer(follower.kind);
            // Queries and expanded paths belong to their old source.
            workspaceViews.patchNavigator(next, { mode: follower.mode, view: follower.view });
            replacements.set(follower.id, next);
          }
        }
      } finally {
        workspaceRetargeting = false;
      }
      setWorkspaceSourceMode(mode);
      setWorkspaceSource({ ...capabilities });
      setWorkspaceEnabled(true);
      setActiveWorkspaceTarget(targetId);
      if (oldContainerId && replacements.has(oldContainerId)) {
        setActiveTab(containerTabId(replacements.get(oldContainerId)));
      }
      return replacements;
    });
  }
  async function selectWorkspaceTarget(targetId, { lifetime = observationLifetime } = {}) {
    workspaceTargetRequest?.abort();
    const ticket = workspaceTargetRequest = new AbortController();
    const followers = followerSnapshot();
    if (targetId === "local") {
      const capabilities = workspaceLocalSource();
      if (!capabilities) throw new Error("Local Workspace target is unavailable.");
      if (ticket !== workspaceTargetRequest || lifetime !== observationLifetime) return false;
      installWorkspaceSource(capabilities, "ordinary", "local", followers);
      return true;
    }
    const target = workspaceTargets().find(item => item.id === targetId);
    if (!target) throw new Error("Remote Workspace target is unavailable.");
    if (target.expires_at <= Date.now() * 1000) throw new Error("Remote Workspace target grant expired; reconnect the owner.");
    try {
      const capabilities = await api("/api/workspace/target/capabilities", { target_id: target.id }, 15000, { signal: ticket.signal });
      if (ticket !== workspaceTargetRequest || lifetime !== observationLifetime
        || !workspaceTargets().some(item => item.id === target.id)) return false;
      installWorkspaceSource(capabilities, "remote", target.id, followers, target);
      return true;
    } catch (error) {
      if (ticket === workspaceTargetRequest && lifetime === observationLifetime) {
        if (error.status === 401) expireBrowserAccess();
        else setError(error.message || "Remote Workspace target unavailable.");
      }
      return false;
    }
  }
  function pinWorkspaceDocument(documentId) {
    const document = workspaceViews.getDocument(documentId);
    if (!document || document.delegated || document.pinned) return Boolean(document);
    const mode = workspaceSourceMode();
    const targetId = activeWorkspaceTarget();
    if (!mode || (mode === "remote" && !targetId)) return false;
    const reader = workspaceReaderFor(mode, targetId);
    return workspaceViews.pinDocument(
      documentId,
      reader,
      `workspace-pin:${mode}:${targetId || "delegated"}:${document.target.source_id}`,
    );
  }
  async function workspaceTerminalRequest(body) {
    try { return await workspaceAction(body); }
    catch (error) {
      if (error?.status === 401) expireBrowserAccess();
      throw error;
    }
  }
  function clearWorkspaceSource() {
    workspaceViews.clearSource();
    setWorkspaceSource(null);
    setWorkspaceSourceMode(null);
    setWorkspaceEnabled(false);
  }
  function clearWorkspaceViews() {
    workspaceTargetRequest?.abort();
    workspaceTargetRequest = null;
    workspaceViews.clear();
    setWorkspaceSource(null);
    setWorkspaceSourceMode(null);
    setWorkspaceEnabled(false);
    setWorkspaceLocalSource(null);
    setWorkspaceTargets([]);
    setActiveWorkspaceTarget(null);
  }
  const captureDocumentPresentation = documentId => presentationControllers.get(documentId)?.capture() || null;
  const restoreDocumentPresentation = (documentId, state) => presentationControllers.get(documentId)?.restore(state) || false;
  const isDocumentRendered = documentId => activeTab() === documentId
    && Boolean(document.querySelector('.surface.code-surface:not([hidden]) .cm-editor'));
  const delegatedSurfaceDocking = createDelegatedSurfaceDocking({
    api: async (...args) => {
      try { return await api(...args); }
      catch (error) {
        if (error?.status === 401) expireBrowserAccess();
        throw error;
      }
    },
    views: workspaceViews,
    capture: captureDocumentPresentation,
    restore: restoreDocumentPresentation,
    isRendered: isDocumentRendered,
    onProgress: (documentId, active) => setDockingDocument(active ? documentId : null),
    onLinkReady: (documentId, url) => setDelegatedDocumentLink(current =>
      url ? { documentId, url } : current?.documentId === documentId ? null : current),
    onReceiveDocument: documentId => {
      setActiveTab(documentId);
      setMobileNav(false);
    },
  });
  async function receivePendingSurfaceDock() {
    if (!pendingSurfaceDockTicket || !paired()) return;
    const ticket = pendingSurfaceDockTicket;
    pendingSurfaceDockTicket = null;
    if (!teamInfo()?.delegated_surface_receive) {
      setError("This browser identity cannot receive delegated File/Review views. No view was opened.");
      return;
    }
    try {
      await preloadCodeSurfaces();
      await delegatedSurfaceDocking.receive(ticket);
    } catch (error) { setError(error.message); }
  }
  async function delegateWorkspaceDocument(documentId, recipientId) {
    setError("");
    try { return await delegatedSurfaceDocking.send(documentId, recipientId); }
    catch (error) { setError(error.message); return false; }
  }
  const documentDocking = createDocumentDocking({
    api, views: workspaceViews,
    onLinkReady: (documentId, url) => setHandoffLink(current =>
      url ? { documentId, url } : current?.documentId === documentId ? null : current),
    retireWindow: windowIdentity => {
      // Best-effort pagehide signal; owner also requires a fresh post-accept
      // receiver ACK, so lost unload packets never authorize origin closure.
      try {
        void fetch("/api/dock/retire", {
          method: "POST", credentials: "same-origin", cache: "no-store",
          keepalive: true,
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify(windowIdentity),
        }).catch(() => {});
      } catch {}
    },
    capture: captureDocumentPresentation,
    restore: restoreDocumentPresentation,
    currentOwner: () => {
      const scope = workspaceSource(), owner = snapshot();
      return scope && owner ? {
        source_id: scope.source_id, scope_id: scope.view_root.id,
        owner_epoch: owner.instance,
      } : null;
    },
    select: (containerId, documentId, kind) => {
      const navigator = kind === "review" ? "git" : "files";
      setSelectedContainers(current => ({ ...current, [navigator]: containerId }));
      setNav(navigator);
      showStandaloneDocument(documentId, kind);
      setMobileNav(false);
    },
    close: documentId => closeTab(documentId),
    popup: () => window.open("about:blank", "_blank"),
    onProgress: (documentId, active) => setDockingDocument(active ? documentId : null),
    isRendered: isDocumentRendered,
  });
  async function receivePendingDocumentDock() {
    if (!pendingDockTicket || !paired()) return;
    const ticket = pendingDockTicket;
    pendingDockTicket = null;
    if (!workspaceEnabled() || !workspaceSource()) {
      setError("The original read-only workspace owner is unavailable here. No view was transferred.");
      return;
    }
    try {
      await preloadCodeSurfaces();
      await documentDocking.receive(ticket);
    } catch (error) { setError(error.message); }
  }
  const agentViews = createAgentViews({
    read: async (target, { signal }) => {
      const lifetime = observationLifetime;
      try { return await api("/api/agent-view", target, 15000, { signal }); }
      catch (error) {
        if (lifetime !== observationLifetime) throw error;
        if (error.status === 401) expireBrowserAccess();
        else if (error.status === 403 && deniedCatalogRefresh !== lifetime) {
          deniedCatalogRefresh = lifetime;
          queueMicrotask(() => {
            if (lifetime !== observationLifetime) return;
            void loadSessions(lifetime).finally(() => { if (deniedCatalogRefresh === lifetime) deniedCatalogRefresh = null; });
          });
        }
        throw error;
      }
    },
    onChange: () => {
      setViewChange({});
      const live = new Set(agentViews.list().map(view => view.id));
      setTabs(current => {
        const removed = current.filter(tab => tab.kind === "agent-view" && !live.has(tab.id));
        for (const tab of removed) tabTargets.delete(tab.id);
        return removed.length ? current.filter(tab => tab.kind !== "agent-view" || live.has(tab.id)) : current;
      });
      const link = agentHandoffLink();
      if (link && !live.has(link.viewId)) setAgentHandoffLink(null);
      const moving = dockingAgentView();
      if (moving && !live.has(moving)) setDockingAgentView(null);
      if (activeTab().startsWith("agent-view-") && !live.has(activeTab())) setActiveTab("chat");
    },
  });
  const agentDocking = createAgentDocking({
    api: async (...args) => {
      try { return await api(...args); }
      catch (error) {
        if (error?.status === 401) expireBrowserAccess();
        throw error;
      }
    },
    agentViews,
    popup: () => window.open("about:blank", "_blank"),
    onProgress: (viewId, active) => setDockingAgentView(active ? viewId : null),
    onLinkReady: (viewId, url) => setAgentHandoffLink(current =>
      url ? { viewId, url } : current?.viewId === viewId ? null : current),
    onReceiveView: viewId => {
      upsertTab({ id: viewId, kind: "agent-view", title: "Delegated read-only view" });
      setMobileNav(false);
    },
  });
  async function receivePendingAgentDock() {
    if (!pendingAgentDockTicket || !paired()) return;
    const ticket = pendingAgentDockTicket;
    pendingAgentDockTicket = null;
    if (!teamInfo()?.delegated_agent_views) {
      setError("This browser identity cannot receive delegated Agent views. No view was opened.");
      return;
    }
    try { await agentDocking.receive(ticket); }
    catch (error) { setError(error.message); }
  }
  async function delegateAgentView(viewId, recipientId) {
    setError("");
    try { return await agentDocking.send(viewId, recipientId, { external: true }); }
    catch (error) { setError(error.message); return false; }
  }
  const pinnedIds = createMemo(() => { viewChange(); return agentViews.list().map(view => view.id); });
  const pinnedView = id => { viewChange(); return agentViews.get(id); };
  function clearRemoteAgentCatalog() {
    remoteAgentRequest?.abort();
    remoteAgentRequest = null;
    setRemoteAgentTarget("");
    setRemoteAgentListing(null);
    setRemoteAgentPending(false);
    setRemoteAgentError("");
  }
  const agentDescriptor = id => remoteAgentTargets().find(target => target.id === id && target.expires_at > Date.now() * 1000);
  const missingAgentGrant = id => remoteAgentTargets().some(target => target.id === id && target.expires_at <= Date.now() * 1000)
    ? "Remote Agent grant expired. Obtain a new grant." : "Remote Agent target is no longer admitted.";
  function expireRemoteAgentCatalog() {
    const selected = remoteAgentTarget();
    if (selected && !agentDescriptor(selected)) {
      clearRemoteAgentCatalog();
      setRemoteAgentError(missingAgentGrant(selected));
    } else if (remoteAgentRequest && performance.now() >= remoteAgentDeadline) {
      remoteAgentRequest.abort(); remoteAgentRequest = null;
      setRemoteAgentPending(false);
      setRemoteAgentError("Remote Agent discovery timed out. Refresh explicitly.");
    } else if (remoteAgentListing() && (remoteAgentListing().expiresAt <= Date.now() || performance.now() >= remoteAgentDeadline)) {
      setRemoteAgentListing(null);
      setRemoteAgentError("Remote Agent discovery expired; refresh to revalidate access.");
    }
  }
  const executeRemoteAgent = (id, command, options) => workspaceReaderFor("remote", id)(command, options);
  async function loadRemoteAgents(id) {
    clearRemoteAgentCatalog();
    if (!id) return false;
    const descriptor = agentDescriptor(id);
    if (!descriptor) { setRemoteAgentError(missingAgentGrant(id)); return false; }
    const lifetime = observationLifetime;
    const control = new AbortController();
    remoteAgentDeadline = performance.now() + AGENT_VIEW_LIMITS.expiryMs;
    remoteAgentRequest = control;
    setRemoteAgentTarget(id);
    setRemoteAgentPending(true);
    try {
      const listing = await discoverRemoteAgents(descriptor, (target_id, { signal }) =>
        api("/api/workspace/target/capabilities", { target_id }, 15000, { signal }), executeRemoteAgent,
        { signal: control.signal });
      expireRemoteAgentCatalog();
      if (lifetime !== observationLifetime || remoteAgentRequest !== control || !agentDescriptor(id)) return false;
      setRemoteAgentListing(listing);
      return true;
    } catch (error) {
      if (lifetime !== observationLifetime || remoteAgentRequest !== control) return false;
      if (error.status === 401) expireBrowserAccess();
      else setRemoteAgentError(error.message || "Remote Agent discovery unavailable.");
      return false;
    } finally {
      if (remoteAgentRequest === control) {
        remoteAgentRequest = null;
        setRemoteAgentPending(false);
      }
    }
  }
  function openRemoteAgent(item) {
    try {
      const listing = remoteAgentListing();
      const descriptor = agentDescriptor(remoteAgentTarget());
      if (!listing || !descriptor) throw new Error("Remote Agent selection expired; refresh explicitly.");
      workspaceViews.assertCanOpenDocument();
      const binding = remoteAgentReader(listing, descriptor, item, executeRemoteAgent, {
        admitted: () => Boolean(agentDescriptor(descriptor.id)),
      });
      const route = binding.route;
      const lifetime = observationLifetime;
      const read = async (...args) => {
        try { return await binding.read(...args); }
        catch (error) {
          // Only the catalog from this exact read source becomes stale.
          if (lifetime !== observationLifetime || args[1]?.signal?.aborted) throw error;
          const listed = remoteAgentListing()?.route;
          if (remoteAgentTarget() === route.target_id && ((error.status === 403 && remoteAgentRequest) ||
            (listed?.source_id === route.source_id && (listed.scope_id === route.scope_id || error.code === "source_changed")))) {
            remoteAgentRequest?.abort();
            remoteAgentRequest = null;
            setRemoteAgentPending(false);
            setRemoteAgentListing(null);
            setRemoteAgentError("Remote Agent listing no longer verified. Refresh discovery explicitly.");
          }
          throw error;
        }
      };
      const id = agentViews.openRemote({ ...binding, read });
      upsertTab({ id, kind: "agent-view", title: "Remote Agent view" });
      setMobileNav(false);
      void agentViews.refresh(id);
      return true;
    } catch (error) { setRemoteAgentError(error.message); return false; }
  }
  function clearAgentViews(reason, keepCatalogRequest = false) {
    if (!keepCatalogRequest && sessionCatalogRequest < Number.MAX_SAFE_INTEGER) sessionCatalogRequest += 1;
    agentViews.clear(reason);
    clearRemoteAgentCatalog();
    setViewSource(null);
    setSessions([]);
  }
  function expireBrowserAccess() {
    steering.reset();
    followup.reset();
    sideQuestion.clear();
    toolApproval.clear();
    setDraftFiles({ media: [], schema: null });
    setAcknowledging(false);
    observationLifetime = {};
    originalPrompt = null;
    promptLookup = null;
    setPromptReceipt(null);
    setPosting(false);
    const expiredSource = source;
    source = null;
    expiredSource?.close();
    clearAgentViews("Browser access expired.");
    clearWorkspaceViews();
    setBrowserInvite(null);
    setHandoffLink(null);
    setDelegatedDocumentLink(null);
    setAgentHandoffLink(null);
    setDelegationRecipients([]);
    setPairedBrowserMode(false);
    clearTimeout(browserInviteExpiry);
    setPaired(false);
    setOnline(false);
    setConnection("Not paired");
  }
  function tabTitle(tab) {
    if (tab.kind === "file" || tab.kind === "review") {
      const document = workspaceDocument(tab.id);
      return document?.data ? (tab.kind === "review" ? "Diff: " : "") + basename(document.data.path || "file") : tab.title;
    }
    if (tab.kind !== "agent-view") return tab.title;
    const view = pinnedView(tab.id);
    const data = view?.snapshot;
    return data ? `${view.remote ? "Remote" : "View"}: ${data.title || "Untitled"} · ${data.branch_name}` : tab.title;
  }
  function tabDescription(tab) {
    if (tab.kind !== "file" && tab.kind !== "review") return tabTitle(tab);
    const document = workspaceDocument(tab.id);
    if (!document?.data) return tabTitle(tab);
    const owner = workspaceContainer(document.containerId);
    const peers = workspaceContainers().filter(container => container.kind === owner?.kind);
    const position = peers.findIndex(container => container.id === document.containerId) + 1;
    return [tabTitle(tab), document.data.root || owner?.label, document.data.path, document.data.basis,
      owner ? `${owner.kind === "files" ? "Files" : "Git"} view ${position}` : ""].filter(Boolean).join(" · ");
  }
  function pulseAgentViews() {
    workspaceViews.expire();
    agentViews.expire();
    expireRemoteAgentCatalog();
    if (document.hidden) return;
    const now = performance.now();
    for (const view of agentViews.list().slice().sort((a, b) => a.refreshAt - b.refreshAt)) {
      if (view.remote && (view.id !== activeTab() || !["idle", "ready"].includes(view.status))) continue;
      if (!view.pending && view.refreshAt <= now) void agentViews.refresh(view.id);
    }
  }
  createEffect(on(() => snapshot()?.instance, (instance, previous) => {
    if (previous && instance !== previous) {
      promptLookup = null;
      setPromptReceipt(null);
      originalPrompt = null;
      clearAgentViews("Owner changed; reopen the read-only view.");
      clearWorkspaceSource();
    }
  }));


  const choices = createMemo(() => accountChoices(snapshot()));
  const surface = createMemo(() =>
    tabs().find(tab => tab.id === activeTab()) || tabs()[0] || { id: "chat", kind: "chat", title: "Agent" }
  );
  const activeFilePath = containerId => {
    const documentId = containedDocuments()[containerId];
    const document = documentId ? workspaceDocument(documentId) : null;
    return document?.kind === "file" && document.data ? document.data.path : null;
  };
  createEffect(() => {
    const id = activeTab();
    void tabs();
    queueMicrotask(() => {
      if (activeTab() === id) {
        tabTargets.get(id)?.parentElement?.scrollIntoView({ block: "nearest", inline: "nearest" });
      }
    });
  });
  const currentSession = createMemo(() => {
    const id = snapshot()?.saved?.session_id;
    return id ? sessions().find(session => session.id === id) || null : null;
  });
  const agentTabTitle = createMemo(() => {
    const value = snapshot()?.saved?.title?.trim();
    return value ? `Agent: ${value}` : "Agent";
  });
  createEffect(() => {
    const nextTitle = agentTabTitle();
    setTabs(current => {
      const chat = current.find(tab => tab.id === "chat");
      if (!chat || chat.title === nextTitle) return current;
      return current.map(tab => tab.id === "chat" ? { ...tab, title: nextTitle } : tab);
    });
  });
  const teamSharing = createMemo(() => Boolean(teamInfo()?.peer_sharing && snapshot()?.saved));
  const sharedActive = createMemo(() => Boolean(sharedDraft() && sharedClient?.active?.()));
  const draftRetargetRequired = createMemo(() => Boolean(snapshot()) && !sharedActive()
    && draftTargetChanged(draftOrigin(), snapshot(), prompt(), hasDraftFiles()));

  // Keep only a target key: an unsent draft must never retain old history.
  function draftTarget(value = snapshot()) {
    return value ? {
      instance: value.instance,
      saved: value.saved ? {
        session_id: value.saved.session_id,
        branch_id: value.saved.branch_id,
      } : null,
    } : null;
  }

  function sameDraftTarget(left, right) {
    return left === right || Boolean(left && right && !draftTargetChanged(left, right, "draft"));
  }

  function setPrompt(value, origin = undefined) {
    if (!value.trim() && !hasDraftFiles()) setDraftOrigin(null);
    else if (origin) setDraftOrigin(origin);
    else if (!draftOrigin()) setDraftOrigin(draftTarget());
    return setPromptValue(value);
  }

  function useDraftHere() {
    const current = snapshot();
    if (!current || sharedActive() || (!prompt().trim() && !hasDraftFiles())) return;
    setDraftOrigin(draftTarget(current));
    setError("");
    composerTextarea?.focus();
  }

  createEffect(() => {
    const all = choices();
    if (!all.length) {
      setAccount(null);
      return;
    }
    const current = account();
    if (!current || !all.some(choice => choice.account_id === current.account_id && choice.model === current.model)) {
      const preferred =
        all.find(choice => choice.account_id === snapshot()?.profile && choice.model === snapshot()?.model) ||
        all[0];
      setAccount(preferred);
    }
  });

  async function detectTeam(lifetime = observationLifetime) {
    try {
      const info = await api("/api/team/me");
      if (lifetime !== observationLifetime) return null;
      setTeamInfo(info || null);
      if (info?.delegated_agent_views) {
        try {
          const value = await api("/api/team/delegation/recipients");
          if (lifetime !== observationLifetime) return null;
          setDelegationRecipients(value.participants || []);
        } catch {
          if (lifetime !== observationLifetime) return null;
          setDelegationRecipients([]);
        }
      } else setDelegationRecipients([]);
      if (!info?.peer_sharing) {
        setCollaborators([]);
        setCollaboration(null);
        return info || null;
      }
      try {
        const value = await api("/api/team/collaborators");
        if (lifetime !== observationLifetime) return null;
        setCollaborators(value.participants || []);
      } catch {
        if (lifetime !== observationLifetime) return null;
        setCollaborators([]);
      }
      return info;
    } catch {
      if (lifetime !== observationLifetime) return null;
      setTeamInfo(null);
      setDelegationRecipients([]);
      setCollaborators([]);
      setCollaboration(null);
      return null;
    }
  }

  async function loadCollaboration(lifetime = observationLifetime) {
    if (lifetime !== observationLifetime) return null;
    if (!teamInfo()?.peer_sharing || !snapshot()?.saved) {
      setCollaboration(null);
      return null;
    }
    try {
      const value = await api("/api/team/session/collaboration");
      if (lifetime !== observationLifetime) return null;
      setCollaboration(value);
      return value;
    } catch {
      if (lifetime !== observationLifetime) return null;
      setCollaboration(null);
      return null;
    }
  }

  async function loadSessions(lifetime = observationLifetime) {
    if (lifetime !== observationLifetime) return;
    if (sessionCatalogRequest >= Number.MAX_SAFE_INTEGER) {
      clearAgentViews("Session list lifetime exhausted; reload the browser.");
      setSessions([]);
      return;
    }
    const ticket = ++sessionCatalogRequest;
    try {
      const catalog = await api("/api/sessions");
      if (lifetime !== observationLifetime || ticket !== sessionCatalogRequest || catalog.source_epoch !== snapshot()?.instance) return;
      const nextSource = typeof catalog.store_id === "string" && catalog.store_id
        ? { store_id: catalog.store_id, source_epoch: catalog.source_epoch } : null;
      const currentSource = viewSource();
      if (currentSource && (currentSource.store_id !== nextSource?.store_id || currentSource.source_epoch !== nextSource?.source_epoch)) {
        clearAgentViews("Store changed; reopen the read-only view.", true);
      }
      setViewSource(nextSource);
      const own = (catalog.sessions || []).map(session => ({
        ...session,
        shared: false,
      }));
      let shared = [];
      if (teamInfo()?.peer_sharing) {
        try {
          shared = ((await api("/api/team/shared-sessions")).sessions || []).map(session => ({
            ...session,
            shared: true,
          }));
        } catch {}
      }
      const installed = viewSource();
      if (lifetime !== observationLifetime || ticket !== sessionCatalogRequest || catalog.source_epoch !== snapshot()?.instance
        || installed?.store_id !== nextSource?.store_id || installed?.source_epoch !== nextSource?.source_epoch) return;
      const seen = new Set();
      setSessions([...own, ...shared].filter(session => {
        if (seen.has(session.id)) return false;
        seen.add(session.id);
        return true;
      }));
    } catch (error) {
      if (lifetime !== observationLifetime) return;
      if (ticket === sessionCatalogRequest && error.status === 401) expireBrowserAccess();
      else if (ticket === sessionCatalogRequest && error.status === 403) clearAgentViews("Session read access changed.");
    }
  }

  async function connectWorkspace(lifetime = observationLifetime) {
    const owner = snapshot()?.instance;
    const discovery = workspaceDiscoveryLifetime;
    try {
      const local = await api("/api/workspace");
      if (lifetime !== observationLifetime || discovery !== workspaceDiscoveryLifetime || owner !== snapshot()?.instance) return;
      if (local?.enabled && local.instance !== owner) return;
      const targets = normalizeWorkspaceTargets(local?.targets);
      const localCapabilities = local?.enabled ? Object.freeze({ ...local.capabilities }) : null;
      setWorkspaceTargets(targets);
      workspaceViews.revalidateTargets(targets);
      expireRemoteAgentCatalog();
      setWorkspaceLocalSource(localCapabilities);

      const selected = activeWorkspaceTarget();
      if (selected && selected !== "local") {
        if (!targets.some(target => target.id === selected)) {
          workspaceTargetRequest?.abort();
          workspaceTargetRequest = null;
          setError("The selected remote Workspace target is no longer admitted.");
        }
        // Discovery is passive. Never replace an existing source (or choose
        // Local) just because the browser transport reconnected.
        return;
      }

      if (localCapabilities) {
        installWorkspaceSource(localCapabilities, "ordinary", "local");
        return;
      }

      if (teamInfo()?.delegated_surface_views) {
        const delegated = await api("/api/team/delegation/surface");
        if (lifetime !== observationLifetime || discovery !== workspaceDiscoveryLifetime || owner !== snapshot()?.instance) return;
        if (delegated?.enabled) {
          workspaceRetargeting = true;
          try { workspaceViews.setSource(delegated.capabilities); } finally { workspaceRetargeting = false; }
          setWorkspaceSourceMode("team-delegated");
          setWorkspaceSource({ ...delegated.capabilities });
          setWorkspaceEnabled(true);
          setActiveWorkspaceTarget(null);
          return;
        }
      }

      clearWorkspaceSource();
      setActiveWorkspaceTarget(null);
      if (nav() !== "sessions") setNav("sessions");
    } catch (error) {
      if (lifetime !== observationLifetime || discovery !== workspaceDiscoveryLifetime || owner !== snapshot()?.instance) return;
      if (error.status === 401) expireBrowserAccess();
      else if (error.status === 403) clearWorkspaceSource();
      else setError(error.message || "Workspace source unavailable.");
      if (!workspaceEnabled() && nav() !== "sessions") setNav("sessions");
    }
  }

  const presenceClientId = "web-" + crypto.randomUUID();

  function detachSharedDraft({ keepText = true, message = "" } = {}) {
    const text = sharedClient?.currentText?.() ?? prompt();
    const origin = sharedDraftOrigin;
    sharedClient?.destroy?.();
    sharedClient = null;
    sharedDraftOrigin = null;
    setSharedDraft(null);
    setSharedPresence([]);
    setPublishChoice(false);
    if (keepText) setPrompt(text, origin);
    if (message) setError(message);
  }

  async function leaveSharedDraft(keepText = true) {
    const current = sharedDraft();
    if (current) {
      try {
        await api("/api/team/draft/presence", {
          draft_id: current.draft_id,
          generation: current.generation,
          client_id: presenceClientId,
          cursor_anchor: 0,
          cursor_head: 0,
          active: false,
        });
      } catch {}
    }
    detachSharedDraft({ keepText });
  }

  async function ensureSharedClient() {
    if (sharedClient) return sharedClient;
    const module = await import("./multiplayer.js");
    sharedClient = module.createSharedDraftClient({
      api,
      onText: value => setPrompt(value, sharedDraftOrigin),
      onState: value => {
        if (sharedDraftOrigin && value.target) {
          sharedDraftOrigin = draftTarget({ instance: sharedDraftOrigin.instance, saved: value.target });
          if (prompt().trim()) setDraftOrigin(sharedDraftOrigin);
        }
        setSharedDraft(value);
      },
      onError: error => {
        const text = sharedClient?.currentText?.() ?? prompt();
        const origin = sharedDraftOrigin;
        sharedClient?.destroy?.();
        sharedClient = null;
        sharedDraftOrigin = null;
        setSharedDraft(null);
        setSharedPresence([]);
        setPrompt(text, origin);
        setError(
          error?.status === 409
            ? "The shared prompt changed or was sealed. Your local edit is still here as a private draft."
            : (error?.message || "Shared draft update failed; your local text was kept private."),
        );
      },
    });
    return sharedClient;
  }

  async function loadPresence(lifetime = observationLifetime) {
    const current = sharedDraft();
    if (!current) {
      setSharedPresence([]);
      return;
    }
    try {
      const value = await api("/api/team/draft/presence/list", {
        draft_id: current.draft_id,
        generation: current.generation,
      });
      if (lifetime !== observationLifetime) return;
      setSharedPresence(value.presence || []);
    } catch {
      if (lifetime !== observationLifetime) return;
      setSharedPresence([]);
    }
  }

  async function publishPresence(active = true) {
    const current = sharedDraft();
    if (!current || !sharedClient?.active?.()) return;
    const anchor = active ? (composerTextarea?.selectionStart ?? 0) : 0;
    const head = active ? (composerTextarea?.selectionEnd ?? anchor) : 0;
    try {
      await api("/api/team/draft/presence", {
        draft_id: current.draft_id,
        generation: current.generation,
        client_id: presenceClientId,
        cursor_anchor: anchor,
        cursor_head: head,
        active,
      });
      presenceLastSent = Date.now();
    } catch {}
  }

  function queuePresence() {
    if (!sharedActive()) return;
    const elapsed = Date.now() - presenceLastSent;
    if (elapsed >= 150) {
      void publishPresence(true);
      return;
    }
    clearTimeout(presencePending);
    presencePending = setTimeout(() => void publishPresence(true), 150 - elapsed);
  }

  async function beginCollaboration({ publishPrivate = false } = {}) {
    if (!teamSharing() || sharedActive() || draftRetargetRequired()) return;
    if (hasDraftFiles()) {
      setError("Remove the private media and answer schema before joining a shared draft.");
      return;
    }
    const privateText = prompt();
    const origin = draftOrigin();
    const target = draftTarget();
    const lifetime = observationLifetime;
    if (!publishPrivate && needsDraftPublicationConsent(privateText, sharedActive())) {
      setPublishChoice(true);
      setCollabPanel(true);
      return;
    }
    setError("");
    try {
      const opened = await api("/api/team/draft/open", { activate_auto: true });
      const client = await ensureSharedClient();
      const openedTarget = draftTarget({ instance: target.instance, saved: opened.target });
      if (lifetime !== observationLifetime || prompt() !== privateText || hasDraftFiles()
        || !sameDraftTarget(origin, draftOrigin()) || !sameDraftTarget(target, draftTarget())
        || !sameDraftTarget(target, openedTarget)) {
        throw new Error("The active Agent or draft changed. Review the draft before sharing it here.");
      }
      sharedDraftOrigin = openedTarget;
      client.install(opened);
      if (publishPrivate && privateText) {
        client.setText(privateText);
        await client.flush();
      }
      setPublishChoice(false);
      setCollabPanel(true);
      await loadPresence();
      queuePresence();
    } catch (error) {
      setError(error.message);
    }
  }

  async function setCollaborationMode(mode) {
    try {
      const value = await api("/api/team/session/mode", { mode });
      setCollaboration(current => ({ ...(current || {}), policy: value.policy }));
      if (mode === "off" && sharedActive()) await leaveSharedDraft(true);
      await Promise.allSettled([loadCollaboration(), loadSessions()]);
    } catch (error) {
      setError(error.message);
    }
  }

  async function setParticipantShare(participantId, enabled) {
    try {
      const currentMode = collaboration()?.policy?.mode || "off";
      const value = await api("/api/team/session/share", {
        participant_id: participantId,
        enabled,
        mode: enabled && currentMode === "off" ? "on" : undefined,
      });
      if (value.policy) {
        setCollaboration(current => ({ ...(current || {}), policy: value.policy }));
      }
      await Promise.allSettled([loadCollaboration(), loadSessions()]);
    } catch (error) {
      setError(error.message);
    }
  }

  function connectEvents(lifetime = observationLifetime) {
    if (lifetime !== observationLifetime) return;
    const previous = source;
    source = null;
    previous?.close();
    const connection = new EventSource("/api/events");
    source = connection;
    const current = () => lifetime === observationLifetime && source === connection;
    const listen = (name, callback) => connection.addEventListener(name, event => { if (current()) callback(event); });
    connection.onopen = () => { if (current()) { setOnline(true); setConnection("Connected"); void inspectPromptReceipt(); void steering.inspect(); void followup.inspect(); } };
    connection.onerror = () => { if (current()) { setOnline(false); setConnection("Reconnecting…"); } };
    listen("snapshot", event => {
      try {
        setSnapshot(current => acceptSnapshot(current, JSON.parse(event.data)));
        setPaired(true);
        void sideQuestion.inspect();
        void detectTeam(lifetime).then(() => {
          if (current()) return Promise.allSettled([loadSessions(lifetime), loadCollaboration(lifetime)]);
        });
      } catch {
        void refresh();
      }
    });
    listen("changed", event => {
      try { if (JSON.parse(event.data).side_changed) void sideQuestion.inspect(); } catch {}
      void refresh(false);
    });
    listen("context_revoked", () => {
      sideQuestion.clear();
      toolApproval.clear();
      promptLookup = null;
      setPromptReceipt(null);
      void inspectPromptReceipt();
      clearAgentViews("Read access changed; reopen permitted views.");
      clearWorkspaceSource();
      void refresh(false);
    });
    listen("delta", event => {
      try {
        const next = acceptDelta(snapshot(), Number(event.lastEventId), JSON.parse(event.data));
        if (next.resync) void refresh(false);
        else if (next.applied) setSnapshot(next.snapshot);
      } catch {
        void refresh(false);
      }
    });
    listen("draft_changed", event => {
      try {
        const value = JSON.parse(event.data);
        if (sharedClient?.applyRemote?.(value)) {
          setSharedDraft(current => current && Number.isSafeInteger(value.accepted_revision)
            ? { ...current, accepted_revision: Math.max(current.accepted_revision, value.accepted_revision) }
            : current);
        }
      } catch {}
    });
    listen("draft_presence_changed", () => {
      if (sharedActive()) void loadPresence(lifetime);
    });
    listen("draft_scope_changed", () => {
      void Promise.allSettled([loadCollaboration(lifetime), loadSessions(lifetime)]);
      if (sharedActive()) {
        void sharedClient.refresh().catch(() => {
          if (!current()) return;
          detachSharedDraft({
            keepText: true,
            message: "Collaboration access changed. Your local text remains private.",
          });
        });
      }
    });
    listen("draft_submitted", () => {
      if (sharedActive()) void sharedClient.refresh().catch(() => undefined);
    });
    listen("draft_settled", () => {
      const saved = snapshot()?.saved;
      if (!saved) return;
      const shared = Boolean(currentSession()?.shared);
      void openSession(saved.session_id, saved.branch_name || saved.branch_id, shared, {
        preserveDraft: false,
        quiet: true,
      });
    });
    listen("auth_expired", expireBrowserAccess);
  }

  async function issueBrowserInvite() {
    setError("");
    try {
      const result = await api("/api/browser/invite", {});
      if (!/^[a-f0-9]{64}$/u.test(result.code) || result.role !== "same_owner_browser") {
        throw new Error("Owner returned an invalid browser invitation.");
      }
      clearTimeout(browserInviteExpiry);
      setBrowserInvite({ code: result.code });
      const lifetime = Math.min(300, Math.max(1, Number(result.expires_in_seconds) || 1));
      browserInviteExpiry = setTimeout(() => setBrowserInvite(current =>
        current?.code === result.code ? null : current), lifetime * 1000);
    } catch (error) { setError(error.message); }
  }
  async function cancelBrowserInvite() {
    try {
      const response = await api("/api/browser/invite/revoke", {});
      if (!response.revoked) throw new Error("Owner did not confirm invitation cancellation.");
      clearTimeout(browserInviteExpiry);
      setBrowserInvite(null);
    } catch (error) { setError(error.message); }
  }
  async function copyPrivateLink(value) {
    try { await navigator.clipboard.writeText(value); }
    catch { setError("Unable to copy automatically. Select the displayed value and copy it."); }
  }
  async function loadPresentation() {
    try {
      const config = await api("/api/settings");
      if (config?.ui) setPresentationUi(normalizedUi(config.ui));
      if (config?.local_single_user) setPairedBrowserMode(false);
    } catch (error) {
      // LocalWeb alone serves Settings. A paired web owner is deliberately
      // restricted from provider Settings but can explicitly invite siblings.
      if (error?.status === 403) setPairedBrowserMode(true);
    }
  }

  async function refresh(reconnect = true) {
    let lifetime = observationLifetime;
    try {
      const next = await api("/api/session");
      if (lifetime !== observationLifetime) return;
      setSnapshot(current => acceptSnapshot(current, next));
      setPaired(true);
      setError("");
      setConnection("Connected");
      setOnline(true);
      if (reconnect || awaitingPromptReceipt() || promptReceipt()?.receipt?.state === "accepted") void inspectPromptReceipt();
      await detectTeam(lifetime);
      if (lifetime !== observationLifetime) return;
      await Promise.allSettled([loadSessions(lifetime), connectWorkspace(lifetime), loadCollaboration(lifetime)]);
      if (lifetime !== observationLifetime) return;
      if (reconnect) connectEvents(lifetime);
    } catch (e) {
      if (lifetime !== observationLifetime) return;
      if (e.status === 401) {
        expireBrowserAccess();
        lifetime = observationLifetime;
        try {
          const config = await api("/api/settings");
          if (lifetime !== observationLifetime) return;
          if (config?.local_single_user) {
            if (config.ui) setPresentationUi(normalizedUi(config.ui));
            const next = await api("/api/session");
            if (lifetime !== observationLifetime) return;
            setSnapshot(next);
            setPaired(true);
            setSettings(!next?.identity);
            connectEvents(lifetime);
            await detectTeam(lifetime);
            if (lifetime !== observationLifetime) return;
            await Promise.allSettled([loadSessions(lifetime), connectWorkspace(lifetime), loadCollaboration(lifetime)]);
            return;
          }
        } catch {
          if (lifetime !== observationLifetime) return;
        }
        setPaired(false);
        setConnection("Not paired");
        setOnline(false);
      } else {
        setError(e.message);
      }
    }
  }

  onMount(() => {
    const pulse = setInterval(pulseAgentViews, 500);
    const wake = () => pulseAgentViews();
    const presentationKey = event => {
      if (event.defaultPrevented || event.isComposing || event.altKey || event.ctrlKey || event.metaKey || event.shiftKey) return;
      if (event.key !== "F2" || document.querySelector('[aria-modal="true"]')) return;
      event.preventDefault();
      togglePresentationMode();
    };
    document.addEventListener("visibilitychange", wake);
    window.addEventListener("focus", wake);
    window.addEventListener("keydown", presentationKey);
    const retireDockOnPageHide = () => documentDocking.retire();
    window.addEventListener("pagehide", retireDockOnPageHide);
    onCleanup(() => {
      window.removeEventListener("pagehide", retireDockOnPageHide);
      window.removeEventListener("keydown", presentationKey);
      clearInterval(pulse);
      document.removeEventListener("visibilitychange", wake);
      window.removeEventListener("focus", wake);
    });
    void loadPresentation();
    finishBoot();
    void refresh().then(() => {
      void receivePendingDocumentDock();
      void receivePendingSurfaceDock();
      void receivePendingAgentDock();
    });
  });
  onCleanup(() => {
    clearTimeout(browserInviteExpiry);
    documentDocking.dispose();
    delegatedSurfaceDocking.dispose();
    agentDocking.dispose();
    presentationControllers.clear();
    observationLifetime = {};
    const previous = source;
    source = null;
    previous?.close();
    clearRemoteAgentCatalog();
    agentViews.dispose();
    workspaceViews.dispose();
    clearTimeout(presencePending);
    if (sharedActive()) void publishPresence(false);
    sharedClient?.destroy?.();
  });

  async function pair(event) {
    event.preventDefault();
    setError("");
    try {
      await api("/api/pair", { code: pairCode().trim() });
      setPairedBrowserMode(true);
      setPairCode("");
      await refresh();
      await receivePendingDocumentDock();
      await receivePendingSurfaceDock();
      await receivePendingAgentDock();
    } catch (e) {
      setError(e.message);
    }
  }

  function showNav(kind) {
    if (kind !== "sessions" && !workspaceEnabled()) {
      setError("Start aw with workspace surfaces enabled to browse Files or Git.");
      return false;
    }
    if (kind !== "sessions") void preloadCodeSurfaces().catch(() => {});
    setNav(kind);
    if (kind !== "sessions" && !selectedContainers()[kind]) {
      try { ensureWorkspaceContainer(kind); }
      catch (error) { setError(error.message); }
    }
    setMobileNav(false);
    return true;
  }

  function ensureWorkspaceContainer(kind) {
    const current = selectedContainers()[kind];
    if (current && workspaceViews.getContainer(current)) return current;
    const id = workspaceViews.openContainer(kind);
    setSelectedContainers(value => ({ ...value, [kind]: id }));
    return id;
  }

  async function newWorkspaceContainer(kind) {
    const lifetime = observationLifetime;
    const owner = snapshot()?.instance;
    try {
      if (!workspaceSource()) await connectWorkspace();
      if (lifetime !== observationLifetime || owner !== snapshot()?.instance) return false;
      const id = workspaceViews.openContainer(kind);
      setSelectedContainers(value => ({ ...value, [kind]: id }));
      return id;
    } catch (error) { setError(error.message); return false; }
  }

  function closeWorkspaceContainer(kind) {
    const id = selectedContainers()[kind];
    if (id) workspaceViews.closeContainer(id);
  }

  async function searchWorkspaceFiles(id, query, { signal }) {
    if (workspaceViews.getContainer(id)?.kind !== "files") throw new Error("The Files view closed. Reopen the palette to choose another view.");
    const result = await workspaceViews.searchFiles(id, query, 40, { signal });
    return { entries: (result?.entries || []).map(entry => ({ ...entry, containerId: id })) };
  }

  function setPresentationMode(mode) {
    const next = mode === "minimal" ? "minimal" : "workspace";
    if (next === appMode()) return;
    if (next === "minimal") {
      workspaceReturnTab = activeTab();
      setImmersiveDocumentId(null);
      setActiveTab("chat");
      setMobileNav(false);
    } else if (tabs().some(tab => tab.id === workspaceReturnTab)) {
      setActiveTab(workspaceReturnTab);
    }
    setAppMode(next);
    try { localStorage.setItem("aw.presentation.mode", next); } catch {}
    queueMicrotask(() => next === "minimal" ? composerTextarea?.focus({ preventScroll: true }) : tabTargets.get(activeTab())?.focus({ preventScroll: true }));
  }

  function togglePresentationMode() {
    setPresentationMode(appMode() === "minimal" ? "workspace" : "minimal");
  }

  createEffect(() => {
    const documentId = immersiveDocumentId();
    if (documentId && activeTab() !== documentId) setImmersiveDocumentId(null);
  });

  function showChat() {
    setActiveTab("chat");
    setMobileNav(false);
    return true;
  }

  function focusPaletteSurface(target) {
    queueMicrotask(() => {
      if (target === "chat") composerTextarea?.focus();
      else if (target === "tab") tabTargets.get(activeTab())?.focus();
      else if (target === "settings") document.querySelector('.modal[role="dialog"] button')?.focus();
      else if (target === "nav") {
        if (window.matchMedia("(max-width: 820px)").matches) setMobileNav(true);
        document.querySelector('.scoped-navigator:not([hidden]) .navigator input, .scoped-navigator:not([hidden]) .navigator button')?.focus();
      }
    });
  }

  function activateWorkspaceTab(id) {
    const tab = tabs().find(item => item.id === id);
    if (tab?.containerId && (tab.kind === "files-container" || tab.kind === "git-container")) {
      const kind = tab.kind === "files-container" ? "files" : "git";
      setSelectedContainers(current => ({ ...current, [kind]: tab.containerId }));
      setNav(kind);
    } else if (tab?.kind === "review-layout" || tab?.kind === "build-layout"
      || tab?.kind === "chat" || tab?.kind === "agent-view") {
      setNav("sessions");
    }
    setActiveTab(id);
  }

  function upsertTab(tab) {
    setTabs(current => {
      const index = current.findIndex(item => item.id === tab.id);
      if (index < 0) return [...current, tab];
      const next = current.slice();
      next[index] = { ...next[index], ...tab };
      return next;
    });
    setActiveTab(tab.id);
  }

  function breakOutDocument(id) {
    const document = workspaceViews.getDocument(id);
    if (!document) return false;
    if (!document.delegated && !document.pinned && !pinWorkspaceDocument(id)) {
      setError("Could not pin this document to its exact Workspace target.");
      return false;
    }
    showStandaloneDocument(id, document.kind);
    return true;
  }

  // Presentation only: a received Review need not own a Git navigator scope.
  function showStandaloneDocument(id, kind) {
    setBrokenOutDocuments(current => new Set(current).add(id));
    upsertTab({ id, kind, title: kind === "file" ? "File" : "Diff" });
  }

  function toggleContainerMax(containerId, pane) {
    setMaximizedPanes(current => {
      const next = { ...current };
      if (next[containerId] === pane) delete next[containerId];
      else next[containerId] = pane;
      return next;
    });
  }

  function toggleReviewMax(pane) {
    setReviewMaximizedPane(current => current === pane ? null : pane);
  }

  function closeTab(id) {
    if (id === "chat") return;
    const current = tabs();
    const tab = current.find(item => item.id === id);
    if (tab?.kind === "files-container" || tab?.kind === "git-container"
      || tab?.kind === "review-layout" || tab?.kind === "build-layout") return;
    const wasActive = activeTab() === id;
    const index = current.findIndex(item => item.id === id);
    if (agentViews.get(id)) agentViews.close(id);
    if (immersiveDocumentId() === id) setImmersiveDocumentId(null);
    const document = workspaceViews.getDocument(id);
    const containedOwner = document?.containerId && containedDocuments()[document.containerId] === id
      ? document.containerId : null;
    if (document) {
      if (containedOwner) {
        workspaceViews.unpinDocument(id);
        setBrokenOutDocuments(currentSet => {
          const nextSet = new Set(currentSet);
          nextSet.delete(id);
          return nextSet;
        });
      } else workspaceViews.closeDocument(id);
    }
    const next = current.filter(item => item.id !== id);
    setTabs(next);
    tabTargets.delete(id);
    if (wasActive) {
      if (containedOwner) setActiveTab(containerTabId(containedOwner));
      else {
        const replacement = next[Math.min(index, next.length - 1)] || next[0];
        setActiveTab(replacement?.id || "chat");
      }
    }
    tabTargets.get(activeTab())?.focus();
  }

  function onTabKeyDown(event, id) {
    if (event.altKey || event.ctrlKey || event.metaKey) return;
    const current = tabs();
    const index = current.findIndex(tab => tab.id === id);
    if (index < 0) return;
    let next;
    switch (event.key) {
      case "ArrowLeft": next = (index + current.length - 1) % current.length; break;
      case "ArrowRight": next = (index + 1) % current.length; break;
      case "Home": next = 0; break;
      case "End": next = current.length - 1; break;
      default: return;
    }
    event.preventDefault();
    activateWorkspaceTab(current[next].id);
    tabTargets.get(current[next].id)?.focus();
  }

  function startSidebarResize(event) {
    if (window.matchMedia("(max-width: 820px)").matches) return;
    resizingSidebar = true;
    event.currentTarget.setPointerCapture?.(event.pointerId);
    document.body.classList.add("resizing-sidebar");
  }

  function moveSidebarResize(event) {
    if (!resizingSidebar) return;
    const width = Math.min(440, Math.max(240, event.clientX));
    setSidebarWidth(width);
  }

  function stopSidebarResize(event) {
    if (!resizingSidebar) return;
    resizingSidebar = false;
    event.currentTarget.releasePointerCapture?.(event.pointerId);
    document.body.classList.remove("resizing-sidebar");
    try { localStorage.setItem("aw.sidebar.width", String(sidebarWidth())); } catch {}
  }

  async function openSession(sessionId, branch, shared = false, options = {}) {
    const current = snapshot();
    if (!current) return false;
    if (current.saved?.session_id === sessionId &&
        (current.saved.branch_id === branch || current.saved.branch_name === branch)) {
      return showChat();
    }
    const preserveDraft = options.preserveDraft !== false;
    const original = prompt();
    const origin = draftOrigin();
    const target = draftTarget(current);
    const lifetime = observationLifetime;
    const files = draftFiles();
    const consent = !options.quiet && Boolean(original.trim() || hasDraftFiles());
    if (consent && !confirm("Open another branch and keep this unsent draft?")) return false;
    try {
      if (sharedActive()) await leaveSharedDraft(preserveDraft);
      const path = shared ? "/api/team/session/open-shared" : "/api/session/open";
      const next = await api(path, {
        expected_revision: current.revision,
        session_id: sessionId,
        branch,
      });
      if (lifetime !== observationLifetime) return false;
      const keepConsent = consent && prompt() === original && draftFiles() === files
        && sameDraftTarget(origin, draftOrigin())
        && (sameDraftTarget(target, draftTarget()) || sameDraftTarget(draftTarget(next), draftTarget()));
      const installed = setSnapshot(value => acceptSnapshot(value, next));
      if (keepConsent && sameDraftTarget(draftTarget(next), draftTarget(installed))) {
        setDraftOrigin(draftTarget(installed));
      }
      setActiveTab("chat");
      setMobileNav(false);
      await Promise.allSettled([loadSessions(), loadCollaboration()]);
      return true;
    } catch (e) {
      setError(e.message);
      return false;
    }
  }

  async function newChat() {
    const current = snapshot();
    if (!current || sessionBusy(current)) return false;
    const original = prompt();
    const origin = draftOrigin();
    const lifetime = observationLifetime;
    const files = draftFiles();
    if ((original.trim() || hasDraftFiles()) && !confirm("Start a new chat? Your unsent draft will be cleared.")) return false;
    try {
      const next = await api("/api/reset", { expected_revision: current.revision });
      if (lifetime !== observationLifetime) return false;
      if (prompt() === original && draftOrigin() === origin && draftFiles() === files) {
        setDraftFiles({ media: [], schema: null });
        setPrompt("");
      }
      setSnapshot(next);
      showChat();
      await loadSessions();
      return true;
    } catch (e) {
      setError(e.message);
      return false;
    }
  }

  function forgetPromptReceipt() {
    promptLookup = null;
    originalPrompt = null;
    setPromptReceipt(null);
    setPromptId(null);
    setVolatilePromptId(false);
    try { sessionStorage.removeItem(promptReceiptStorageKey); } catch {}
  }

  function clearSentDraft() {
    if (originalPrompt && !sharedActive() && prompt() === originalPrompt.body.prompt
        && draftOrigin() === originalPrompt.origin && draftFiles() === originalPrompt.files) {
      setDraftFiles({ media: [], schema: null });
      setPrompt("");
    }
    originalPrompt = null;
  }

  async function inspectPromptReceipt() {
    const id = promptId(), lifetime = observationLifetime;
    if (!id || posting() || !paired()) return;
    if (promptLookup) {
      promptLookup.refresh = true;
      return;
    }
    const ticket = promptLookup = { refresh: false };
    try {
      const data = await api("/api/prompts/receipt", { request_id: id }, 15000, { reviver: preservePromptNumbers });
      if (ticket !== promptLookup || lifetime !== observationLifetime || id !== promptId()) return;
      if (data.receipt === null) setPromptReceipt({ missing: true, message: "No receipt is visible for the original request on this owner." });
      else {
        if (!confirmedPromptReceipt(data.receipt)) throw new Error("Invalid prompt receipt.");
        clearSentDraft();
        setPromptReceipt({ receipt: data.receipt, message: `Recovered prompt · run ${data.receipt.run_id} · ${data.receipt.state}` });
      }
    } catch (error) {
      if (ticket !== promptLookup || lifetime !== observationLifetime || id !== promptId()) return;
      if (error.status === 401) { expireBrowserAccess(); return; }
      setPromptReceipt({ message: "Could not verify the original submission. " + error.message });
    } finally {
      if (ticket === promptLookup) {
        promptLookup = null;
        if (ticket.refresh && promptReceipt()?.receipt?.state === "accepted") void inspectPromptReceipt();
      }
    }
  }

  async function submitPrivatePrompt(original, retry = false) {
    const lifetime = observationLifetime;
    setPosting(true);
    setError("");
    promptLookup = null;
    setPromptReceipt(null);
    try {
      const receipt = await api("/api/prompts", original.body, 120000, { reviver: preservePromptNumbers });
      if (lifetime !== observationLifetime || original !== originalPrompt) return;
      if (!confirmedPromptReceipt(receipt)) throw new Error("Unrecognized submission response.");
      clearSentDraft();
      if (original.body.output_schema || receipt.parts?.some(part => part.type === "media")) {
        setPromptReceipt({ receipt, message: `Prompt · run ${receipt.run_id} · ${receipt.state}` });
      } else {
        forgetPromptReceipt();
      }
      await refresh(false);
    } catch (error) {
      if (lifetime !== observationLifetime || original !== originalPrompt) return;
      // Authorization may expire after durable admission.
      if (error.status === 401) { expireBrowserAccess(); return; }
      if (!retry && [400, 403, 409, 413, 422, 429].includes(error.status)) {
        forgetPromptReceipt();
        setError(error.message);
      } else {
        setPromptReceipt({ message: "Checking whether the owner accepted the prompt…" });
      }
    } finally {
      if (lifetime === observationLifetime) {
        setPosting(false);
        if (awaitingPromptReceipt() || (promptReceipt()?.receipt && original.body.output_schema)) void inspectPromptReceipt();
      }
    }
  }

  const receiptParts = () => promptReceipt()?.receipt?.parts || [];
  async function downloadOriginalPart(index, part) {
    const id = promptId(), lifetime = observationLifetime;
    if (downloading() || !id || receiptParts()[index] !== part) return;
    setDownloading(true);
    setError("");
    try {
      const blob = await api("/api/prompts/attachment", { request_id: id, part_index: index }, 120000, { asBlob: true });
      if (lifetime !== observationLifetime || id !== promptId() || receiptParts()[index]?.sha256 !== part.sha256) return;
      if (blob.size !== part.bytes) throw new Error("The downloaded attachment was incomplete. Try again.");
      downloadAttachment(blob, part, index);
    } catch (error) {
      if (lifetime === observationLifetime && id === promptId()) {
        if (error.status === 401) expireBrowserAccess();
        else setError(error.message);
      }
    } finally {
      setDownloading(false);
    }
  }
  const retryAvailable = () => promptReceipt()?.missing && !posting() && !sharedActive()
    && originalPrompt && canUseFiles(originalPrompt.files) && canRetryPrompt(snapshot(), originalPrompt);

  async function send(event) {
    event?.preventDefault();
    const current = snapshot();
    if (!current || draftRetargetRequired()) return;
    const original = prompt();
    const question = sideCommand(original);
    if (question !== null) {
      const target = sideQuestion.source();
      if (!target || hasDraftFiles()) {
        setError("Use /btw with text on a connected, active private Turn.");
        return;
      }
      setError("");
      const originalReceipt = sideQuestion.open(!question);
      if (!question) { setPrompt(""); return; }
      if (!canAnswerQuestion(question)) { setError("Use up to 4096 UTF-8 bytes for a side question."); return; }
      const tab = activeTab(), origin = draftOrigin();
      const plan = await originalReceipt;
      if (!plan || activeTab() !== tab || target !== sideQuestion.source() || prompt() !== original || draftOrigin() !== origin) return;
      if (plan.status === "running") { setError("A side question is already running."); return; }
      if (await sideQuestion.ask(question) && target === sideQuestion.source() && prompt() === original && origin === draftOrigin()) setPrompt("");
      return;
    }
    if (awaitingPromptReceipt()) return;
    if (currentSession()?.shared && !sharedActive()) {
      await beginCollaboration();
      return;
    }
    const files = draftFiles();
    if (!canSend(current, posting(), prompt(), files.media.length) || !canUseFiles(files)) return;
    if (!sharedActive()) {
      const lifetime = observationLifetime;
      const origin = draftOrigin();
      try {
        const body = submission(current, prompt(), crypto.randomUUID(), account(), files.media.length);
        if (hasDraftFiles()) {
          setPosting(true);
          if (files.schema) body.output_schema = await readAnswerSchema(files.schema);
          if (files.media.length) body.attachments = await Promise.all(files.media.map(encodeAttachment));
          if (lifetime !== observationLifetime) return;
          if (files !== draftFiles() || body.prompt !== prompt() || origin !== draftOrigin()
              || !sameDraftTarget(draftTarget(current), draftTarget()) || !canUseFiles(files)) {
            throw new Error("The draft or Session changed while reading the files. Review it before sending.");
          }
        }
        setPromptId(body.request_id);
        try {
          sessionStorage.setItem(promptReceiptStorageKey, body.request_id);
          setVolatilePromptId(false);
        } catch { setVolatilePromptId(true); }
        originalPrompt = { body, instance: current.instance, identity: current.identity, origin, files };
        await submitPrivatePrompt(originalPrompt);
      } catch (error) {
        if (lifetime === observationLifetime) setError(error.message);
      } finally {
        if (lifetime === observationLifetime) setPosting(false);
      }
      return;
    }
    setPosting(true);
    setError("");
    const lifetime = observationLifetime;
    try {
      const confirmed = await sharedClient.flush();
      if (confirmed.text !== prompt()) {
        throw new Error("Shared draft changed while sending; review the merged text and send again.");
      }
      const selected = account();
      const body = {
        expected_revision: current.revision,
        draft_id: confirmed.draft_id,
        generation: confirmed.generation,
        document_epoch: confirmed.document_epoch,
        accepted_revision: confirmed.accepted_revision,
        metadata_revision: confirmed.metadata_revision,
        digest_sha256: confirmed.candidate_sha256,
      };
      if (selected) {
        body.account_id = selected.account_id;
        body.model = selected.model;
      }
      await api("/api/team/draft/submit", body, 120000);
      if (lifetime !== observationLifetime) return;
      await leaveSharedDraft(false);
      setPrompt("");
      await refresh(false);
    } catch (error) {
      if (lifetime === observationLifetime) setError(error.message);
    } finally {
      if (lifetime === observationLifetime) setPosting(false);
    }
  }

  const sendDisabled = () => awaitingPromptReceipt() || draftRetargetRequired()
    || !canUseFiles(draftFiles()) || !canSend(snapshot(), posting(), prompt(), draftFiles().media.length);

  const privateComposer = () => {
    const tab = activeTab();
    const reviewComposer = tab === "review-layout" && (!reviewMaximizedPane() || reviewMaximizedPane() === "agent");
    return (tab === "chat" || reviewComposer) && !sharedActive() && !currentSession()?.shared;
  };
  const attachmentsEnabled = () => Boolean(snapshot()?.prompt_attachments) && privateComposer() && !sessionBusy(snapshot());
  const schemaEnabled = () => Boolean(snapshot()?.structured_answers) && privateComposer() && !sessionBusy(snapshot());
  const canUseFiles = files => (!files.media.length || attachmentsEnabled()) && (!files.schema || schemaEnabled());
  const filesLocked = () => posting() || awaitingPromptReceipt();
  function selectSchema(file) {
    if (filesLocked() || (file && !schemaEnabled())) return;
    if (file && (!file.size || file.size > 64 * 1024)) {
      setError("Choose a nonempty JSON Schema file of at most 64 KiB.");
      return;
    }
    if (file && !draftOrigin()) setDraftOrigin(draftTarget());
    setDraftFiles(current => ({ ...current, schema: file }));
    if (!hasDraftFiles() && !prompt().trim()) setDraftOrigin(null);
    setError("");
  }
  function addFiles(selection) {
    if (!selection?.length || !attachmentsEnabled() || filesLocked()) return;
    const files = [...draftFiles().media, ...selection];
    if (files.length + Number(Boolean(prompt())) > MAX_INPUT_PARTS) {
      setError("A prompt can contain up to 32 parts, including its text.");
    } else if (files.some(file => file.size === 0) || files.reduce((total, file) => total + file.size, 0) > MAX_MEDIA_BYTES) {
      setError("Choose nonempty media files totaling at most 32 MiB.");
    } else {
      if (!draftOrigin()) setDraftOrigin(draftTarget());
      setDraftFiles(current => ({ ...current, media: files }));
      setError("");
    }
  }
  function removeFile(index) {
    if (filesLocked()) return;
    setDraftFiles(current => ({ ...current, media: current.media.filter((_, position) => position !== index) }));
    if (!hasDraftFiles() && !prompt().trim()) setDraftOrigin(null);
  }
  function pasteFiles(event) {
    const clipboard = event.clipboardData;
    if (!clipboard?.files.length || !attachmentsEnabled() || filesLocked()) return;
    if (!clipboard.types.includes("text/plain")) event.preventDefault();
    addFiles(clipboard.files);
  }
  const promptFileControls = () => <PromptAttachments enabled={attachmentsEnabled()} files={draftFiles().media}
    locked={filesLocked()} add={addFiles} remove={removeFile}
    schemaEnabled={schemaEnabled()} schema={draftFiles().schema} selectSchema={selectSchema} />;
  const steerTarget = () => privateComposer() ? actorTarget() : null;
  const toolApproval = createToolApproval({
    snapshot, target: actorTarget, visible: () => paired() && privateComposer(), online, expire: expireBrowserAccess,
  });
  const sideGeneration = createMemo(() => snapshot()?.pending?.side_generation);
  const sideQuestion = createSideQuestion({
    target: createMemo(() => paired() && Number.isSafeInteger(sideGeneration()) && !sharedActive() && !currentSession()?.shared ? actorTarget() : null),
    generation: sideGeneration, visible: createMemo(privateComposer), online, expire: expireBrowserAccess,
  });
  const [acknowledging, setAcknowledging] = createSignal(false);
  const idleComposer = () => paired() && privateComposer() && !posting() && !awaitingPromptReceipt();
  const composerInput = {
    current: target => paired() && target === steerTarget(),
    expire: expireBrowserAccess,
    clearDraft: draft => {
      if (!sharedActive() && prompt() === draft.text && draftOrigin() === draft.origin) setPrompt("");
    },
    resumeTarget: receipt => idleComposer() && !acknowledging()
      ? followupResumeTarget(snapshot(), receipt) : null,
  };
  const steering = createTurnInput("steer", {
    ...composerInput, current: target => !waitingQuestion() && composerInput.current(target),
  });
  const followup = createTurnInput("followup", composerInput);
  const inspection = () => idleComposer() && !acknowledging() && !followup.busy()
    ? followupInspectionTarget(snapshot(), followup.receipt()) : null;

  async function acknowledgeFollowupEffects() {
    const target = inspection();
    if (!target) return;
    const lifetime = observationLifetime;
    const receipt = followup.receipt();
    const sameView = value => value?.expected_instance === target.expected_instance
      && value.expected_revision === target.expected_revision && value.session_id === target.session_id
      && value.branch_id === target.branch_id;
    setAcknowledging(true);
    try {
      const fresh = await api("/api/session");
      if (lifetime !== observationLifetime || !idleComposer() || followup.receipt() !== receipt
          || !sameView(followupInspectionTarget(fresh, receipt))
          || !sameView(followupInspectionTarget(snapshot(), receipt))) return;
      if (!confirm("Have you inspected all interrupted effects and any imported history in this Session? Confirm to record your inspection for the entire Session.")) return;
      const next = await api("/api/acknowledge", {...target, confirmed_inspected: true});
      const current = snapshot();
      if (lifetime !== observationLifetime || current?.instance !== target.expected_instance
          || current.saved?.session_id !== target.session_id || current.saved?.branch_id !== target.branch_id) return;
      setSnapshot(value => acceptSnapshot(value, next));
      await followup.inspect();
    } catch (error) {
      if (lifetime !== observationLifetime) return;
      if (error.status === 401) expireBrowserAccess();
      else setError(error.message);
    } finally {
      if (lifetime === observationLifetime) setAcknowledging(false);
    }
  }

  const inputDisabled = action => sideCommand(prompt()) !== null || (action === steering && Boolean(waitingQuestion())) || hasDraftFiles() || posting() || steering.busy() || followup.busy() || draftRetargetRequired()
    || !canSteerText(prompt()) || !action.canStart();
  function sendTurnInput(action, target) {
    if (!inputDisabled(action)) void action.send(target, {text: prompt(), origin: draftOrigin()});
  }
  createEffect(on([() => snapshot()?.pending?.run_id, () => snapshot()?.busy, () => snapshot()?.turns.at(-1)?.id],
    ([run, busy, last], previous) => {
      if (!previous) return;
      if (previous[0] != null && run !== previous[0]) void steering.inspect();
      if (run !== previous[0] || (previous[1] && !busy) || last !== previous[2]) void followup.inspect();
    }));

  async function cancel(target) {
    if (target !== cancelTarget()) return;
    const lifetime = observationLifetime;
    try {
      await api("/api/cancel", target);
    } catch (error) {
      if (lifetime !== observationLifetime) return;
      if (error.status === 401) expireBrowserAccess();
      else setError(error.message);
    }
  }

  function openReadonly(session, branch) {
    const source = viewSource();
    if (!source || session.shared || !branch.id) return false;
    try {
      workspaceViews.assertCanOpenDocument();
      const id = agentViews.open({ ...source, session_id: session.id, branch_id: branch.id });
      upsertTab({ id, kind: "agent-view", title: "Read-only view" });
      setMobileNav(false);
      void agentViews.refresh(id);
      return true;
    } catch (error) {
      setError(error.message);
      return false;
    }
  }

  function setContainedPreview(containerId, documentId) {
    const previous = containedDocuments()[containerId];
    setContainedDocuments(current => ({ ...current, [containerId]: documentId }));
    if (previous && previous !== documentId && !brokenOutDocuments().has(previous)) {
      workspaceViews.closeDocument(previous);
    }
  }

  async function previewFile(containerId, path) {
    try {
      await preloadCodeSurfaces();
      const id = workspaceViews.openFile(containerId, path);
      setContainedPreview(containerId, id);
      setSelectedContainers(current => ({ ...current, files: containerId }));
      setNav("files");
      setActiveTab(containerTabId(containerId));
      setMobileNav(false);
      return true;
    } catch (e) {
      setError(e.message);
      return false;
    }
  }

  async function previewReview(containerId, origin) {
    try {
      await preloadCodeSurfaces();
      const id = workspaceViews.openReview(containerId, origin);
      setContainedPreview(containerId, id);
      setSelectedContainers(current => ({ ...current, git: containerId }));
      setNav("git");
      setActiveTab(containerTabId(containerId));
      setMobileNav(false);
      return true;
    } catch (error) { setError(error.message); return false; }
  }

  async function openFile(containerId, path) {
    try {
      await preloadCodeSurfaces();
      const id = workspaceViews.openFile(containerId, path);
      if (!pinWorkspaceDocument(id)) throw new Error("Could not pin this File to its exact Workspace target.");
      setBrokenOutDocuments(current => {
        const next = new Set(current);
        next.add(id);
        return next;
      });
      upsertTab({ id, kind: "file", title: "File" });
      setMobileNav(false);
      return true;
    } catch (e) {
      setError(e.message);
      return false;
    }
  }

  const title = createMemo(() => snapshot()?.saved?.title || "New Agent");
  const activeWorkspaceTargetLabel = createMemo(() => {
    const id = activeWorkspaceTarget();
    if (id === "local") return "local";
    return workspaceTargets().find(target => target.id === id)?.label
      || (workspaceSourceMode() === "team-delegated" ? "delegated" : "target");
  });
  const workspaceTargetChoices = createMemo(() => {
    const choices = [];
    if (workspaceLocalSource()) choices.push({ id: "local", label: "Local" });
    for (const target of workspaceTargets()) if (target.files || target.git) choices.push({ id: target.id, label: target.label });
    return choices;
  });
  const workspaceRootLabel = createMemo(() => workspaceSourceMode() === "remote"
    ? (workspaceContainers().some(view => view.unavailable) ? "Remote Workspace" : workspaceSource()?.view_root?.label)
    : workspaceSource()?.view_root?.label || snapshot()?.saved?.directory);
  const projectLabel = createMemo(() => basename(workspaceRootLabel() || "") || "workspace");
  const branchLabel = createMemo(() => snapshot()?.saved?.branch_name || "main");
  const dirtyLabel = createMemo(() => workspaceSource()?.view_root?.dirty ? "M" : "");

  return (
    <Show
      when={paired()}
      fallback={
        <main class="pair-screen">
          <form class="pair-card" onSubmit={pair}>
            <Mark />
            <h1>Connect to aw</h1>
            <p>Use the one-time code from your aw owner or an explicitly paired browser. The code selects the browser identity and its assigned access; it does not grant authority beyond that identity.</p>
            <label class="field">
              <span>Pairing code</span>
              <input type="password" value={pairCode()} onInput={event => setPairCode(event.currentTarget.value)} autocomplete="off" />
            </label>
            <button class="primary" type="submit">Connect</button>
            <Show when={error()}><div class="error">{error()}</div></Show>
          </form>
        </main>
      }
    >
      <div class={"shell mode-" + appMode() + (immersiveDocumentId() && activeTab() === immersiveDocumentId() ? " immersive-document" : "")}
        style={{ "--sidebar-width": String(sidebarWidth()) + "px" }}>
        <aside class={"sidebar " + (mobileNav() ? "open" : "")}>
          <section class="sidebar-section sidebar-projects">
            <div class="sidebar-minihead">
              <span>projects</span>
              <div class="sidebar-mini-actions">
                <button class="mini-icon active" type="button" aria-label="Projects" title="Projects"><Icon name="tree" size={13} /></button>
                <button class="mini-icon" type="button" aria-label="New Agent" title="New Agent" disabled={sessionBusy(snapshot())} onClick={newChat}><Icon name="plus" size={13} /></button>
              </div>
            </div>
            <div class="project-summary">
              <button class="project-row active" type="button" onClick={showChat} title={workspaceRootLabel() || projectLabel()}>
                <span class="project-chevron">▾</span>
                <strong>{projectLabel()}</strong>
                <Show when={dirtyLabel()}><span class="project-dirty">{dirtyLabel()}</span></Show>
              </button>
              <div class="project-branch">
                <Icon name="branch" size={12} />
                <span>{branchLabel()}</span>
                <span class="project-site">· {activeWorkspaceTargetLabel()}</span>
              </div>
            </div>
          </section>

          <div class="sidebar-section-divider" aria-hidden="true" />

          <section class="sidebar-section sidebar-activity">
            <div class="sidebar-minihead">
              <span>{nav() === "sessions" ? "activity" : nav()}</span>
              <nav class="nav-tabs" aria-label="Activity, Git and Files">
                <For each={[
                  ["sessions", "Activity", "chat"],
                  ["git", "Git", "git"],
                  ["files", "Files", "file"],
                ]}>
                  {item => (
                    <button
                      class={"nav-tab " + (nav() === item[0] ? "active" : "")}
                      onClick={() => showNav(item[0])}
                      disabled={item[0] !== "sessions" && !workspaceEnabled()}
                      aria-label={item[1]}
                      title={item[1]}
                    >
                      <Icon name={item[2]} size={13} />
                    </button>
                  )}
                </For>
              </nav>
            </div>
            <div class="sidebar-body">
              <div class="scoped-navigator" hidden={nav() !== "sessions"}>
                <Show when={remoteAgentTargets().length || remoteAgentError()}>
                  <div class="navigator">
                    <div class="navigator-caption">Remote Agents · read only</div>
                    <div class="navigator-views">
                      <select aria-label="Remote Agent target" value={remoteAgentTarget()} onChange={event => void loadRemoteAgents(event.currentTarget.value)}>
                        <option value="">Choose target</option>
                        <For each={remoteAgentTargets()}>{target => <option value={target.id}>{target.label}</option>}</For>
                      </select>
                      <button class="mini-icon" type="button" aria-label="Refresh remote Agents" disabled={!remoteAgentTarget() || remoteAgentPending()}
                        onClick={() => void loadRemoteAgents(remoteAgentTarget())}><Icon name="refresh" size={13}/></button>
                    </div>
                    <Show when={remoteAgentPending() || remoteAgentError()}>
                      <div class="navigator-empty" role="status">{remoteAgentError() || "Checking authorized remote Agents…"}</div>
                    </Show>
                    <Show when={remoteAgentListing() && !remoteAgentListing().targets.length}>
                      <div class="navigator-empty">No authorized recent Agents.</div>
                    </Show>
                    <For each={remoteAgentListing()?.targets || []}>{target =>
                      <button class="nav-row" type="button" onClick={() => openRemoteAgent(target)}
                        aria-label={`Open remote read-only view of ${target.title} · ${target.branch_name}`}>
                        <Icon name="chat" size={13}/>
                        <span class="nav-row-main"><span class="nav-row-name">{target.title || "Untitled"}</span>
                          <span class="nav-row-detail">{target.branch_name} · read only</span></span>
                      </button>
                    }</For>
                  </div>
                </Show>
                <SessionNavigator sessions={sessions()} snapshot={snapshot()} openSession={openSession} openReadonly={openReadonly} canInspect={Boolean(viewSource())} />
              </div>
              <Show when={nav() !== "sessions"}>
                <div class="navigator-views">
                  <select aria-label={nav() === "files" ? "Files views" : "Git views"} value={selectedContainers()[nav()] || ""}
                    disabled={!workspaceContainers().some(container => container.kind === nav())}
                    onChange={event => {
                      const id = event.currentTarget.value;
                      if (workspaceViews.getContainer(id)?.kind === nav()) setSelectedContainers(value => ({ ...value, [nav()]: id }));
                    }}>
                    <Show when={!workspaceContainers().some(container => container.kind === nav())}><option value="">No open views</option></Show>
                    <For each={workspaceContainers().filter(container => container.kind === nav())}>
                      {(container, index) => <option value={container.id}>{index() + 1}. {container.label}</option>}
                    </For>
                  </select>
                  <button class="mini-icon" type="button" aria-label={nav() === "files" ? "New Files view" : "New Git view"}
                    title="Open another independent view" onClick={() => void newWorkspaceContainer(nav())}><Icon name="plus" size={13} /></button>
                  <button class="mini-icon" type="button" aria-label={nav() === "files" ? "Close Files view and its documents" : "Close Git view and its documents"}
                    title="Close this view and its documents" disabled={!selectedContainers()[nav()]} onClick={() => closeWorkspaceContainer(nav())}><Icon name="close" size={13} /></button>
                </div>
                <Show when={!selectedContainers()[nav()]}>
                  <div class="navigator-empty">Open a {nav() === "files" ? "Files" : "Git"} view to browse independently.</div>
                </Show>
              </Show>
              <For each={workspaceContainers().map(container => container.id)}>
                {id => {
                  const kind = workspaceViews.getContainer(id).kind;
                  const state = createMemo(() => workspaceContainer(id));
                  return <div class="scoped-navigator" hidden={nav() !== kind || selectedContainers()[kind] !== id}>
                    <Show when={kind === "files"} fallback={<GitNavigator id={id} state={state()} controller={workspaceViews} fail={setError} openReview={previewReview} />}>
                      <FilesNavigator id={id} state={state()} controller={workspaceViews} fail={setError} openFile={previewFile} activePath={activeFilePath(id)} />
                    </Show>
                  </div>;
                }}
              </For>
            </div>
          </section>

          <Show when={pairedBrowserMode()}>
            <div class="sidebar-footer">
              <button class="quiet settings-link" type="button" aria-label="Invite another browser profile"
                onClick={() => void issueBrowserInvite()}>
                <Icon name="link" size={14} />
                <span>Pair browser</span>
              </button>
              <Show when={browserInvite()}>
                <div class="browser-pair-invite">
                  <span>Same-owner access. One use; expires within 5 minutes.</span>
                  <input type="text" aria-label="One-time second browser code" readOnly
                    value={browserInvite().code} onFocus={event => event.currentTarget.select()} />
                  <div>
                    <button class="quiet" type="button" onClick={() => void copyPrivateLink(browserInvite().code)}>Copy</button>
                    <button class="quiet" type="button" aria-label="Cancel browser invitation"
                      onClick={() => void cancelBrowserInvite()}>Cancel</button>
                  </div>
                </div>
              </Show>
            </div>
          </Show>
        </aside>

        <div
          class="sidebar-resizer"
          role="separator"
          aria-orientation="vertical"
          aria-label="Resize Explorer"
          onPointerDown={startSidebarResize}
          onPointerMove={moveSidebarResize}
          onPointerUp={stopSidebarResize}
          onPointerCancel={stopSidebarResize}
        />

        <Show when={mobileNav()}>
          <button class="mobile-scrim" aria-label="Close Explorer" onClick={() => setMobileNav(false)} />
        </Show>

        <main class="main">
          <header class="workspace-chrome">
            <div class="command-row">
              <div class="workspace-breadcrumb" title={workspaceRootLabel() || ""}>
                <button class="icon-button mobile-nav" onClick={() => setMobileNav(true)} aria-label="Open Explorer">☰</button>
                <strong class="workspace-wordmark">aw</strong>
                <span class="breadcrumb-sep">/</span>
                <Show when={workspaceTargetChoices().length > 1 || workspaceTargets().some(target => target.files || target.git)}
                  fallback={<span>{activeWorkspaceTargetLabel()}</span>}>
                  <select class="workspace-target-switch" aria-label="Workspace target"
                    value={activeWorkspaceTarget() || ""}
                    onChange={event => void selectWorkspaceTarget(event.currentTarget.value)}>
                    <Show when={!activeWorkspaceTarget()}><option value="" disabled>Choose target</option></Show>
                    <For each={workspaceTargetChoices()}>{target => <option value={target.id}>{target.label}</option>}</For>
                  </select>
                </Show>
                <span class="breadcrumb-sep">/</span>
                <strong>{projectLabel()}</strong>
                <span class="branch-mark">◆</span>
                <span>{branchLabel()}</span>
                <Show when={dirtyLabel()}><span class="project-dirty">{dirtyLabel()}</span></Show>
              </div>
              <div class="workspace-actions">
                <CommandBar
                  compact
                  workspaceEnabled={workspaceEnabled()}
                  sessions={sessions()}
                  tabs={tabs().map(tab => ({ ...tab, title: tabTitle(tab), path: tabDescription(tab) }))}
                  agent={{ title: agentTabTitle() }}
                  newChat={newChat}
                  chat={showChat}
                  nav={showNav}
                  settings={() => setSettings(true)}
                  activateTab={activateWorkspaceTab}
                  openSession={openSession}
                  openFile={openFile}
                  searchFiles={searchWorkspaceFiles}
                  fileSearchContainer={() => ensureWorkspaceContainer("files")}
                  workspaceToken={workspaceToken()}
                  focusSurface={focusPaletteSurface}
                />
                <span class="connection" title={connection()}>
                  <i class={"connection-dot " + (online() ? "online" : "")} />
                  <span>{connection()}</span>
                </span>
                <button class="mode-switch" type="button" onClick={() => setPresentationMode("minimal")} title="Minimal mode · F2">Minimal</button>
                <button class="icon-button chrome-settings" onClick={() => setSettings(true)} aria-label="Settings">
                  <Icon name="settings" size={14} />
                </button>
              </div>
            </div>
            <div class="document-tabs">
              <div class="tab-strip" role="tablist" aria-label="Workspace documents" aria-orientation="horizontal">
                <For each={tabs()}>
                  {tab => (
                    <div class={"doc-tab " + (activeTab() === tab.id ? "active" : "")} role="presentation">
                      <button
                        ref={element => tabTargets.set(tab.id, element)}
                        id={tabElementId(tab.id)}
                        class="doc-tab-target"
                        role="tab"
                        aria-selected={activeTab() === tab.id}
                        aria-label={tabDescription(tab)}
                        aria-controls="workspace-document-panel"
                        tabIndex={activeTab() === tab.id ? 0 : -1}
                        onClick={() => activateWorkspaceTab(tab.id)}
                        onKeyDown={event => onTabKeyDown(event, tab.id)}
                        title={tabDescription(tab)}
                      >
                        <Icon name={tab.kind === "chat" || tab.kind === "agent-view" ? "chat"
                          : tab.kind === "review" || tab.kind === "git-container" ? "git"
                          : tab.kind === "build-layout" ? "command" : "file"} size={13} />
                        <span>{tabTitle(tab)}</span>
                      </button>
                      <Show when={tab.id !== "chat" && tab.kind !== "files-container" && tab.kind !== "git-container"
                        && tab.kind !== "review-layout" && tab.kind !== "build-layout"}>
                        <button class="doc-tab-close" tabIndex={activeTab() === tab.id ? 0 : -1} onClick={() => closeTab(tab.id)} aria-label={"Close " + tabTitle(tab)}>
                          <Icon name="close" size={11} />
                        </button>
                      </Show>
                    </div>
                  )}
                </For>
              </div>
              <button class="tab-add" type="button" onClick={newChat} disabled={sessionBusy(snapshot())} aria-label="New Agent" title="New Agent">
                <Icon name="plus" size={12} />
              </button>
            </div>
          </header>

          <Show when={error()}>
            <div class="notice">
              <span>{error()}</span>
              <button class="notice-close" onClick={() => setError("")} aria-label="Dismiss">
                <Icon name="close" size={11} />
              </button>
            </div>
          </Show>

          <InputReceiptNotice action={steering} label="Steering status" />
          <InputReceiptNotice action={followup} label="Follow-up status" inspection={inspection} acknowledge={acknowledgeFollowupEffects} />

          <Show when={promptId() && !posting()}>
            <div class="notice prompt-receipt" role="status" aria-label="Prompt recovery">
              <span>{promptReceipt()?.message || "Checking the original submission…"}{volatilePromptId() && " Recovery is available only while this page stays open."}</span>
              <Show when={receiptParts().some(part => part.type === "media")}>
                <ol class="receipt-media" aria-label="Original attachments">
                  <For each={receiptParts()}>{(part, index) =>
                    <Show when={part.type === "media"}>
                      <li><button class="quiet" type="button" title={part.sha256}
                        disabled={downloading()} onClick={() => downloadOriginalPart(index(), part)}>
                        Download {part.mime_type} · {part.bytes.toLocaleString()} bytes
                      </button></li>
                    </Show>
                  }</For>
                </ol>
              </Show>
              <StructuredAnswerReceipt receipt={promptReceipt()?.receipt} />
              <button class="quiet" type="button" onClick={inspectPromptReceipt}>Check receipt</button>
              <Show when={retryAvailable()}>
                <button class="quiet" type="button" onClick={() => retryAvailable() && submitPrivatePrompt(originalPrompt, true)}>Retry original request</button>
              </Show>
              <Show when={promptReceipt()?.receipt?.session_id && promptReceipt()?.receipt?.branch_id}>
                <button class="quiet" type="button" onClick={() => {
                  const { session_id, branch_id } = promptReceipt().receipt;
                  void openSession(session_id, branch_id, Boolean(sessions().find(s => s.id === session_id)?.shared));
                }}>View original session</button>
              </Show>
              <button class="quiet" type="button" onClick={forgetPromptReceipt}>{promptReceipt()?.receipt ? "Dismiss" : "Stop tracking"}</button>
            </div>
          </Show>

          <div class="workspace-document-panel" id="workspace-document-panel" role="tabpanel" aria-labelledby={tabElementId(activeTab())}>
            <div class="current-agent-panel" hidden={activeTab() !== "chat"}>
              <div class="chat-scroll">
                <div class="chat">
                  <ResourceHeader snapshot={snapshot()} />
                  <Show
                    when={(snapshot()?.turns?.length || 0) + (snapshot()?.context_blocks?.length || 0) > 0 || snapshot()?.pending}
                    fallback={
                      <div class="welcome">
                        <div>
                          <Mark />
                          <h1>What are we working on?</h1>
                          <p>Work with your Agent naturally, inspect the workspace when you need it, and bring files or review feedback into context only when you explicitly choose to.</p>
                        </div>
                      </div>
                    }
                  >
                    <For each={snapshot()?.turns || []}>
                      {(turn, index) => (
                        <>
                          <For each={(snapshot()?.context_blocks || []).filter(block => block.before_turn === index())}>
                            {block => <ContextCard block={block} />}
                          </For>
                          <Message role="user" text={turn.prompt} />
                          <Message role="assistant" text={turn.answer} outcome={turn.outcome} tools={turn.tool_records} commandOutput={privateComposer()} showTools={presentationUi().show_tool_calls} showThinking={presentationUi().show_thinking} />
                        </>
                      )}
                    </For>
                    <For each={(snapshot()?.context_blocks || []).filter(block => block.before_turn === (snapshot()?.turns?.length || 0))}>
                      {block => <ContextCard block={block} />}
                    </For>
                    <Show when={snapshot()?.pending}>
                      <Message role="user" text={snapshot().pending.prompt} />
                      <Message role="assistant" text={snapshot().pending.answer} outcome="streaming" tools={snapshot().pending.tool_records} commandOutput={privateComposer()} showTools={presentationUi().show_tool_calls} showThinking={presentationUi().show_thinking} />
                    </Show>
                  </Show>
                </div>
              </div>

              <div class="composer-dock">
                <Show when={collabPanel() && teamSharing()}>
                  <CollaborationPanel
                    collaboration={collaboration()}
                    collaborators={collaborators()}
                    draft={sharedDraft()}
                    presence={sharedPresence()}
                    active={sharedActive()}
                    sharedSession={Boolean(currentSession()?.shared)}
                    publishChoice={publishChoice()}
                    setMode={setCollaborationMode}
                    share={setParticipantShare}
                    join={() => beginCollaboration()}
                    publishPrivate={() => beginCollaboration({ publishPrivate: true })}
                    keepPrivate={() => {
                      setPublishChoice(false);
                      setCollabPanel(false);
                    }}
                    leave={() => leaveSharedDraft(true)}
                    close={() => setCollabPanel(false)}
                  />
                </Show>
                <Show when={draftRetargetRequired()}>
                  <div class="notice" role="status">
                    <span>The active Agent changed to {title()} · {snapshot()?.saved?.branch_name || "new chat"}. Your unsent draft is still here.</span>
                    <button class="quiet" type="button" onClick={useDraftHere}>Use draft here</button>
                  </div>
                </Show>
                <TurnQuestions target={activeTab() === "chat" && paired() && steerTarget()} sequence={snapshot()?.sequence}
                  calls={questionCalls()} waiting={waitingQuestion()}
                  online={online()} expire={expireBrowserAccess} />
                <ToolApproval active={activeTab() === "chat"} approval={toolApproval} />
                <SideQuestion active={activeTab() === "chat"} side={sideQuestion} />
                <form class="composer" aria-label="Conversation" onSubmit={send}>
                  <textarea
                    aria-label="Message aw"
                    ref={composerTextarea}
                    onPaste={pasteFiles}
                    value={prompt()}
                    onInput={event => {
                      if (sharedActive()) sharedClient.setText(event.currentTarget.value);
                      else setPrompt(event.currentTarget.value);
                      queuePresence();
                    }}
                    onSelect={queuePresence}
                    onFocus={queuePresence}
                    onBlur={() => {
                      clearTimeout(presencePending);
                      if (sharedActive()) void publishPresence(false);
                    }}
                    onKeyDown={event => {
                      if (isSubmitKey(event)) {
                        event.preventDefault();
                        void send();
                      }
                    }}
                    placeholder={snapshot()?.identity ? "Message aw…" : "Configure a provider in Settings…"}
                    disabled={posting() || (sharedActive() && sharedDraft()?.state !== "active")}
                  />
                  {promptFileControls()}
                  <AgentStatus snapshot={snapshot()} ui={presentationUi()} />
                  <div class="composer-foot">
                    <Show when={choices().length}>
                      <select
                        class="model-select"
                        value={account() ? account().account_id + "::" + account().model : ""}
                        onChange={event => {
                          const index = event.currentTarget.value.indexOf("::");
                          const accountId = event.currentTarget.value.slice(0, index);
                          const model = event.currentTarget.value.slice(index + 2);
                          setAccount(choices().find(choice => choice.account_id === accountId && choice.model === model) || null);
                        }}
                      >
                        <For each={choices()}>
                          {choice => (
                            <option value={choice.account_id + "::" + choice.model}>
                              {choice.model} · {choice.account_id}
                            </option>
                          )}
                        </For>
                      </select>
                    </Show>
                    <Show when={teamSharing()}>
                      <button
                        class={"quiet collab-toggle " + (sharedActive() ? "active" : "")}
                        type="button"
                        onClick={() => {
                          const opening = !collabPanel();
                          setCollabPanel(opening);
                          if (opening) void loadCollaboration();
                        }}
                      >
                        {sharedActive() ? "Shared" : currentSession()?.shared ? "Collaborate" : "Share"}
                      </button>
                    </Show>
                    <span class="composer-hint">{steerTarget() ? "Shift+Enter newline" : "Enter send · Shift+Enter newline"}</span>
                    <PromptAction side={sideQuestion} target={cancelTarget()} cancel={cancel} disabled={sendDisabled()}
                      steerTarget={steerTarget()} steer={target => sendTurnInput(steering, target)} steerDisabled={inputDisabled(steering)}
                      followup={target => sendTurnInput(followup, target)} followupDisabled={inputDisabled(followup)} />
                  </div>
                </form>
              </div>
              <Show when={appMode() === "minimal"}>
                <div class="minimal-status" role="status" aria-label="Minimal Agent status">
                  <span>{projectLabel()} <span class="branch-mark">◆</span> {branchLabel()} {dirtyLabel()}</span>
                  <span>{snapshot()?.model || "model not configured"} · {snapshot()?.profile || "no profile"} · {sessionBusy(snapshot()) ? "working" : "ready"}</span>
                </div>
              </Show>
            </div>

            <ReviewLayout
              active={() => activeTab() === "review-layout"}
              maximized={() => reviewMaximizedPane()}
              review={() => reviewDocument()} canRead={id => Boolean(workspaceViews.getDocument(id)?.data)}
              agentTitle={agentTabTitle}
              snapshot={snapshot}
              ui={presentationUi}
              prompt={prompt}
              promptFileControls={promptFileControls} pasteFiles={pasteFiles}
              posting={posting} side={sideQuestion} approval={toolApproval} commandOutput={privateComposer()}
              questionTarget={() => paired() && steerTarget()} questionCalls={questionCalls} waitingQuestion={waitingQuestion}
              online={online} expire={expireBrowserAccess}
              steerTarget={steerTarget}
              steerDisabled={() => inputDisabled(steering)}
              steer={target => sendTurnInput(steering, target)}
              followupDisabled={() => inputDisabled(followup)}
              followup={target => sendTurnInput(followup, target)}
              cancelTarget={cancelTarget}
              cancel={cancel}
              sendDisabled={sendDisabled}
              setPrompt={setPrompt}
              send={send}
              terminals={() => Boolean(workspaceLocalSource()?.terminals)}
              request={workspaceTerminalRequest}
              toggleMax={toggleReviewMax}
            />

            <BuildLayout
              active={() => activeTab() === "build-layout"}
              enabled={() => Boolean(workspaceLocalSource()?.terminals)}
              request={workspaceTerminalRequest}
            />

            <For each={workspaceContainers().map(container => container.id)}>
              {containerId => {
                const state = createMemo(() => workspaceContainer(containerId));
                const tabId = containerTabId(containerId);
                const preview = createMemo(() => {
                  const documentId = containedDocuments()[containerId];
                  return documentId ? workspaceDocument(documentId) : null;
                });
                return <div class="workspace-container-host" hidden={activeTab() !== tabId}>
                  <WorkspaceContainerPanel
                    container={() => state()}
                    document={() => preview()}
                    activeTab={activeTab}
                    tabId={tabId}
                    maximized={() => maximizedPanes()[containerId] || null}
                    controller={workspaceViews}
                    fail={setError}
                    previewFile={previewFile}
                    previewReview={previewReview}
                    breakOut={breakOutDocument}
                    toggleMax={pane => toggleContainerMax(containerId, pane)}
                  />
                </div>;
              }}
            </For>

            <For each={pinnedIds()}>
              {id => {
                const view = createMemo(() => pinnedView(id));
                const data = createMemo(() => view()?.snapshot);
                return (
                  <AgentViewPanel id={id} active={activeTab() === id} snapshot={data()} pending={view()?.pending} blocked={view()?.blocked} error={view()?.error}
                    find={view()?.find} viewport={view()?.viewport}
                    remote={view()?.remote} delegatable={!view()?.remote && !view()?.delegated && Boolean(teamInfo()?.delegated_agent_views)} recipients={delegationRecipients()}
                    delegating={dockingAgentView() === id} handoffLink={agentHandoffLink()?.viewId === id ? agentHandoffLink().url : null}
                    onDelegate={recipientId => void delegateAgentView(id, recipientId)} onCopyLink={value => void copyPrivateLink(value)}
                    onFind={find => agentViews.updateView(id, { find })} onViewport={viewport => agentViews.updateView(id, { viewport })}
                    onRefresh={() => void agentViews.refresh(id)} onCheckAccess={() => Boolean(agentViews.get(id)?.snapshot)}>
                    <Show when={data()?.omitted_turns > 0}>
                      <div class="navigator-empty">Earlier {data().omitted_turns} committed turns are outside this bounded remote view.</div>
                    </Show>
                    <For each={data()?.turns || []}>
                      {(turn, index) => <>
                        <For each={(data()?.context_blocks || []).filter(block => block.before_turn === index())}>{block => <ContextCard block={block} />}</For>
                        <Message role="user" text={turn.prompt} />
                        <Message role="assistant" text={turn.answer} outcome={turn.outcome} tools={turn.tool_records} showTools={presentationUi().show_tool_calls} showThinking={false} />
                      </>}
                    </For>
                    <For each={(data()?.context_blocks || []).filter(block => block.before_turn === (data()?.turns?.length || 0))}>{block => <ContextCard block={block} />}</For>
                  </AgentViewPanel>
                );
              }}
            </For>

            <For each={workspaceStandaloneDocumentIds()}>
              {id => {
                const document = createMemo(() => workspaceDocument(id));
                const data = createMemo(() => document()?.data);
                const [surfaceRecipient, setSurfaceRecipient] = createSignal("");
                createEffect(() => {
                  const selected = surfaceRecipient();
                  if (selected && !delegationRecipients().some(recipient => recipient.id === selected)) setSurfaceRecipient("");
                });
                const checkAccess = () => Boolean(workspaceViews.getDocument(id)?.data);
                const destinationKind = () => document()?.kind === "file" ? "files" : "git";
                const destinations = createMemo(() => workspaceContainers().filter(
                  container => container.kind === destinationKind() && !container.unavailable
                ));
                const moveDocument = event => {
                  const origin = document()?.containerId;
                  const target = event.currentTarget.value;
                  try {
                    if (!workspaceViews.moveDocument(id, target)) return;
                    setSelectedContainers(current => ({ ...current, [destinationKind()]: target }));
                  } catch (error) {
                    setError(error.message);
                    event.currentTarget.value = origin;
                  }
                };
                const immersive = () => immersiveDocumentId() === id;
                return <div class="surface code-surface" hidden={activeTab() !== id}>
                  <div class="surface-bar" aria-label="Document source and access" title={data()?.path || ""}>
                    <span class="surface-path">{data()
                      ? immersive()
                        ? [document()?.kind === "review" ? "Diff · " : "", basename(data().path || "document"),
                          document()?.kind === "review" ? data().basis : ""].filter(Boolean).join(" ")
                        : [document()?.kind === "review" ? data().root : "", dirname(data().path), data().basis].filter(Boolean).join(" · ") || "."
                      : "Read-only document"}</span>
                    <span class="surface-badge">{document()?.delegated ? "delegated · " : document()?.kind === "review" ? "diff · " : ""}read only</span>
                    <Show when={!document()?.delegated && destinations().length > 1}>
                      <select class="surface-move-view"
                        aria-label={destinationKind() === "files" ? "Move document to another Files view" : "Move document to another Git view"}
                        title="Move this read-only tab without changing its source"
                        value={document()?.containerId || ""}
                        onChange={moveDocument}>
                        <For each={destinations()}>
                          {(container, index) => <option value={container.id}>{index() + 1}. {container.label}</option>}
                        </For>
                      </select>
                    </Show>
                    <Show when={!document()?.delegated && workspaceSourceMode() === "ordinary"
                      && ["file", "review"].includes(document()?.kind) && data()
                      && !document()?.pending && !document()?.unavailable && workspaceEnabled()}>
                      <button class="mini-icon" type="button"
                        aria-label={document()?.kind === "review" ? "Move Review to a new window" : "Move File to a new window"}
                        title={document()?.kind === "review"
                          ? "Move this immutable Git Review into another authenticated browser window"
                          : "Move this read-only File into another authenticated browser window"}
                        disabled={Boolean(dockingDocument())}
                        onPointerDown={() => documentDocking.stage(id)}
                        onPointerLeave={() => documentDocking.cancelStage(id)}
                        onPointerCancel={() => documentDocking.cancelStage(id)}
                        onClick={() => void documentDocking.send(id).catch(error => setError(error.message))}>
                        <Icon name="popout" size={13} />
                      </button>
                      <button class="mini-icon" type="button"
                        aria-label={document()?.kind === "review" ? "Move Review to another paired browser" : "Move File to another paired browser"}
                        title="Prepare a short-lived read-only link for a separately paired browser profile"
                        disabled={Boolean(dockingDocument())}
                        onPointerDown={() => documentDocking.stage(id)}
                        onPointerLeave={() => documentDocking.cancelStage(id)}
                        onPointerCancel={() => documentDocking.cancelStage(id)}
                        onClick={() => void documentDocking.send(id, { external: true }).catch(error => setError(error.message))}>
                        <Icon name="link" size={13} />
                      </button>
                    </Show>
                    <Show when={!document()?.delegated && workspaceSourceMode() === "team-delegated"
                      && teamInfo()?.delegated_surface_views && data() && !document()?.pending
                      && !document()?.unavailable && delegationRecipients().length > 0}>
                      <select class="surface-delegate-recipient" aria-label="Delegate read-only document to recipient"
                        value={surfaceRecipient()}
                        onPointerDown={() => delegatedSurfaceDocking.stage(id)}
                        onChange={event => setSurfaceRecipient(event.currentTarget.value)}>
                        <option value="">Recipient…</option>
                        <For each={delegationRecipients()}>{recipient => <option value={recipient.id}>{recipient.display_name}</option>}</For>
                      </select>
                      <button class="mini-icon" type="button" aria-label="Create delegated read-only document link"
                        title="Create a short-lived read-only link for the selected Team participant"
                        disabled={!surfaceRecipient() || Boolean(dockingDocument())}
                        onPointerDown={() => delegatedSurfaceDocking.stage(id, { preserveFocus: true })}
                        onPointerCancel={() => delegatedSurfaceDocking.cancelStage(id)}
                        onClick={() => void delegateWorkspaceDocument(id, surfaceRecipient())}>
                        <Icon name="link" size={13} />
                      </button>
                    </Show>
                    <button class="mini-icon" type="button" aria-label="Refresh document" title="Refresh this exact document" disabled={document()?.blocked} onClick={() => void workspaceViews.refreshDocument(id)}><Icon name="refresh" size={13} /></button>
                    <button class="mini-icon document-zoom" type="button"
                      aria-label={immersive() ? "Restore Workspace around document" : (document()?.kind === "review" ? "Maximize Diff" : "Maximize File")}
                      title={immersive() ? "Restore Workspace" : "Maximize"}
                      onClick={() => setImmersiveDocumentId(immersive() ? null : id)}>
                      <span aria-hidden="true">{immersive() ? "❐" : "⛶"}</span>
                    </button>
                  </div>
                  <Show when={handoffLink()?.documentId === id}>
                    <div class="dock-link-share" role="status">
                      <span>Open in another paired browser within 90 seconds. The original stays open until the receiving window confirms.</span>
                      <input type="text" readOnly value={handoffLink().url}
                        aria-label="Read-only docking link for another browser"
                        onFocus={event => event.currentTarget.select()} />
                      <button type="button" class="quiet"
                        onClick={() => void copyPrivateLink(handoffLink().url)}>Copy link</button>
                    </div>
                  </Show>
                  <Show when={delegatedDocumentLink()?.documentId === id}>
                    <div class="dock-link-share" role="status">
                      <span>Private recipient link. Only the selected Team participant can use this grant.</span>
                      <input type="text" readOnly value={delegatedDocumentLink().url}
                        aria-label="Delegated read-only document link"
                        onFocus={event => event.currentTarget.select()} />
                      <button type="button" class="quiet"
                        onClick={() => void copyPrivateLink(delegatedDocumentLink().url)}>Copy link</button>
                    </div>
                  </Show>
                  <Show when={document()?.pending}><div class="document-state" role="status">Loading…</div></Show>
                  <Show when={document()?.error}><div class="document-state" role="status">{document().error}</div></Show>
                  <Show when={data()} fallback={<div class="navigator-empty">{document()?.pending ? "" : document()?.blocked ? "This document is unavailable." : "This document is unavailable. Refresh to try again."}</div>}>
                    <Show when={document()?.kind === "file"} fallback={<CodeDiff review={data()} active={activeTab() === id} onCheckAccess={checkAccess}
                      onPresentationReady={controller => bindPresentation(id, controller)} />}>
                      <CodeFile text={data()?.text || ""} path={data()?.path || ""} active={activeTab() === id} onCheckAccess={checkAccess}
                        onPresentationReady={controller => bindPresentation(id, controller)} />
                    </Show>
                  </Show>
                </div>;
              }}
            </For>
          </div>
        </main>
        <Show when={appMode() === "workspace"}>
          <footer class="workspace-status" role="status" aria-label="Workspace status">
            <span>{projectLabel()} / {branchLabel()} {dirtyLabel()}</span>
            <span>{sessionBusy(snapshot()) ? "● working" : "○ ready"}<Show when={snapshot()?.needs_reconciliation}> · ◐ attention</Show></span>
          </footer>
        </Show>
      </div>

      <Show when={settings()}>
        <Settings close={() => setSettings(false)} changed={async ui => { if (ui) setPresentationUi(normalizedUi(ui)); await refresh(false); }} />
      </Show>
    </Show>
  );
}

render(() => <App />, document.getElementById("root"));
