import { createEffect, createMemo, createSignal, For, onCleanup, onSettled, Show, untrack } from "solid-js";
import { Portal, render } from "@solidjs/web";
import { api, workspaceAction } from "./api.js";
import { TrustedDevices } from "./trusted-devices.jsx";
import { renderMarkdown } from "./markdown.js";
import { Icon } from "./icons.jsx";
import { GitSnapshot } from "./git-snapshot.jsx";
import { activityPoint, activityPosition, activityState, toolCallNumbers, toolPresentation } from "./tool-presentation.js";
import { AgentViewPanel } from "./agent-view-panel.jsx";
import { AGENT_VIEW_LIMITS, createAgentViews } from "./agent-views.js";
import { discoverRemoteAgents, remoteAgentReader, remoteAgentResource } from "./remote-agent-views.js";
import { CommandCenter } from "./command-center.jsx";
import { AgentDashboard } from "./agent-dashboard.jsx";
import { createDashboardViews } from "./dashboard-views.js";
import { exchangeDrafts } from "./branch-drafts.js";
import progressRequest from "../../src/workspace/progress-request.txt?raw";
import { automationQuery, branchIndex, branchKey, branchRows, currentBranch, forkTree, matchingSessions, resultPage, sessionFamily, sessionTree } from "./session-catalog.js";
import { ActivityNavigator, DockDivider, Machines, NavigatorSearch, ResultPages, RevealButton, Transcript, navigateRows, navigateTabs, restoreResult, resultPosition, textSelection } from "./workspace-explorer.jsx";
import { sessionTarget } from "../workspace-model.js";
import { createWorkspaceViews, documentLabels, inspectionLabels, normalizeWorkspaceTargets } from "./workspace-views.js";
import { isOwnerFile, reviewFileSource } from "./file-excerpt.js";
import { FileInspector } from "./file-inspector.jsx";
import { activityRows, gitFileItems, observedCall } from "./file-activity.js";
import { FileQuestion } from "./file-question.jsx";
import {
  createAgentDocking, createDelegatedSurfaceDocking, createDocumentDocking,
  takeAgentDockTicket, takeDelegatedSurfaceDockTicket, takeDocumentDockTicket,
} from "./document-docking.js";
import { applyThemePreference, finishBoot } from "./theme.js";
import { TerminalGrid, TerminalPane } from "./terminal-layout.jsx";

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
  return Component ? <FileInspector editor={Component} {...props} /> : null;
}
function CodeDiff(props) {
  const Component = codeSurfaceModule?.CodeDiff;
  return Component ? <Component active={props.active} review={props.document?.data} reviewed={props.document?.reviewed}
    onCheckAccess={() => Boolean(props.controller.getDocument(props.document?.id)?.data)}
    onToggleReviewed={snapshot => props.controller.toggleReviewed(props.document?.id, snapshot)}
    onPresentationReady={props.onPresentationReady} /> : null;
}
import { createTurnInput } from "./steering.js";
import { FollowupQueue } from "./followup-queue.jsx";
import { TurnQuestions } from "./questions.jsx";
import { createSideQuestion, sideCommand, SideQuestion } from "./side-question.jsx";
import { createToolApproval, ToolApproval } from "./tool-approval.jsx";
import { downloadAttachment, encodeAttachment, PromptAttachments, preservePromptNumbers, readAnswerSchema, StructuredAnswerReceipt } from "./prompt-attachments.jsx";
import { randomUUID, acceptDelta, acceptSnapshot, accountChoices, canSend, MAX_INPUT_PARTS, MAX_MEDIA_BYTES, canSteerText, canAnswerQuestion, turnQuestionCalls, pendingSteerTarget, followupResumeTarget, followupInspectionTarget, stoppedQuestionInspectionTarget, pendingCancelTarget, sessionBusy, draftTargetChanged, isSubmitKey, needsDraftPublicationConsent, submission, toolRecordLabel, promptReceiptStorageKey, restorePromptId, confirmedPromptReceipt, canRetryPrompt } from "../model.js";
import "./styles.css";

const MARK = "/abird-round-trip-mark.svg";

function Mark() {
  return <img src={MARK} alt="" aria-hidden="true" />;
}

// A refreshed snapshot replaces records even when the same command is still
// on screen. Preserve focus and disclosure only for an unambiguous call.
function ToolStack(props) {
  const records = createMemo(() => props.tools);
  const calls = createMemo(() => toolCallNumbers(records()));
  function key(record) {
    const id = record.call?.id;
    return calls().get(id) ? JSON.stringify([props.run, id]) : record;
  }
  return <div class="tool-stack">
    <For each={records()} keyed={key}>{tool => {
      const state = createMemo(() => toolPresentation(tool()));
      return <div class={"tool-row " + state().tone} tabindex="-1" data-tool-call={tool().call?.id}>
        <span class="tool-symbol" aria-hidden="true">{state().symbol}</span>
        <div class="tool-label">
          <Show when={props.showTools !== false} fallback={<>tool {toolRecordLabel(tool())} · {state().status} · hidden</>}>
            {toolRecordLabel(tool())}<span class="tool-status"> · {state().status}</span>
            <Show when={props.commandOutput && tool().call?.name === "bash" && typeof tool().output?.content === "string" && tool().output.content}>
              {output => <details class="command-output">
                <summary>Command output{(tool().output.truncated || output().length > 8192) && " (truncated)"}</summary>
                <pre dir="auto">{output().slice(0, 8192)}</pre>
              </details>}
            </Show>
          </Show>
        </div>
      </div>;
    }}</For>
  </div>;
}

function Message(props) {
  const assistant = () => props.role === "assistant";
  return (
    <article tabindex="-1" class={"message " + props.role} aria-label={assistant() ? "Assistant" : props.opening ? "Opening prompt" : "Your prompt"}>
      <div class="message-head">
        <strong>{assistant() ? "aw" : props.opening ? "Prompt" : "You"}</strong>
        <Show when={props.outcome}><span>{props.outcome}</span></Show>
      </div>
      <Show when={assistant()} fallback={<div class="message-body">{props.text}</div>}>
        <Show when={props.showThinking && props.outcome === "streaming" && !String(props.text || "").trim()}>
          <div class="thinking-row">Thinking…</div>
        </Show>
        <div class="message-body" innerHTML={renderMarkdown(props.text || "")} />
      </Show>
      <Show when={props.tools?.length}>
        <ToolStack tools={props.tools} run={props.run} showTools={props.showTools} commandOutput={props.commandOutput} />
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

function statusValue(item, snapshot, account) {
  if (!snapshot) return "";
  switch (item) {
    case "model": return account?.model || snapshot.model || "";
    case "profile": return snapshot.profile || "";
    case "agent": return snapshot.saved?.title || "Agent";
    case "tools": return snapshot.tools?.length ? `${snapshot.tools.length} tools` : "tools off";
    case "session": return snapshot.saved?.session_id || "";
    default: return "";
  }
}

function AgentStatus(props) {
  const items = () => {
    const seen = new Set();
    return (props.ui?.status_lines || [])
      .flatMap(line => [...(line.items || []), ...(line.right_items || [])])
      .filter(item => {
        if (seen.has(item) || !statusValue(item, props.snapshot, props.account)) return false;
        seen.add(item);
        return true;
      });
  };
  return <Show when={items().length}><div class="browser-agent-status"><For each={items()}>{item => <span>{statusValue(item, props.snapshot, props.account)}</span>}</For></div></Show>;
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
        aria-label="Tree view" aria-pressed={String(props.value === "tree")}
      >
        <Icon name="tree" size={13} />
      </button>
      <button
        class={props.value === "list" ? "active" : ""}
        onClick={() => props.onChange("list")}
        title="List view"
        aria-label="List view" aria-pressed={String(props.value === "list")}
      >
        <Icon name="list" size={13} />
      </button>
    </div>
  );
}

function CommandBar(props) {
  const categories = [
    [">", "Actions"], ["!", "Windows"], ["@", "Files"], ["#", "Sessions"],
    ["$", "Terminals"], ["/", "Commands"], ["&", "Agents"],
  ];
  const [query, updateQuery] = createSignal("");
  const [open, setOpen] = createSignal(false);
  const [page, setPage] = createSignal(0);
  function setQuery(value) {
    setPage(0);
    updateQuery(value);
  }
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
    ...(props.startFolder ? [
      { key: "start-here", label: "Start here", meta: props.startFolder, icon: "chat", run: props.startHere },
    ] : []),
    { key: "chat", label: "Go to Agent", meta: "View", icon: "chat", target: "chat", run: props.chat },
    { key: "sessions", label: "Show Sessions", meta: "Explorer", icon: "tree", target: "nav", run: () => props.nav("sessions") },
    ...(props.findConversation ? [
      { key: "find", label: "Find in conversation", meta: "Ctrl / ⌘ F", icon: "search", run: props.findConversation },
    ] : []),
    { key: "activity", label: "Show Activity", meta: "Explorer", icon: "list", target: "nav", run: () => props.nav("activity") },
    { key: "dashboard", label: "Dashboard · Overview", meta: "Summary · To-do", icon: "dashboard", run: props.dashboard },
    ...(props.codeReview ? [
      { key: "code-review", label: "Dashboard · Code review", meta: "Conversation · Diff", icon: "dashboard", run: props.codeReview },
    ] : []),
    { key: "center", label: "Show Command Center", meta: "View", icon: "board", run: props.center },
    { key: "automations", label: "Show Automations", meta: "Rules · History", icon: "clock", run: props.automations },
    { key: "automation-history", label: "Automation history", meta: "#automation", icon: "tree", run: props.history },
    { key: "machines", label: "Show Machines", meta: "View", icon: "tree", run: props.machines },
    ...(props.workspaceEnabled ? [
      { key: "files", label: "Show Files", meta: "Explorer", icon: "file", target: "nav", run: () => props.nav("files") },
    ] : []),
    ...(props.gitEnabled ? [
      { key: "git", label: "Show Git", meta: "Explorer", icon: "git", target: "nav", run: () => props.nav("git") },
    ] : []),
    ...(props.revealKind ? [
      { key: "reveal", label: props.revealKind === "files" ? "Reveal in Files" : "Reveal in Git", meta: "Document", icon: "tree", run: props.reveal },
    ] : []),
    ...(props.canReturn ? [
      { key: "back", label: "Back to Document", meta: "Document", icon: "file", run: props.back },
    ] : []),
    { key: "settings", label: "Open Settings", meta: "Action", icon: "settings", target: "settings", run: props.settings },
  ];

  createEffect(() => [parsed(), open(), props.workspaceEnabled, props.remote, props.workspaceToken], ([{ category, body }, shown, enabled, remote]) => {
    const value = body.trim();
    clearTimeout(timer);
    searchAbort?.abort();
    const token = request = {};
    if (!shown || !enabled || value.length < 2 || ((category || remote) && category !== "@")) {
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

  const sessionRows = createMemo(() => {
    if (!open()) return [];
    const { category, body } = parsed();
    if (category && category !== "#") return [];
    const query = category === "#" && automationQuery("#" + body) ? "#" + body : body;
    return branchRows(matchingSessions(props.sessions, query));
  });
  const results = createMemo(() => {
    if (!open()) return [];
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
            detail: tab.detail,
            current: tab.id === props.currentTab,
            meta: tab.detail || tab.path === tab.title ? "" : tab.path.replace(tab.title + " · ", ""),
            icon: tab.icon,
            target: tab.id === "chat" ? "chat" : "tab",
            run: () => props.activateTab(tab.id),
          });
        }
      }
    }
    if (props.terminals && (includes("$") || category === ">") && match("Open local terminals")) {
      result.push({ key: "terminals", label: "Open local terminals", meta: "View", icon: "command", target: "tab",
        run: props.terminals });
    }
    for (const row of sessionRows()) result.push(row);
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
    return result;
  });
  const visible = createMemo(() => resultPage(results(), page(), 60));
  // Build actions and identity keys only for the visible branches.
  const items = createMemo(() => visible().rows.map(row => {
    if (!row.session) return row;
    const { session, branch } = row;
    const current = currentBranch(props.saved, session, branch);
    return {
      key: "session:" + branchKey(props.source, session, branch),
      label: session.title || "Untitled",
      folder: session.directory,
      meta: (current ? "Current" : session.automation ? "#automation" : "Session") + " · " + branch.name + (session.shared ? " · shared" : ""),
      icon: "chat",
      target: "chat",
      run: () => props.openSession(session.id, branch.id, Boolean(session.shared)),
    };
  }));
  function goToPage(index) {
    if (index < 0 || index > visible().last) return;
    setSelectedKey(null);
    setPage(index);
    input?.focus();
  }
  const pageIndex = createMemo(() => visible().index);
  createEffect(() => [query(), pageIndex()], () => {
    const menu = dialog?.querySelector(".command-menu");
    if (menu) menu.scrollTop = 0;
    if (parsed().category === "!" && !parsed().body.trim()) {
      queueMicrotask(() => dialog?.querySelector('.command-menu [aria-current="true"]')?.scrollIntoView({ block: "nearest" }));
    }
  });

  // A blank palette is for browsing. Opening it must never arm an effectful
  // first row; arrows or a click deliberately select one.
  createEffect(() => [query(), items()], ([value, rows], previous) => {
    const changed = value !== previous?.[0];
    const arm = Boolean(parsed().body.trim());
    setSelectedKey(key => {
      if (changed || key === undefined) return arm ? rows[0]?.key : null;
      return rows.some(item => item.key === key) ? key : null;
    });
  });
  const selected = createMemo(() => {
    const index = items().findIndex(item => item.key === selectedKey());
    return index < 0 ? null : index;
  });
  createEffect(selected, index => {
    if (index !== null) queueMicrotask(() =>
      dialog?.querySelector(`#command-option-${index}`)?.scrollIntoView({ block: "nearest" }));
  });

  const status = createMemo(() => {
    const { category, body } = parsed();
    if (category === "$" && !items().length) return "No matching terminal layout is available.";
    if (category === "/") return "Slash commands are available in the native app.";
    if (category === "@" && !props.workspaceEnabled) return "File browsing is unavailable for this owner.";
    if (!category || category === "@") {
      if (files().state === "loading") return "Searching files…";
      if (files().state === "error") return files().error || "File search unavailable. Change the query to try again.";
      if (category === "@" && body.trim().length < 2) return "Type at least two characters to search files.";
    }
    return items().length ? "" : "No matches";
  });

  props.registerWindows(() => show("!"));
  function show(prefix = "") {
    if (open()) { input?.focus(); return; }
    const element = document.activeElement;
    invokingFocus = { element, selection: textSelection(element) };
    setQuery(prefix);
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
      if (selection) element.setSelectionRange(...selection);
    } else launcher?.focus({ preventScroll: true });
  }

  async function choose(key = selectedKey()) {
    if (!key) return;
    const item = items().find(row => row.key === key);
    if (!item) return;
    close();
    const origin = document.activeElement;
    const succeeded = await item.run();
    // A slow read must not take focus from a control the user chose meanwhile.
    const focusUnchanged = document.activeElement === origin ||
      (!origin?.isConnected && document.activeElement === document.body);
    if (succeeded !== false && !open() && focusUnchanged) props.focusSurface(item.target);
  }

  function categoryLabel(item) {
    if (item.key.startsWith("tab:")) return "Windows";
    if (item.key.startsWith("session:")) return "Sessions";
    if (item.key.startsWith("file:")) return "Files";
    if (item.key.startsWith("agent:")) return "Agents";
    return item.key === "terminals" ? "Terminals" : "Actions";
  }

  function category(prefix) {
    setQuery((parsed().category === prefix ? "" : prefix) + parsed().body);
    input?.focus();
  }

  function onKeyDown(event) {
    if (event.isComposing || event.defaultPrevented || event.altKey || event.metaKey || event.ctrlKey || event.shiftKey) return;
    if ((event.key === "PageDown" || event.key === "PageUp") && visible().last) {
      const index = visible().index + (event.key === "PageDown" ? 1 : -1);
      if (index < 0 || index > visible().last) return;
      event.preventDefault();
      goToPage(index);
    } else if (event.key === "ArrowDown" || event.key === "ArrowUp") {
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
      if (document.querySelector('[aria-modal="true"], dialog[open]') && !open()) return;
      event.preventDefault();
      show();
    }
  }

  onSettled(() => window.addEventListener("keydown", globalKey));
  onCleanup(() => {
    clearTimeout(timer);
    request = {};
    searchAbort?.abort();
    window.removeEventListener("keydown", globalKey);
  });

  return (
    <>
      <button class="palette-launcher" ref={element => { launcher = element; }} onClick={() => show()}
        aria-haspopup="dialog" aria-expanded={String(open())} aria-label="Open Command Palette"
        title="Command Palette · Ctrl+Shift+P / F1">
        <Icon name="search" size={14} /><kbd>F1</kbd>
      </button>
      <Show when={open()}>
        <Portal><dialog class="command-palette" aria-modal="true" aria-labelledby="command-title"
          ref={element => {
            dialog = element;
            queueMicrotask(() => {
              if (!element.isConnected || !open()) return;
              element.showModal();
              if (parsed().category !== "!" || matchMedia("(pointer: fine)").matches) input?.focus();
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
          <header class="command-palette-head"><h2 id="command-title">{parsed().category === "!" ? "Open tabs" : "Command Palette"}</h2>
            <button class="icon-button" onClick={close} aria-label="Close Command Palette"><Icon name="close" size={14} /></button>
          </header>
          <div class="command-search"><Icon name="search" size={16} />
            <input ref={element => { input = element; }} value={query()} onInput={event => setQuery(event.currentTarget.value)} onKeyDown={onKeyDown}
              role="combobox" aria-label="Search commands and resources" aria-autocomplete="list" aria-expanded="true"
              aria-controls="command-results" aria-activedescendant={selected() === null ? undefined : `command-option-${selected()}`}
              placeholder="Search, or type a category prefix…" autocomplete="off" spellcheck={false} />
          </div>
          <div class="command-categories" role="group" aria-label="Search category">
            <button aria-pressed={String(!parsed().category)} onClick={() => { setQuery(parsed().body); input?.focus(); }}>All</button>
            <For each={categories}>{([prefix, label]) =>
              <button aria-pressed={String(parsed().category === prefix)} onClick={() => category(prefix)}><span>{prefix}</span> {label}</button>
            }</For>
          </div>
          <div class="command-menu" id="command-results" role="listbox" aria-label="Command Palette results" aria-busy={String(files().state === "loading")}>
            <For each={items()}>{(item, index) => (
              <div id={`command-option-${index()}`} role="option" aria-selected={String(index() === selected())}
                aria-posinset={visible().start + index() + 1} aria-setsize={visible().total}
                aria-current={item.current ? "true" : undefined}
                class={index() === selected() ? "selected" : ""}
                onMouseDown={event => event.preventDefault()} onClick={() => void choose(item.key)}>
                <span class="command-kind" data-kind={categoryLabel(item)}>{categoryLabel(item)}</span>
                <Icon name={item.icon} class="command-glyph" size={14} />
                <span class="command-label">{item.label}
                  <Show when={item.detail}><small class="session-folder tab-detail"><bdi>{item.detail}</bdi></small></Show>
                  <Show when={item.folder}><small class="session-folder" title={item.folder}><bdi>{item.folder}</bdi></small></Show>
                </span>
                <Show when={item.current}><small class="current-window">Current</small></Show>
                <Show when={item.meta}><span class="command-meta" title={item.meta}>{item.meta}</span></Show>
              </div>
            )}</For>
          </div>
          <Show when={status()}><div class="command-empty" role="status">{status()}</div></Show>
          <footer class="command-footer">
            <span>↑ ↓ choose · Enter open · Esc cancel{visible().last ? " · PgUp / PgDn" : ""}</span>
            <Show when={visible().last} fallback={<span>F1 · Ctrl Shift P</span>}>
              <ResultPages page={visible()} label="Command results" go={goToPage} />
            </Show>
          </footer>
        </dialog></Portal>
      </Show>
    </>
  );
}

function SessionNavigator(props) {
  const [expanded, setExpanded] = createSignal(new Set());
  const [collapsedMatches, setCollapsedMatches] = createSignal(new Set());
  const [missed, setMissed] = createSignal(false);
  const [view, setView] = createSignal("tree");
  const [query, setQuery] = createSignal("");

  const [page, setPage] = createSignal(0);
  const tree = () => view() === "tree";
  const size = (mode = view()) => mode === "tree" ? 20 : 40;
  const opened = (id, text, expanded, collapsed) => text.trim() ? !collapsed.has(id) : expanded.has(id);
  const isOpen = id => opened(id, query(), expanded(), collapsedMatches());
  const family = createMemo(() => sessionTree(props.sessions, query()));
  const rows = createMemo(() => tree()
    ? family().filter(session => session.ancestors.every(isOpen))
    : branchRows(matchingSessions(props.sessions, query())));
  const visible = createMemo(() => resultPage(rows(), page(), size()));
  let list;
  function goToPage(index) {
    setMissed(false);
    list.scrollTop = 0;
    setPage(index);
  }
  function search(value) {
    setQuery(value);
    goToPage(0);
    setCollapsedMatches(new Set());
  }
  function sessionLabel(session, branch) {
    return <span class="session-label">
      <span class="nav-row-main">
        <span class="nav-row-name">{session.title || "Untitled"}</span>
        <Show when={branch}><span class="nav-row-detail">{branch.name}{session.shared ? " · shared" : ""}</span></Show>
      </span>
      <Show when={session.directory}><small class="session-folder"><bdi>{session.directory}</bdi></small></Show>
    </span>;
  }

  const hasDraft = (session, branch) => props.drafts.size && props.drafts.has(branchKey(props.source, session, branch));
  function branchRow(session, branch, tree) {
    const active = () => currentBranch(props.snapshot?.saved, session, branch);
    const open = createMemo(() => props.inspected(session, branch));
    const depth = tree ? session.ancestors.length + branch.ancestors.length : 0;
    const parent = tree && session.branches.find(b => b.id === session.fork_parents?.[branch.id]);
    return <div class="session-branch-actions" style={{ "--family-depth": Math.min(depth, 6) }}>
      <button class={"nav-row " + (tree ? "branch-row " : "") + (active() ? "active" : "")}
        aria-current={active() ? "true" : undefined} aria-description={tree ? [session.directory, parent && "Fork of " + parent.name].filter(Boolean).join(" · ") : undefined}
        aria-label={tree ? `${branch.name} · ${session.title || "Untitled"}${session.shared ? " · shared" : ""}${hasDraft(session, branch) ? " · Draft" : ""}` : undefined}
        onClick={() => props.openSession(session.id, branch.id, Boolean(session.shared))} title={session.directory}>
        <Show when={tree} fallback={<>
          <Icon name="chat" size={13} />
          {sessionLabel(session, branch)}
        </>}>
          <span class="tree-guide" />
          <Icon name="branch" size={12} />
          <span class="nav-row-name" title={parent ? "Fork of " + parent.name : undefined}>{branch.name}</span>
        </Show>
        <Show when={hasDraft(session, branch)}><span class="draft-badge">Draft</span></Show>
      </button>
      <button class="mini-icon nav-readonly" type="button" disabled={!props.canInspect || session.shared}
        data-inspected={currentBranch(props.restore?.target, session, branch) && !session.shared ? "" : undefined}
        onClick={event => props.openReadonly(session, branch, {
          from: "explorer", mode: view(), query: query(), page: visible().index,
          expanded: expanded(), collapsed: collapsedMatches(), ...resultPosition(list, event.currentTarget),
        })}
        data-open={String(open())} aria-description={session.directory}
        aria-label={`${open() ? "Go to tab for" : "Open read-only view of"} ${session.title || "Untitled"} · ${branch.name}`}
        title={session.shared ? "Read-only views of shared entries are unavailable."
          : open() ? "Go to the open read-only tab" : "Open read-only view"}>{open() ? "Go to tab" : "View"}</button>
    </div>;
  }

  const currentSessionId = createMemo(() => props.snapshot?.saved?.session_id);
  const currentBranchId = createMemo(() => props.snapshot?.saved?.branch_id);
  const current = createMemo(() => props.sessions.find(s => s.id === currentSessionId()));
  const currentQuery = () => current()?.automation ? "#automation" : "";
  const currentIndex = createMemo(() => current()
    ? branchIndex(matchingSessions(props.sessions, currentQuery()), currentSessionId(), currentBranchId(), tree()) : -1);
  createEffect(() => props.restore, point => {
    if (!point) return;
    const { session_id, branch_id } = point.target;
    const restored = point.mode === "tree"
      ? sessionTree(props.sessions, point.query).filter(s => s.ancestors.every(id => opened(id, point.query, point.expanded, point.collapsed)))
      : matchingSessions(props.sessions, point.query);
    const index = branchIndex(restored, session_id, branch_id, point.mode === "tree");
    setView(point.mode);
    setQuery(point.query);
    setExpanded(point.expanded);
    setCollapsedMatches(point.collapsed);
    setPage(index < 0 ? point.page : Math.floor(index / size(point.mode)));
    onSettled(() => {
      if (props.restore !== point || !list.isConnected) return;
      setMissed(!restoreResult(list, point));
      props.restored();
    });
  });
  function revealCurrent() {
    if (currentIndex() < 0) return;
    search(currentQuery());
    const outline = sessionTree(props.sessions, currentQuery());
    const path = outline.find(s => s.id === currentSessionId())?.ancestors || [];
    const next = new Set([...expanded(), ...path, currentSessionId()]);
    setExpanded(next);
    const shown = outline.filter(s => currentQuery() || s.ancestors.every(id => next.has(id)));
    const index = tree() ? branchIndex(shown, currentSessionId(), currentBranchId(), true) : currentIndex();
    setPage(Math.floor(index / size()));
    onSettled(() => {
      const row = list.querySelector(".nav-row.active");
      row?.focus({ preventScroll: true });
      row?.scrollIntoView({ block: "nearest" });
    });
  }
  createEffect(() => current()?.id, id => {
    if (!id) return;
    const path = sessionTree(props.sessions, currentQuery()).find(s => s.id === id)?.ancestors || [];
    setExpanded(previous => new Set([...previous, ...path, id]));
  });

  function toggle(id) {
    const update = query().trim() ? setCollapsedMatches : setExpanded;
    update(current => {
      const next = new Set(current);
      next.has(id) ? next.delete(id) : next.add(id);
      return next;
    });
  }

  return (
    <div class="navigator session-navigator">
      <Show when={props.sessions.length || query()}>
        <div class="navigator-toolbar">
          <NavigatorSearch value={query()} onInput={search} placeholder="Search sessions" />
          <ViewToggle value={view()} onChange={mode => { goToPage(0); setView(mode); }} />
        </div>
        <div class="navigator-caption">
          <span>{automationQuery(query()) ? "#automation · " : ""}{visible().total} {tree() ? "sessions" : "branches"}</span>
          <Show when={currentIndex() >= 0}>
            <button class="quiet navigator-status" onClick={revealCurrent}
              title="Clear search and reveal the current branch">Current</button>
          </Show>
        </div>
      </Show>
      <Show when={missed()}><div class="session-notice" role="status">The inspected branch is no longer in these results.</div></Show>
      <ResultPages page={visible()} label="Session results" go={goToPage} />
      <div class="tree-list" ref={element => { list = element; }}>
        <For each={visible().rows}>
          {row => {
            if (row.branch) return branchRow(row.session, row.branch, false);
            const session = row;
            const activeSession = () => props.snapshot?.saved?.session_id === session.id;
            const branches = () => forkTree(session);
            const open = () => isOpen(session.id);
            return (
              <>
                <button
                  class={"nav-row session-row " + (activeSession() ? "active-parent" : "")}
                  style={{ "--family-depth": Math.min(session.ancestors.length, 6) }}
                  aria-expanded={String(open())} onClick={() => toggle(session.id)}
                  title={[session.directory, session.parent && "Child · " + session.parent.state].filter(Boolean).join(" · ")}
                >
                  <span class="chevron">
                    <Icon name={open() ? "chevronDown" : "chevronRight"} size={12} />
                  </span>
                  {sessionLabel(session)}
                  <Show when={!open() && session.branches.some(branch => hasDraft(session, branch))}><span class="draft-badge">Draft</span></Show>
                  <Show when={session.childCount}><span class="family-count">{session.childCount} {session.childCount === 1 ? "child" : "children"}</span></Show>
                  <Show when={session.shared}><span class="nav-row-shared">shared</span></Show>
                  <Show when={branches().length > 1}><span class="nav-row-count">{branches().length}</span></Show>
                </button>
                <Show when={open()}>
                  <For each={branches()}>
                    {branch => branchRow(session, branch, true)}
                  </For>
                </Show>
              </>
            );
          }}
        </For>
        <Show when={!visible().total}>
          <div class="navigator-empty">{query().trim() ? "No matching sessions" : "No saved sessions yet."}
            <Show when={!query().trim() && props.sessions.some(s => s.automation)}>
              <button type="button" class="quiet" onClick={props.history}>View automation history</button>
            </Show></div>
        </Show>
      </div>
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
  const listings = createMemo(() => props.state?.listings || {}, { equals: sameEntries });
  const nodes = createMemo(() => new Map(Object.entries(listings()).map(([path, result]) => [path, result.entries || []])));
  const expandedPaths = createMemo(() => props.state?.navigator.expanded || [""], { equals: sameEntries });
  const expanded = createMemo(() => new Set(expandedPaths()));
  const folder = () => props.state?.navigator.directory || "";
  const search = createMemo(() => props.state?.search);
  const view = createMemo(() => props.state?.navigator.view || "tree");
  const query = createMemo(() => props.state?.navigator.query || "");
  const filter = () => props.activity ? props.state.navigator.filter : "all";
  const filtered = () => filter() !== "all";
  const activity = () => props.activity?.[filter()]?.read();
  const searching = () => !filtered() && Boolean(query().trim() && props.state?.pending);
  const showAll = () => patch({ filter: "all", query: "" });
  function patch(value) {
    try { props.controller.patchNavigator(props.id, value); }
    catch (error) { props.fail(error.message); }
  }
  const setView = value => patch({ view: value });
  const setQuery = value => patch({ query: value });
  const setExpanded = value => patch({ expanded: [...value] });

  async function load(path = "", force = false) {
    if (!force && nodes().has(path)) return true;
    return props.controller.loadNavigator(props.id, { op: "files", path });
  }

  onSettled(() => { if (!props.passive && !filtered()) void load(""); });
  createEffect(() => [props.state?.navigator.filter === "all" ? query().trim() : "", props.passive], ([value, passive]) => {
    if (passive || !value) return;
    const timer = setTimeout(() => {
      void props.controller.loadNavigator(props.id, { op: "file_search", query: value, limit: 120 });
    }, 120);
    return () => clearTimeout(timer);
  });

  async function enterFolder(path) {
    const before = props.state;
    if (await load(path)) {
      const current = props.controller.getContainer(props.id);
      if (current?.generation === before.generation && current.navigator === before.navigator) {
        patch({ view: "list", directory: path, query: "", filter: "all" });
      }
    }
  }

  async function toggle(row) {
    const { entry } = row;
    if (filtered() && entry.kind === "directory") {
      if (!row.branch) return enterFolder(entry.path);
      const next = new Set(props.state.navigator.collapsed);
      if (!next.delete(row.key)) next.add(row.key);
      return patch({ collapsed: [...next] });
    }
    if (entry.kind !== "directory") {
      if (entry.kind === "file") props.openFile(props.id, entry.path);
      return;
    }
    if (view() === "list" || query().trim()) return enterFolder(entry.path);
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
      if (isTreeNoise(entry.path) && !props.activePath?.startsWith(entry.path + "/") && props.activePath !== entry.path) continue;
      out.push({ entry, depth });
      if (entry.kind === "directory" && expanded().has(entry.path)) {
        treeRows(entry.path, depth + 1, out);
      }
    }
    return out;
  }

  const visible = createMemo(() => {
    if (filtered()) return activityRows(activity(), props.state.navigator);
    if (query().trim()) {
      return (search()?.query === query().trim() ? search()?.entries || [] : [])
        .map(entry => ({ entry, depth: 0, search: true }));
    }
    if (view() === "tree") return treeRows("", 0, []);
    return (nodes().get(folder()) || [])
      .filter(entry => !isTreeNoise(entry.path) || entry.path === props.activePath)
      .map(entry => ({ entry, depth: 0 }));
  });
  const rowKey = row => row.key ?? "all:" + row.entry.path;
  const visibleByKey = createMemo(() => new Map(visible().map(row => [rowKey(row), row])));
  const outside = () => filtered() && activity()?.rows && props.activePath
    && !visible().some(row => row.entry.path === props.activePath);
  async function reveal() {
    const path = props.activePath;
    const doc = props.controller.listDocuments().find(doc =>
      doc.kind === "file" && doc.containerId === props.id && doc.data?.path === path);
    try {
      if (!doc || !await props.controller.revealDocument(doc.id, () => props.activePath === path)) {
        props.fail("This file is no longer available in its original view.");
      }
    } catch (error) { props.fail(error.message); }
  }

  async function refreshFiles() {
    if (filtered()) return props.activity[filter()].refresh();
    const originalQuery = query().trim();
    await props.controller.refreshNavigator(props.id);
    if (!originalQuery && !query().trim()) {
      for (const path of new Set([...expanded(), folder()])) {
        if (!props.state || props.state.unavailable) break;
        if (path) await load(path, true);
      }
    }
  }

  return (
    <div class={"navigator " + (props.passive ? "passive-navigator" : "")}>
      <Show when={props.activity}>
        <div class="segmented file-filters" role="group" aria-label="Files shown">
          <For each={["changed", "touched", "all"]}>{value =>
            <button type="button" class={filter() === value ? "active" : ""} aria-pressed={String(filter() === value)}
              onClick={() => filter() !== value && patch({ filter: value, query: "" })}>
              {{ changed: "Changed", touched: "Touched", all: "All files" }[value]}
            </button>}
          </For>
        </div>
      </Show>
      <div class="navigator-toolbar">
        <NavigatorSearch value={query()} onInput={setQuery} placeholder={filtered() ? "Filter paths" : "Search files"} />
        <ViewToggle value={view()} onChange={setView} />
        <button class="mini-icon" onClick={refreshFiles} title="Refresh files" aria-label="Refresh files">
          <Icon name="refresh" size={13} />
        </button>
      </div>
      <div class="navigator-caption">
        <Show when={!filtered() && view() === "list" && folder() && !query().trim()} fallback={
          <span title={props.state?.label}>Files · {props.state?.label || "Unavailable"}</span>
        }>
          <button class="quiet folder-up" aria-label="Parent directory" title={folder()} onClick={() => enterFolder(dirname(folder()))}>
            ↑ {folder()}
          </button>
        </Show>
        <Show when={searching()}><span class="navigator-status">searching…</span></Show>
      </div>
      <Show when={!filtered() && props.state?.error}><div class="navigator-empty" role="status">{props.state.error}</div></Show>
      <div class="tree-list" onKeyDown={navigateRows}>
        <Show when={filtered()}>
          <div class="file-coverage" role="status">
            <Show when={activity()?.rows} fallback={activity()?.error || "Checking files…"}>
              Local read, ls, edit and write calls, including Batch nodes observed during a turn. No shell or restored history.
              <Show when={filter() === "changed"}> Edits compare to their starting version, not HEAD.</Show>
              <Show when={activity()?.incomplete}> Some paths omitted.</Show>
              <Show when={filter() === "changed" && !activity()?.git}> Git status unavailable.</Show>
            </Show>
          </div>
          <Show when={outside()}>
            <button type="button" class="quiet file-reveal" onClick={reveal}>Reveal in All files</button>
          </Show>
        </Show>
        <For each={visible().map(rowKey)}>
          {key => {
            const row = () => visibleByKey().get(key);
            const entry = () => row()?.entry || { kind: "unavailable", path: "", name: "" };
            const directory = () => entry().kind === "directory";
            const open = () => filtered() ? row()?.open && row()?.branch : directory() && view() === "tree" && !row()?.search && expanded().has(entry().path);
            const selected = () => props.activePath && props.activePath === entry().path;
            const title = () => {
              const touch = row()?.touch;
              const target = entry().path || "Workspace root";
              return [target, row()?.detail, touch && ("Turn " + touch.turn + " · " + new Date(touch.at * 1000).toLocaleString()),
                filtered() && directory() && !row()?.branch && "Open in All files"].filter(Boolean).join("\n");
            };
            return (<>
              <Show when={row()?.header}><div class="file-group">{row()?.header}</div></Show>
              <button
                class={"nav-row file-row " + (selected() ? "active" : "") + (directory() ? " directory" : "")}
                style={{ "--depth": String(row()?.depth || 0) }}
                onClick={() => toggle(row())} data-item={entry().path}
                aria-expanded={(filtered() ? row()?.branch : directory() && view() === "tree" && !row()?.search) ? String(open()) : undefined} disabled={entry().kind === "unsupported"}
                title={title()}
              >
                <span class="tree-indent" />
                <span class="chevron">
                  <Show when={directory()}>
                    <Icon name={open() ? "chevronDown" : "chevronRight"} size={11} />
                  </Show>
                </span>
                <Icon name={directory() ? "folder" : "file"} size={13} />
                <span class={"nav-row-main" + (row()?.detail ? " file-observation" : "")}>
                  <span class="nav-row-name">{entry().name}</span>
                  <Show when={row()?.detail}><span class="nav-row-detail">{row()?.detail}</span></Show>
                  <Show when={row()?.search}>
                    <span class="nav-row-detail">{dirname(entry().path)}</span>
                  </Show>
                </span>
              </button>
            </>);
          }}
        </For>
        <Show when={filtered() && activity()?.rows && !visible().length}>
          <div class="navigator-empty">
            {query().trim() ? "No matching paths." : filter() === "changed" ? "No observed changes to show." : "No file activity observed yet."}
            <button type="button" class="quiet file-reveal" onClick={showAll}>Show all</button>
          </div>
        </Show>
      </div>
      <Show when={!filtered() && !visible().length && !searching()}>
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
  const selected = createMemo(() => props.activeItem || props.state?.navigator.selected);
  const collapsedPaths = createMemo(() => props.state?.navigator.collapsed || [], { equals: sameEntries });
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

  createEffect(() => [mode(), context(), props.passive], ([nextMode, , passive]) => {
    if (!passive && !unavailable()) void load(nextMode);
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
      return label.replace(/^refs\/heads\//, "");
    }
    return item.label || item.path || item.key || "";
  }

  function rowDetail(item) {
    if (mode() === "worktrees") {
      return view() === "tree" ? (item.path || "") : (item.label || item.status || "");
    }
    if (mode() === "branches") return "Compare";
    return "";
  }

  return (
    <div class={"navigator " + (props.passive ? "passive-navigator" : "")}>
      <div class="git-mode-row">
        <div class="segmented git-modes" role="tablist" aria-label="Git view" onKeyDown={navigateTabs}>
          <For each={[["changes", "Changes"], ["worktrees", "Worktrees"], ["branches", "Branches"]]}>
            {entry => (
              <button
                class={mode() === entry[0] ? "active" : ""}
                onClick={() => setMode(entry[0])}
                role="tab"
                tabindex={mode() === entry[0] ? 0 : -1}
                aria-selected={String(mode() === entry[0])}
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
      <div class="navigator-caption git-context">
        <span class="branch-pill" title={props.state?.label}><Icon name="branch" size={11} />{inventory().branch || props.state?.label || "Unavailable"}</span>
        <Show when={props.browse && mode() === "branches" && !unavailable()}>
          <button class="snapshot-action" onClick={() => props.browse(props.id, "head")}>Browse HEAD</button>
        </Show>
        <Show when={loading()}><span class="navigator-status">refreshing…</span></Show>
      </div>
      <Show when={props.state?.error}><div class="navigator-empty" role="status">{props.state.error}</div></Show>
      <div class="tree-list" onKeyDown={navigateRows}>
        <For each={groups()}>
          {group => {
            const rows = createMemo(() => changeTreeRows(group));
            const byKey = createMemo(() => new Map(rows().map(row => [row.kind === "folder" ? row.key : row.item.id, row])));
            return (
            <>
              <Show when={group.name}>
                <button class="git-group" aria-expanded={String(!collapsed().has(group.name))} onClick={() => fold(group.name)}>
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
                        <div class={item.kind === "branch" ? "snapshot-branch-row" : ""}>
                          <button class={"nav-row git-row " + (selected() === item.id ? "active" : "")} data-item={item.id} onClick={() => open(item)}
                            aria-label={item.kind === "branch" ? "Compare " + rowName(item) + (item.status === "current" ? " (current)" : "") : undefined} title={item.path || item.key}>
                            <span class={"git-status status-" + (String(item.status || "").replace(/[^a-z0-9_-]+/gi, "_").toLowerCase() || "none")}>{item.kind === "branch" ? (item.status === "current" ? "✓" : "") : item.status || "·"}</span>
                            <Icon name={mode() === "branches" ? "branch" : mode() === "worktrees" ? "folder" : "file"} size={13} />
                            <span class="nav-row-main">
                              <span class="nav-row-name">{rowName(item)}</span>
                              <Show when={rowDetail(item)}>
                                <span class="nav-row-detail">{rowDetail(item)}</span>
                              </Show>
                            </span>
                          </button>
                          <Show when={item.kind === "branch" && props.browse}>
                            <button class="snapshot-action" aria-label={"View files at " + rowName(item)}
                              onClick={() => props.browse(props.id, { inventory_id: inventory().inventory_id, item_id: item.id })}>View files</button>
                          </Show>
                        </div>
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
                            data-item={key} class={"nav-row git-row git-tree-item " + (selected() === key ? "active" : "")}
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
                          aria-expanded={String(!collapsed().has(key))} onClick={() => fold(key)}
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
      <Show when={props.side.target()}><button class="quiet side-toggle" type="button" aria-expanded={String(props.side.expanded())}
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

function ConversationMessages(props) {
  const scope = createMemo(() => sessionTarget(props.snapshot));
  const pending = () => props.snapshot?.pending;
  const key = turn => Number.isSafeInteger(turn.id) ? scope() + ":" + turn.id : turn;
  const blocks = index => (props.context || []).filter(block => block.before_turn === index);
  return <>
    <For each={props.snapshot?.turns} keyed={key}>{(turn, index) => <>
      <For each={blocks(index())}>{block => <ContextCard block={block} />}</For>
      <Message role="user" text={turn().prompt} />
      <Message role="assistant" text={turn().answer} outcome={turn().outcome} tools={turn().tool_records}
        commandOutput={props.commandOutput} showTools={props.ui?.show_tool_calls} showThinking={props.ui?.show_thinking} />
    </>}</For>
    <For each={blocks(props.snapshot?.turns?.length || 0)}>{block => <ContextCard block={block} />}</For>
    <Show keyed when={pending() && JSON.stringify([scope(), pending().run_id])}>{run => <>
      <Message role="user" text={pending().prompt} />
      <Message role="assistant" text={pending().answer} outcome="streaming" tools={pending().tool_records}
        run={run}
        commandOutput={props.commandOutput} showTools={props.ui?.show_tool_calls} showThinking={props.ui?.show_thinking} />
    </>}</Show>
  </>;
}

function ConversationSearchButton(props) {
  return <button type="button" class={props.class} onClick={props.open} aria-label="Find in conversation"
    title="Find in conversation · Ctrl / ⌘ F"><Icon name="search" size={14} /></button>;
}

// Keep the transcript and composer in the same sized container across presets.
function ConversationPane(props) {
  return <div class="conversation-pane" hidden={!props.visible}>
    <Show when={props.split}>
      <div class="pane-bar">
        <span>Conversation</span>
        <button class="pane-icon" type="button" onClick={props.toggleMax}
          aria-label={props.maximized ? "Restore Conversation pane" : "Maximize Conversation pane"}>
          <span aria-hidden="true">{props.maximized ? "❐" : "⛶"}</span>
        </button>
      </div>
    </Show>
    <div class="current-agent-panel">{props.children}</div>
  </div>;
}

function CodeReviewPanes(props) {
  const review = () => props.review;
  const data = () => review()?.data;
  const visible = pane => props.active && (!props.maximized || props.maximized === pane);
  return <>
    <section class="review-pane review-diff-pane" hidden={!visible("diff")}>
      <div class="pane-bar">
        <span>{data() ? "Diff · " + basename(data().path || "review") : "Diff"}</span>
        <Show when={review()}>
          <RevealButton id={review().id} kind="review" available={props.revealTarget(review().id)} reveal={props.reveal} />
          <button class="pane-icon" type="button" onClick={() => props.breakOut(review().id)}
            aria-label="Break out Diff into a standalone tab" title="Break out">
            <Icon name="popout" size={12} />
          </button>
        </Show>
        <button class="pane-icon" type="button" hidden={props.compact} onClick={() => props.toggleMax("diff")}
          aria-label={props.maximized === "diff" ? "Restore Diff pane" : "Maximize Diff pane"}>
          <span aria-hidden="true">{props.maximized === "diff" ? "❐" : "⛶"}</span>
        </button>
      </div>
      <div class="review-diff-body">
        <Show when={data()} fallback={
          <div class="review-pane-empty">
            <span>{review()?.pending ? "Loading diff…" : review()?.error || "Select a change to see its diff here."}</span>
            <button type="button" class="quiet" onClick={props.git}>Browse Git changes</button>
          </div>
        }>
          <CodeDiff document={review()} active={visible("diff")} controller={props.controller} />
        </Show>
      </div>
    </section>

    <section class="review-pane review-terminal-pane" hidden={!props.terminals || !visible("terminal")}>
      <div class="pane-bar">
        <span>Local terminal</span>
        <button class="pane-icon" type="button" hidden={props.compact} onClick={() => props.toggleMax("terminal")}
          aria-label={props.maximized === "terminal" ? "Restore Terminal pane" : "Maximize Terminal pane"}>
          <span aria-hidden="true">{props.maximized === "terminal" ? "❐" : "⛶"}</span>
        </button>
      </div>
      <TerminalPane enabled={props.terminals} active={() => visible("terminal")} request={props.request} />
    </section>
  </>;
}

function WorkspaceContainerPanel(props) {
  const container = () => typeof props.container === "function" ? props.container() : props.container;
  const document = () => typeof props.document === "function" ? props.document() : props.document || null;
  const active = () => props.activeTab?.() === props.tabId;
  const maximized = () => props.compact ? document() && !props.listing ? "preview" : "navigator" : props.maximized();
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
              <button class="pane-icon" type="button" hidden={props.compact} onClick={() => props.toggleMax("navigator")}
                aria-label={maximized() === "navigator" ? "Restore navigator pane" : "Maximize navigator pane"}
                title={maximized() === "navigator" ? "Restore" : "Maximize"}>
                <span aria-hidden="true">{maximized() === "navigator" ? "❐" : "⛶"}</span>
              </button>
            </div>
          </div>
          <div class="contained-pane-body navigator-pane-body">
            <Show when={kind() === "files"}
              fallback={<GitNavigator passive id={container()?.id} state={container()} controller={props.controller}
                fail={props.fail} openReview={props.preview} browse={props.browse} />}>
              <FilesNavigator passive id={container()?.id} state={container()} controller={props.controller} activity={props.activity}
                fail={props.fail} openFile={props.preview} activePath={activePath()} />
            </Show>
          </div>
        </section>

        <section class="contained-pane contained-preview-pane" hidden={maximized() === "navigator"}>
          <div class="pane-bar">
            <Show when={props.compact}>
              <button class="quiet preview-back" type="button" onClick={props.back}>← {kind() === "files" ? "Files" : "Changes"}</button>
            </Show>
            <span>{previewTitle()}</span>
            <div class="pane-actions">
              <Show when={document()?.kind === "review" && data() && props.codeReview}>
                <button class="pane-icon" type="button" onClick={() => props.codeReview()}
                  aria-label="Open in Code review dashboard" title="Open in Code review dashboard">
                  <Icon name="dashboard" size={14} />
                </button>
              </Show>
              <Show when={document()}>
                <RevealButton id={document().id} kind={document().kind} available={props.revealTarget(document().id)} reveal={props.reveal} />
              </Show>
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
              <button class="pane-icon" type="button" hidden={props.compact} onClick={() => props.toggleMax("preview")}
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
                  ? "Choose a file to preview it. Open it in a tab to keep it alongside other files."
                  : "Choose a change to inspect its read-only diff."}
              </div>
            }>
              <Show when={document()?.pending}><div class="document-state" role="status">Loading…</div></Show>
              <Show when={document()?.error}><div class="document-state" role="status">{document().error}</div></Show>
              <Show when={data()} fallback={<div class="contained-empty">{document()?.pending ? "" : "This preview is unavailable."}</div>}>
                <Show when={document()?.kind === "file"} fallback={
                  <CodeDiff document={document()} active={active()} controller={props.controller} />
                }>
                  <CodeFile document={document()} inspector={props.inspector} active={active() && maximized() !== "navigator"} onCheckAccess={checkAccess}
                    onAsk={read => props.askFile(document().id, read)} />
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

const trustedBrowser = Boolean(document.querySelector('meta[name="aw-trusted-browser"]'));

function Settings(props) {
  const [section, setSection] = createSignal("providers");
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
      'button:not(:disabled), input:not(:disabled), select:not(:disabled), textarea:not(:disabled), a[href], summary, [tabindex]:not([tabindex="-1"])'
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
  onSettled(() => {
    returnFocus = document.activeElement;
    queueMicrotask(() => dialogNode?.isConnected && dialogNode.querySelector(".modal-head button")?.focus());
  });
  onCleanup(() => {
    if (returnFocus?.isConnected) returnFocus.focus({ preventScroll: true });
  });
  const [state, setState] = createSignal(null);
  const [selected, setSelected] = createSignal("");
  let connectionName, keyInput, moreProviders;
  const [auth, setAuth] = createSignal("none");
  const [catalog, setCatalog] = createSignal(null);
  const [saving, setSaving] = createSignal(false);
  const [saved, setSaved] = createSignal("");
  const [restricted, setRestricted] = createSignal(false);
  let request;
  function resetCatalog() {
    request?.abort();
    request = null;
    setCatalog(null);
    setSaved("");
  }
  function resetKey(mode) {
    if (keyInput) keyInput.value = "";
    resetCatalog();
    setAuth(mode);
  }
  onCleanup(() => {
    request?.abort();
    if (keyInput) keyInput.value = "";
  });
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
  const retainingKey = () => selectedProfile()?.stored_key && selected() === draft().name &&
    selectedProfile().profile.kind === draft().kind && selectedProfile().profile.base_url === draft().base_url;
  const savedModel = createMemo(() => {
    const entry = selectedProfile();
    const p = entry?.profile;
    const d = draft();
    return entry?.local && entry.name === d.name && entry.dialect === d.dialect &&
      p.kind === d.kind && p.base_url === d.base_url && p.model === d.default_model &&
      (p.api_key_env || "") === d.api_key_env &&
      auth() === (entry.stored_key ? "key" : p.api_key_env ? "environment" : "none") ? entry : null;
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
    moreProviders.open = false;
    resetKey(auth());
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
    resetKey(auth());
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
    if (state()) applyThemePreference(state().ui?.theme || "system", { persist: false });
    props.close();
  }

  async function load() {
    if (props.paired) return;
    try {
      const value = await api("/api/settings");
      setState(value);
      setUiDraft(normalizedUi(value.ui));
      applyThemePreference(value.ui?.theme || "system", { persist: true });
      const name = value.default_profile || value.profiles?.find(p => !p.builtin)?.name || value.profiles?.[0]?.name || "";
      setSelected(name);
      fill(name, value);
    } catch (e) {
      if (e.status === 403) setRestricted(true);
      else setError(e.message);
    }
  }
  onSettled(() => { void load(); });

  function fill(name, value = state()) {
    const entry = value?.profiles?.find(item => item.name === name);
    if (!entry) return;
    const p = entry.profile;
    resetKey(entry.stored_key || (entry.builtin && p.api_key_env && !entry.credential_available)
      ? "key" : p.api_key_env ? "environment" : "none");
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
    resetKey(kind === "ollama" ? "none" : "key");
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
  }

  function customProfile(kind, name, base_url = "", dialect = "") {
    resetKey(kind === "ollama" ? "none" : "key");
    moreProviders.open = false;
    setSelected("");
    setError("");
    setDraft({
      name, kind, dialect, base_url, default_model: "", models: "", api_key_env: "",
      allow_insecure_http: false, make_default: !state()?.default_profile,
    });
    queueMicrotask(() => connectionName?.select());
  }

  function connectionBody() {
    const d = draft();
    const replacement = auth() === "key" && keyInput?.value;
    if (auth() === "key" && !replacement && !retainingKey()) throw new Error("Enter an API key.");
    if (replacement && !/^[!-~]{1,8192}$/.test(replacement)) throw new Error("Enter a single API key without whitespace.");
    if (auth() === "environment" && !/^[A-Za-z_][A-Za-z_0-9]*$/.test(d.api_key_env)) {
      throw new Error("Enter the variable name, not the key.");
    }
    return {
      ...d,
      dialect: d.dialect || null,
      create_only: selected() !== d.name || Boolean(selectedProfile()?.builtin),
      default_model: d.default_model.trim() || null,
      models: d.models.split(/\r?\n/).map(value => value.trim()).filter(Boolean),
      auth: auth() === "key" && !replacement ? "keep" : auth(),
      api_key: replacement || undefined,
      api_key_env: auth() === "environment" ? d.api_key_env : null,
    };
  }

  async function testConnection() {
    resetCatalog();
    setError("");
    const current = request = new AbortController();
    setCatalog({ loading: true });
    try {
      const models = await api("/api/settings/catalog", connectionBody(), 30000, { signal: current.signal });
      if (request === current) setCatalog({ models });
    } catch (e) {
      if (request === current) {
        setCatalog(null);
        setError(e.message);
      }
    }
  }

  async function save(event) {
    event.preventDefault();
    if (saving()) return;
    resetCatalog();
    setSaving(true);
    setError("");
    try {
      const name = draft().name;
      const response = api("/api/settings/profile", connectionBody());
      if (keyInput) keyInput.value = "";
      const next = await response;
      setState(next);
      setSelected(name);
      fill(name, next);
      setSaved(name + " saved" + (next.default_profile === name ? " as default." : "."));
      await props.changed();
    } catch (e) {
      setError(e.message);
    } finally {
      setSaving(false);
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
      : "Remove profile " + profile.name + (profile.stored_key ? " and its saved API key?" : "?");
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
        ref={element => { dialogNode = element; }} tabindex="-1" onKeyDown={modalKeyDown}>
        <header class="modal-head">
          <h2>Settings</h2>
          <button class="quiet" onClick={() => void closeSettings()}>Close</button>
        </header>

        <Show when={state()?.local_single_user && !props.paired} fallback={
          <div class="settings">
            <Show when={props.paired || restricted()} fallback={<p role="status">{error() || "Loading settings…"}</p>}>
              <h3>Connections are managed on the host</h3>
              <p>Choose a shared model in the message composer. Pairing does not grant access to keys or host settings.</p>
              <p>To add or change a key, open <code>/connections</code> in the host terminal (locally or over SSH), or use a loopback-only <code>aw web</code> session. Restart the network listener to pick up changes.</p>
            </Show>
          </div>
        }>
        <div class="settings-tabs" role="tablist" aria-label="Settings sections" onKeyDown={navigateTabs}>
          <For each={[["providers", "Connections"], ["presentation", "Presentation"], ...(trustedBrowser ? [["devices", "Devices & Access"]] : [])]}>{([id, label]) =>
            <button class="quiet" role="tab" id={"settings-" + id} aria-controls={"panel-" + id}
              aria-selected={String(section() === id)} tabindex={section() === id ? 0 : -1}
              onClick={() => setSection(id)}>{label}</button>
          }</For>
        </div>
        <Show when={error()}><div class="settings-error" role="alert">{error()}</div></Show>
        <Show when={trustedBrowser}>
          <div class="settings" role="tabpanel" id="panel-devices" aria-labelledby="settings-devices" hidden={section() !== "devices"}>
            <Show when={section() === "devices"}>
              <TrustedDevices revision={props.deviceRevision} expired={props.expired} />
            </Show>
          </div>
        </Show>
        <div class="settings" role="tabpanel" id="panel-providers" aria-labelledby="settings-providers" hidden={section() !== "providers"}>
          <fieldset class="connection-editor" disabled={saving()}>
            <details ref={element => { moreProviders = element; }}>
              <summary>ChatGPT subscription, Azure or a custom API</summary>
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
            </details>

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
            <form aria-label="Provider connection" onSubmit={save} onInput={() => setSaved("")}>
              <Show when={selectedProfile()}>
                <div class="row">
                  <button class="quiet" type="button" onClick={anotherConnection}>Add another connection</button>
                  <span class="settings-note">Reuse the API, dialect and address with a separate name, models and key.</span>
                </div>
              </Show>
              <div class="settings-grid">
                <label class="field">
                  <span>Profile name</span>
                  <input ref={element => { connectionName = element; }} required maxlength="128" value={draft().name} onInput={event => { resetKey(auth()); setDraft({ ...draft(), name: event.currentTarget.value }); }} />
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
                      onChange={event => { resetCatalog(); setDraft({ ...draft(), dialect: event.currentTarget.value }); }}>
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
                <label class="field">
                  <span>Authentication</span>
                  <select value={auth()} onChange={event => resetKey(event.currentTarget.value)}>
                    <option value="key">API key</option>
                    <option value="environment">Environment variable</option>
                    <option value="none">No authentication</option>
                  </select>
                </label>
                <Show when={auth() === "key"}>
                  <label class="field">
                    <span>{retainingKey() ? "Replace API key" : "API key"}</span>
                    <input type="password" ref={element => { keyInput = element; }} autocomplete="off"
                      autocapitalize="none" spellcheck={false} required={!retainingKey()} onInput={resetCatalog}
                      placeholder={retainingKey() ? "Leave blank to keep saved key" : "Paste your API key"}
                      aria-describedby="key-status" />
                  </label>
                </Show>
                <Show when={auth() === "environment"}>
                  <label class="field">
                    <span>API-key environment variable</span>
                    <input autocapitalize="none" spellcheck={false} required value={draft().api_key_env}
                      onInput={event => { resetCatalog(); setDraft({ ...draft(), api_key_env: event.currentTarget.value }); }}
                      placeholder="Variable name, not the key" />
                  </label>
                </Show>
                <small class="settings-wide settings-note" id="key-status">
                  {auth() === "key" ? retainingKey()
                    ? selectedProfile().credential_available ? "API key saved locally in SecretStore." : "Stored key unavailable. Enter a replacement."
                    : "AW saves keys in the host’s encrypted SecretStore. Use HTTPS or a loopback URL."
                  : auth() === "environment" ? draft().api_key_env && draft().api_key_env === selectedProfile()?.profile.api_key_env
                    ? selectedProfile().credential_available ? "Variable set on the host." : "Variable not set on the host."
                    : "AW reads this variable on the host."
                  : "Use for a provider that does not require a key."}
                  <Show when={selectedProfile()?.stored_key && selected() === draft().name && (!retainingKey() || auth() !== "key")}>
                    {" "}Saving will remove the previous key.
                  </Show>
                </small>
                <Show when={draft().kind !== "azure"}>
                  <div class="row settings-wide">
                    <button class="quiet" type="button" onClick={testConnection} disabled={catalog()?.loading}>
                      {catalog()?.loading ? "Loading models…" : "Test connection & load models"}
                    </button>
                    <span role="status" class="settings-note">{catalog()?.models
                      ? "Catalog reached · " + catalog().models.length + " models. Inference not tested."
                      : "Requests the catalog only. No prompt or save."}</span>
                  </div>
                  <Show when={catalog()?.models?.length}>
                    <label class="field settings-wide">
                      <span>Discovered models</span>
                      <select value={draft().default_model} onChange={event => setDraft({ ...draft(), default_model: event.currentTarget.value })}>
                        <option value="" disabled>Choose a default model…</option>
                        <For each={catalog()?.models || []}>{id => <option value={id}>{id}</option>}</For>
                      </select>
                    </label>
                  </Show>
                </Show>
                <label class="field settings-wide">
                  <span>{draft().kind === "azure" ? "Deployment name" : "Default model"}</span>
                  <input required={draft().make_default || state()?.default_profile === draft().name} value={draft().default_model} onInput={event => setDraft({ ...draft(), default_model: event.currentTarget.value })} placeholder={draft().kind === "azure" ? "Deployment name" : "Explicit model ID"} />
                </label>
                <label class="field settings-wide">
                  <span>Additional {draft().kind === "azure" ? "deployments" : "models"} · one per line</span>
                  <textarea rows="3" value={draft().models} onInput={event => setDraft({ ...draft(), models: event.currentTarget.value })} />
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
                <Show when={auth() !== "key"}>
                  <label><input type="checkbox" checked={draft().allow_insecure_http} onChange={event => setDraft({ ...draft(), allow_insecure_http: event.currentTarget.checked })} /> Allow non-loopback HTTP</label>
                </Show>
                <button class="primary" type="submit">Save profile</button>
                <span role="status" class="settings-note">{saved()}</span>
                <Show when={selectedProfile() && !selectedProfile().builtin}>
                  <button class="quiet" type="button" onClick={removeSelected}>Remove</button>
                </Show>
              </div>
            </form>
          </Show>
          <p class="settings-note">
            Saving configuration makes no provider/model request. Changing profile/model never imports old model context into the new endpoint.
          </p>

          </fieldset>
        </div>
        <div class="settings" role="tabpanel" id="panel-presentation" aria-labelledby="settings-presentation" hidden={section() !== "presentation"}>
          <p class="settings-note">
            Preview a theme here. Save presentation to keep your changes. Startup mode, autocomplete and padding apply to the terminal app.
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
              <span>Terminal startup mode</span>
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
            <label><input type="checkbox" checked={uiDraft().show_performance} onChange={event => patchUi({ show_performance: event.currentTarget.checked })} /> Tokens per second</label>
            <label><input type="checkbox" checked={uiDraft().show_ttft} onChange={event => patchUi({ show_ttft: event.currentTarget.checked })} /> Time to first token</label>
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
        </div>
        </Show>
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
  const emptyChat = () => !snapshot()?.turns?.length && !snapshot()?.context_blocks?.length && !snapshot()?.pending;
  const cancelTarget = createMemo(() => pendingCancelTarget(snapshot()), {
    equals: (a, b) => a?.run_id === b?.run_id && a?.expected_instance === b?.expected_instance,
  });
  const actorTarget = createMemo(() => pendingSteerTarget(snapshot()), {
    equals: (a, b) => a?.run_id === b?.run_id && a?.expected_instance === b?.expected_instance
      && a?.turn_id === b?.turn_id && a?.request_id === b?.request_id,
  });
  const questionCalls = createMemo(() => turnQuestionCalls(snapshot()?.pending?.tool_records));
  const waitingQuestion = createMemo(() => questionCalls().find(record => record.status === "running")?.call.id);
  const [paired, setPaired] = createSignal(false);
  const [contextWithheld, setContextWithheld] = createSignal(false);
  const [recovering, setRecovering] = createSignal(false);
  const [pairCode, setPairCode] = createSignal("");
  const [connection, setConnection] = createSignal("Connecting…");
  const [online, setOnline] = createSignal(false);
  const [error, setError] = createSignal("");
  const [prompt, setPromptValue] = createSignal("");
  const [draftFiles, setDraftFiles] = createSignal({ media: [], schema: null });
  const hasDraftFiles = () => draftFiles().media.length > 0 || Boolean(draftFiles().schema);
  const [draftOrigin, setDraftOrigin] = createSignal(null);
  const [parkedDrafts, setParkedDrafts] = createSignal(new Map());
  const draftKeys = createMemo(() => new Set(parkedDrafts().keys()));
  const [switching, setSwitching] = createSignal(false);
  const [draftPlace, setDraftPlace] = createSignal(null);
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
  const [rules, setRules] = createSignal(null);
  const [catalogStatus, setCatalogStatus] = createSignal("loading");
  const [automationMode, setAutomationMode] = createSignal("Rules");
  function showAutomations(mode = "Rules") {
    setAutomationMode(mode);
    showCenter("Automations");
  }
  const [teamInfo, setTeamInfo] = createSignal(null);
  const [delegationRecipients, setDelegationRecipients] = createSignal([]);
  const [collaborators, setCollaborators] = createSignal([]);
  const [collaboration, setCollaboration] = createSignal(null);
  const [sharedDraft, setSharedDraft] = createSignal(null);
  const [sharedPresence, setSharedPresence] = createSignal([]);
  const [collabPanel, setCollabPanel] = createSignal(false);
  const [publishChoice, setPublishChoice] = createSignal(false);
  const [nav, setNav] = createSignal("activity");
  const dockTitle = () => nav() === "files" ? "Files" : nav() === "git" ? "Git" : "Activity";
  const [explorerHidden, setExplorerHidden] = createSignal(false);
  const [recentLibrary, setRecentLibrary] = createSignal(false);
  const libraryTitle = () => recentLibrary() ? "Recents" : "Sessions";
  const [libraryClosed, setLibraryClosed] = createSignal(false);
  const [dockClosed, setDockClosed] = createSignal(false);
  const [mobileSection, setMobileSection] = createSignal("library");
  const [mobileListing, setMobileListing] = createSignal(null);
  const [mobileReview, setMobileReview] = createSignal("agent");
  const [mobileNav, setMobileNav] = createSignal(false);
  const narrow = window.matchMedia("(max-width: 820px)");
  const [compact, setCompact] = createSignal(narrow.matches);
  const drawer = () => compact() && mobileNav();
  const libraryFolded = () => compact() ? mobileSection() !== "library" : libraryClosed();
  const dockFolded = () => compact() ? mobileSection() !== "dock" : dockClosed();
  function showLibrary(recent) {
    setRecentLibrary(recent);
    setMobileSection("library");
    if (!compact()) setLibraryClosed(false);
  }
  function showDock() {
    setMobileSection("dock");
    if (!compact()) setDockClosed(false);
  }
  function toggleLibrary() {
    if (libraryFolded()) showLibrary(recentLibrary());
    else {
      showDock();
      if (!compact()) setLibraryClosed(true);
    }
  }
  function toggleDock() {
    if (dockFolded()) showDock();
    else {
      showLibrary(recentLibrary());
      if (!compact()) setDockClosed(true);
    }
  }
  function focusNavigator() {
    const section = mobileSection() === "library" ? ".session-library" : ".sidebar-activity";
    document.querySelector(section + ' .nav-tab[aria-pressed="true"]')?.focus();
  }
  function closeExplorer() {
    setMobileNav(false);
    onSettled(() => { document.querySelector(".open-explorer")?.focus(); });
  }
  function openExplorer() {
    setMobileNav(true);
    onSettled(() => { if (!returnDocument()) focusNavigator(); });
  }
  onSettled(() => {
    const resize = () => { setCompact(narrow.matches); setMobileNav(false); };
    narrow.addEventListener("change", resize);
    return () => narrow.removeEventListener("change", resize);
  });
  const [dockingDocument, setDockingDocument] = createSignal(null);
  const [dockingAgentView, setDockingAgentView] = createSignal(null);
  const [documentRelease, setDocumentRelease] = createSignal(null);
  const [surfaceRelease, setSurfaceRelease] = createSignal(null);
  const [agentRelease, setAgentRelease] = createSignal(null);
  const [handoffLink, setHandoffLink] = createSignal(null);
  const [delegatedDocumentLink, setDelegatedDocumentLink] = createSignal(null);
  const [agentHandoffLink, setAgentHandoffLink] = createSignal(null);
  const [pairedBrowserMode, setPairedBrowserMode] = createSignal(false);
  const [browserInvite, setBrowserInvite] = createSignal(null);
  const [settings, setSettings] = createSignal(false);
  const [deviceRevision, setDeviceRevision] = createSignal(0);
  const [presentationUi, setPresentationUi] = createSignal(normalizedUi({}));
  const [workspaceEnabled, setWorkspaceEnabled] = createSignal(false);
  const [tabs, setTabs] = createSignal([
    { id: "chat", kind: "chat", title: "Conversation" },
    { id: "activity", kind: "activity", title: "Activity" },
  ]);
  const [activeTab, setActiveTab] = createSignal("chat");
  // Keep IDs only. Closed or scrubbed views can never supply old titles.
  const [visits, setVisits] = createSignal([]);
  createEffect(activeTab, id => {
    setVisits(current => [id, ...current.filter(other => other !== id)].slice(0, 32));
  });
  const recentTabs = createMemo(() => visits().map(id => tabs().find(tab => tab.id === id)).filter(Boolean));
  const initialMode = (() => {
    try { return localStorage.getItem("aw.presentation.mode") === "minimal" ? "minimal" : "workspace"; }
    catch { return "workspace"; }
  })();
  const [appMode, setAppMode] = createSignal(initialMode);
  const sidebarMin = 240, sidebarMax = 440;
  const clampSidebar = width => Math.min(sidebarMax, Math.max(sidebarMin, width));
  const [sidebarWidth, setSidebarWidth] = createSignal((() => {
    try { return clampSidebar(Number(localStorage.getItem("aw.sidebar.width")) || 260); }
    catch { return 260; }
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
  let findChat;
  const openChatFind = () => findChat?.();
  let presencePending = null;
  let presenceLastSent = 0;
  let sessionCatalogRequest = 0;
  let deniedCatalogRefresh = null;
  const tabTargets = new Map();
  let listWindows;
  const tabElementId = id => "workspace-tab-" + encodeURIComponent(id);
  const [viewChange, setViewChange] = createSignal(null);
  const [viewSource, setViewSource] = createSignal(null);
  const [workspaceChange, setWorkspaceChange] = createSignal(null);
  const [workspaceSource, setWorkspaceSource] = createSignal(null);
  const [workspaceSourceMode, setWorkspaceSourceMode] = createSignal(null);
  const [workspaceTargets, setWorkspaceTargets] = createSignal([]);
  const remoteAgentTargets = createMemo(() => workspaceTargets().filter(target => target.agents));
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
  const containerTabId = containerId => "workspace-container-tab-" + containerId;
  const containerTabKind = kind => kind === "git" ? "git-container" : "files-container";
  const presentationControllers = new Map();
  const bindPresentation = (documentId, controller) => {
    if (controller) presentationControllers.set(documentId, controller);
    else presentationControllers.delete(documentId);
  };
  const workspaceReaderFor = (mode, targetId) => async (body, { signal } = {}) => {
    const lifetime = observationLifetime;
    try {
      if (body.request?.op?.startsWith("snapshot_")) {
        if (mode !== "ordinary" || targetId !== "local") throw new Error("Git snapshots require a local Workspace.");
        const { source_id, scope_id, request } = body;
        return await api("/api/workspace/git-snapshot", { source_id, scope_id, request }, 15000, { signal });
      }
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
    externalDocumentCount: () => tabs().filter(tab => !["file", "review", "snapshot"].includes(tab.kind)).length,
    onChange: event => untrack(() => {
      if (event.type === "clear") presentationControllers.clear();
      if (event.type === "clear" || (event.type === "source-clear" && workspaceSource())) {
        documentDocking.reset();
        delegatedSurfaceDocking.reset();
      } else {
        documentDocking.revalidate();
        delegatedSurfaceDocking.revalidate();
      }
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
          if (tab.kind === "snapshot") return live.has(tab.id);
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
        const documentTabs = documents.filter(document => (document.kind === "snapshot" || document.delegated || broken.has(document.id)) && !present.has(document.id))
          .map(document => ({ id: document.id, kind: document.kind, title: document.kind === "snapshot" ? "Snapshot" : document.kind === "file" ? "File" : "Diff" }));
        const next = [...kept, ...containerTabs, ...documentTabs];
        return next.sort((a, b) => tabOrder(a) - tabOrder(b));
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
  // Sidebar and contained explorers share one projection per active filter.
  // Only Changed requests Git and current versions, never All files or Touched.
  const fileOwner = createMemo(() => {
    const local = workspaceLocalSource(), owner = snapshot();
    if (!(owner?.saved || owner?.pending || owner?.turns.length) || owner.saved?.imported
      || !local?.file_activity || workspaceSourceMode() !== "ordinary" || activeWorkspaceTarget() !== "local"
      || local.source_id !== workspaceSource()?.source_id) return null;
    return {
      instance: owner.instance, expected_revision: owner.revision, source_id: local.source_id,
      scope_id: local.view_root.id, session_id: owner.saved?.session_id, branch_id: owner.saved?.branch_id,
    };
  }, { equals: sameEntries });
  function fileScope(view) {
    return Boolean(fileOwner()) && view?.kind === "files" && !view.blocked && !view.unavailable && view.scope_id === fileOwner().scope_id;
  }
  function createFileActivity(filter) {
    return fileProjection("/api/workspace/files", () => {
      if (!workspaceContainers().some(view => fileScope(view) && view.navigator.filter === filter
        && (activeTab() === containerTabId(view.id)
          || (!dockFolded() && nav() === "files" && selectedContainers().files === view.id)))) return null;
      return { ...fileOwner(), changes: filter === "changed" };
    });
  }
  function fileProjection(endpoint, requestFor, denied) {
    const [reply, setReply] = createSignal(null);
    const [refresh, setRefresh] = createSignal(0);
    const key = createMemo(requestFor, { equals: sameEntries });
    const ticket = createMemo(() => {
      const request = key();
      if (!request) return null;
      const pending = snapshot()?.pending;
      return { request, run: pending?.run_id, tools: pending?.tool_records?.map(record => record.status).join(), refresh: refresh() };
    }, { equals: sameEntries });
    createEffect(ticket, target => {
      setReply(null);
      if (!target) return;
      const controller = new AbortController();
      const current = () => !controller.signal.aborted && ticket() === target;
      const timer = setTimeout(async () => {
        try {
          const data = await api(endpoint, target.request, 15000, { signal: controller.signal });
          if (current()) setReply({ target, data });
        } catch (error) {
          if (!current()) return;
          if (error.status === 401) expireBrowserAccess();
          else {
            setReply({ target, data: { error: "File activity unavailable. Refresh to retry." } });
            if (error.status === 403) denied?.();
          }
        }
      }, 80);
      return () => { clearTimeout(timer); controller.abort(); };
    });
    return {
      read: () => ticket() && reply()?.target === ticket() ? reply().data : null,
      refresh: () => setRefresh(value => value + 1),
    };
  }
  const fileActivity = { changed: createFileActivity("changed"), touched: createFileActivity("touched") };

  createEffect(() => draftTarget(), (target, previous) => {
    if (!previous || sameDraftTarget(target, previous)) return;
    for (const view of workspaceViews.listContainers()) {
      if (view.kind === "files" && view.navigator.filter !== "all" && !view.unavailable) {
        workspaceViews.patchNavigator(view.id, { filter: "all", query: "", collapsed: [] });
      }
    }
  });
  const gitSnapshotIds = createMemo(() => {
    workspaceChange();
    return workspaceViews.listDocuments().filter(doc => doc.kind === "snapshot").map(doc => doc.id);
  });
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
    const git = workspaceViews.getContainer(selectedContainers().git);
    if (!git) return null;
    const documentId = containedDocuments()[git.id];
    const document = documentId ? workspaceViews.getDocument(documentId) : null;
    return document?.kind === "review" ? document : null;
  });
  const workspaceAccess = () => workspaceEnabled() && ["ordinary", "remote"].includes(workspaceSourceMode()) && workspaceSource();
  const terminalsEnabled = () => Boolean(workspaceAccess() && workspaceLocalSource()?.terminals);
  const canReview = () => Boolean(workspaceAccess()?.git_read && snapshot());
  createEffect(workspaceAccess, ordinary => {
    if (!ordinary) return;
    for (const kind of ["files", "git"]) {
      if (!(kind === "files" ? ordinary.files : ordinary.git_read)) continue;
      if (workspaceViews.listContainers().some(container => container.kind === kind)) continue;
      try { ensureWorkspaceContainer(kind); }
      catch (error) { setError(error.message); }
    }
  });
  function followerSnapshot() {
    return workspaceViews.listContainers().map(({ id, kind, navigator: { mode, view } }) => ({ id, kind, mode, view }));
  }
  function installWorkspaceSource(capabilities, mode, targetId, followers = followerSnapshot(), descriptor = null) {
    // Controller notifications may mount navigator effects immediately. Publish
    // the source, its reader route and follower replacement as one transition;
    // no navigator may dispatch a new source through the previous target.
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
    try {
      if (!target) throw new Error("Remote Workspace target is unavailable.");
      if (target.expires_at <= Date.now() * 1000) throw new Error("Remote Workspace target grant expired; reconnect the owner.");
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
  function workspacePin() {
    const mode = workspaceSourceMode(), target = activeWorkspaceTarget(), source = workspaceSource();
    if (!source || !mode || (mode === "remote" && !target)) throw new Error("Workspace target unavailable.");
    return {
      reader: workspaceReaderFor(mode, target),
      authorityKey: `workspace-pin:${mode}:${target || "delegated"}:${source.source_id}`,
    };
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
  async function dockApi(...args) {
    const lifetime = observationLifetime;
    try { return await api(...args); }
    catch (error) {
      if (lifetime === observationLifetime && error?.status === 401) expireBrowserAccess();
      throw error;
    }
  }
  const delegatedSurfaceDocking = createDelegatedSurfaceDocking({
    api: dockApi, views: workspaceViews, onRecovery: setSurfaceRelease,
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
    await receiveHandoff(delegatedSurfaceDocking, ticket);
  }
  const documentDocking = createDocumentDocking({
    api: dockApi, views: workspaceViews, onRecovery: setDocumentRelease,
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
    await receiveHandoff(documentDocking, ticket);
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
      agentDocking.revalidate();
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
    api: dockApi, agentViews, onRecovery: setAgentRelease,
    isRendered: id => activeTab() === id && Boolean(document.querySelector(
      `.pinned-agent-panel[data-agent-view-id="${id}"]:not([hidden]) .pinned-agent-transcript`)),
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
    await receiveHandoff(agentDocking, ticket);
  }
  async function receiveHandoff(dock, ticket) {
    const lifetime = observationLifetime;
    try {
      if (dock !== agentDocking) await preloadCodeSurfaces();
      if (lifetime === observationLifetime) await dock.receive(ticket);
    } catch (error) {
      if (lifetime === observationLifetime) setError(error.message);
    }
  }
  const releaseMessage = {
    unknown: "Handoff release unknown. Check its status before closing this tab.",
    pending: "Handoff pending at last check. Release is not confirmed.",
    released: "The owner recorded release. This tab stayed open. The receiver may no longer be connected.",
    unavailable: "Handoff status unavailable. The release outcome is unknown.",
  };
  const releaseNotice = createMemo(() => [
    { result: documentRelease(), dock: documentDocking },
    { result: surfaceRelease(), dock: delegatedSurfaceDocking },
    { result: agentRelease(), dock: agentDocking },
  ].find(({ result }) => result?.documentId === activeTab()));
  async function sendHandoff(dock, id, ...args) {
    const lifetime = observationLifetime;
    setError("");
    try { await dock.send(id, ...args); }
    catch (error) {
      if (lifetime === observationLifetime && !error.releaseUnknown) setError(error.message);
    }
  }
  // Find, scrolling and selection don't change tab identities or labels.
  const snapshotViews = createMemo(() => { viewChange(); return agentViews.list(); }, {
    equals: (a, b) => a.length === b.length && a.every((view, i) => view.id === b[i].id && view.snapshot === b[i].snapshot),
  });
  const pinnedIds = createMemo(() => snapshotViews().map(view => view.id), { equals: sameEntries });
  const pinnedView = id => { viewChange(); return agentViews.get(id); };
  const agentDescriptor = id => remoteAgentTargets().find(target => target.id === id && target.expires_at > Date.now() * 1000);
  const missingAgentGrant = id => remoteAgentTargets().some(target => target.id === id && target.expires_at <= Date.now() * 1000)
    ? "Remote Agent grant expired. Obtain a new grant." : "Remote Agent target is no longer admitted.";
  const executeRemoteAgent = (id, command, options) => workspaceReaderFor("remote", id)(command, options);
  // Independent selectors, same protected reader and invalidation boundary.
  function createAgentCatalog() {
    const [selected, setSelected] = createSignal("");
    const [listing, setListing] = createSignal(null);
    const [pending, setPending] = createSignal(false);
    const [error, setError] = createSignal("");
    let request = null;
    let deadline = 0;
    function clear() {
      request?.abort();
      request = null;
      setSelected("");
      setListing(null);
      setPending(false);
      setError("");
    }
    function expire() {
      const id = selected();
      if (id && !agentDescriptor(id)) {
        clear();
        setError(missingAgentGrant(id));
      } else if (request && performance.now() >= deadline) {
        request.abort(); request = null;
        setPending(false);
        setError("Remote Agent discovery timed out. Refresh explicitly.");
      } else if (listing() && (listing().expiresAt <= Date.now() || performance.now() >= deadline)) {
        setListing(null);
        setError("Remote Agent discovery expired; refresh to revalidate access.");
      }
    }
    async function load(id) {
      clear();
      if (!id) return false;
      const descriptor = agentDescriptor(id);
      if (!descriptor) { setError(missingAgentGrant(id)); return false; }
      const lifetime = observationLifetime;
      const control = new AbortController();
      deadline = performance.now() + AGENT_VIEW_LIMITS.expiryMs;
      request = control;
      setSelected(id);
      setPending(true);
      try {
        const page = await discoverRemoteAgents(descriptor, (target_id, { signal }) =>
          api("/api/workspace/target/capabilities", { target_id }, 15000, { signal }), executeRemoteAgent,
          { signal: control.signal });
        expire();
        if (lifetime !== observationLifetime || request !== control || !agentDescriptor(id)) return false;
        setListing(page);
        return true;
      } catch (error) {
        if (lifetime !== observationLifetime || request !== control) return false;
        if (error.status === 401) expireBrowserAccess();
        else setError(error.message || "Remote Agent discovery unavailable.");
        return false;
      } finally {
        if (request === control) {
          request = null;
          setPending(false);
        }
      }
    }
    function invalidate(route, error) {
      const listed = listing()?.route;
      if (selected() === route.target_id && ((error.status === 403 && request) ||
        (listed?.source_id === route.source_id && (listed.scope_id === route.scope_id || error.code === "source_changed")))) {
        request?.abort();
        request = null;
        setPending(false);
        setListing(null);
        setError("Remote Agent listing no longer verified. Refresh discovery explicitly.");
      }
    }
    return { selected, listing, pending, error, setError, clear, expire, load, invalidate };
  }
  const explorerAgents = createAgentCatalog();
  const centerAgents = createAgentCatalog();
  const clearRemoteAgentCatalog = () => { explorerAgents.clear(); centerAgents.clear(); };
  const expireRemoteAgentCatalog = () => { explorerAgents.expire(); centerAgents.expire(); };
  createEffect(remoteAgentTargets, expireRemoteAgentCatalog);
  const remoteInspectionIds = createMemo(() => pinnedIds().filter(id => {
    const view = pinnedView(id);
    return view?.remote && !view.blocked;
  }), { equals: sameEntries });
  function remoteInspected(item, catalog = explorerAgents) {
    if (!remoteInspectionIds().length) return false;
    const listing = catalog.listing();
    const descriptor = agentDescriptor(catalog.selected());
    return Boolean(listing && descriptor
      && agentViews.findInspection(remoteAgentResource(listing, item), listing.route, descriptor.expires_at));
  }
  function openRemoteAgent(item, catalog = explorerAgents) {
    try {
      const listing = catalog.listing();
      const descriptor = agentDescriptor(catalog.selected());
      if (!listing || !descriptor) throw new Error("Remote Agent selection expired; refresh explicitly.");
      const lifetime = observationLifetime;
      const binding = remoteAgentReader(listing, descriptor, item, executeRemoteAgent, {
        admitted: () => lifetime === observationLifetime && agentDescriptor(descriptor.id)?.expires_at === descriptor.expires_at,
      });
      const route = binding.route;
      const checked = reader => async (...args) => {
        try { return await reader(...args); }
        catch (error) {
          // Only the catalog from this exact read source becomes stale.
          if (lifetime !== observationLifetime || args[1]?.signal?.aborted) throw error;
          if (reader === binding.readPrompts && !["source_changed", "scope_denied", "identity_changed"].includes(error.code)) throw error;
          explorerAgents.invalidate(route, error);
          centerAgents.invalidate(route, error);
          throw error;
        }
      };
      const origin = catalog === centerAgents && draftTarget();
      return showInspection(binding.target, origin ? { from: "machine", origin } : null, {
        ...binding, read: checked(binding.read), readPrompts: checked(binding.readPrompts),
      });
    } catch (error) { catalog.setError(error.message); if (catalog === centerAgents) setError(error.message); return false; }
  }
  function clearAgentViews(reason, keepCatalogRequest = false) {
    agentDocking.reset();
    if (!keepCatalogRequest && sessionCatalogRequest < Number.MAX_SAFE_INTEGER) sessionCatalogRequest += 1;
    finishReturn();
    agentViews.clear(reason);
    dashboards.clear();
    setParkedDrafts(new Map());
    clearRemoteAgentCatalog();
    setViewSource(null);
    setWatch(new Set());
    setRules(null);
    setCatalogStatus("unavailable");
    setSessions([]);
  }
  function expireBrowserAccess() {
    closeBrowserViews(false);
  }
  function closeBrowserViews(withheld) {
    setSettings(false);
    setContextWithheld(withheld);
    setVisits([]);
    setRecovering(false);
    setSnapshot(null);
    if (sharedActive()) {
      detachSharedDraft({ keepText: false });
      setPrompt("");
    }
    steering.reset();
    followup.reset();
    setQueueRun(null);
    sideQuestion.clear();
    toolApproval.clear();
    if (!withheld) setDraftFiles({ media: [], schema: null });
    setAcknowledging(false);
    observationLifetime = {};
    originalPrompt = null;
    promptLookup = null;
    setPromptReceipt(null);
    setPosting(false);
    setSwitching(false);
    const expiredSource = source;
    source = null;
    expiredSource?.close();
    clearAgentViews(withheld ? "Read access changed." : "Browser access expired.");
    clearWorkspaceViews();
    setBrowserInvite(null);
    setHandoffLink(null);
    setDelegatedDocumentLink(null);
    setAgentHandoffLink(null);
    setDelegationRecipients([]);
    if (!withheld) setPairedBrowserMode(false);
    clearTimeout(browserInviteExpiry);
    setCenterPage(null);
    setDashboard(null);
    setPaired(false);
    setOnline(false);
    setConnection("Not paired");
    setError("");
  }
  // A denied transcript supplies no usable revision. Only an explicit reset
  // may use the owner's body-free recovery metadata.
  async function recoverContext(startNew) {
    if (recovering() || !contextWithheld()) return;
    if (startNew && !confirm("Start a new private Agent without this history? Unresolved effects remain recorded.")) return;
    const lifetime = observationLifetime;
    setRecovering(true);
    setError("");
    try {
      if (startNew) {
        const state = await api("/api/context/recovery");
        if (lifetime !== observationLifetime) return;
        if (state.busy !== false || !Number.isSafeInteger(state.revision)) throw new Error("Wait for the owner to become idle.");
        await api("/api/reset", { expected_revision: state.revision });
        if (lifetime !== observationLifetime) return;
      }
      await refresh();
    } catch (error) {
      if (lifetime !== observationLifetime) return;
      if (error.status === 401) expireBrowserAccess();
      else setError(error.message + " Check access before starting another Agent.");
    } finally {
      if (lifetime === observationLifetime) setRecovering(false);
    }
  }
  const remoteLabel = id => workspaceTargets().find(target => target.id === id)?.label || "Remote";
  function agentMachine(view) {
    if (!view?.snapshot) return "";
    if (!view.remote) return view.delegated ? "Delegated" : "Local";
    const label = agentDescriptor(view.remoteTargetId)?.label;
    return label ? "Remote · " + label : "Remote";
  }
  const documentMachine = doc => doc.delegated ? "Delegated" : doc.remoteTargetId ? remoteLabel(doc.remoteTargetId) : "Local";
  const standaloneDocuments = createMemo(() => [...workspaceStandaloneDocumentIds(), ...gitSnapshotIds()].map(workspaceDocument).filter(Boolean));
  const documentTitles = createMemo(() => documentLabels(standaloneDocuments(), documentMachine));
  const inspections = createMemo(() => inspectionLabels(snapshotViews(), agentMachine, viewSource(), sessions()));
  const tabInspection = tab => tab.kind === "agent-view" ? inspections().get(tab.id) : null;
  function RecentTabs(props) {
    return <div class="tree-list recent-tabs" onKeyDown={navigateRows}>
      <For each={props.short ? recentTabs().slice(0, 3) : recentTabs()}>{tab =>
        <button class="nav-row" aria-current={String(activeTab() === tab.id)}
          title={tabDescription(tab)} onClick={() => activateWorkspaceTab(tab.id)}>
          <Icon name={tabIcon(tab)} size={14} />
          <span class="nav-row-name">{tabTitle(tab)}</span>
          <Show when={tabInspection(tab)?.hint}><small>{tabInspection(tab)?.hint}</small></Show>
        </button>
      }</For>
    </div>;
  }

  function tabOrder(tab) {
    switch (tab.kind) {
      case "chat": return 0;
      case "files-container": return 1;
      case "git-container": return 2;
      case "activity": return 3;
      default: return 4;
    }
  }
  function tabIcon(tab) {
    switch (tab.kind) {
      case "chat": case "agent-view": return "chat";
      case "review": case "git-container": return "git";
      case "files-container": return "folder";
      case "snapshot": return "branch";
      case "terminals": return "command";
      case "activity": return "pulse";
      default: return "file";
    }
  }
  function tabTitle(tab) {
    if (tab.kind === "file" || tab.kind === "review" || tab.kind === "snapshot") {
      return documentTitles().get(tab.id) || tab.title;
    }
    if (tab.containerId) {
      const peers = tabs().filter(peer => peer.kind === tab.kind);
      if (peers.length > 1) return tab.title + " " + (peers.findIndex(peer => peer.id === tab.id) + 1);
    }
    return tabInspection(tab)?.title || tab.title;
  }
  function tabDescription(tab) {
    if (tab.kind === "chat" && snapshot()?.saved?.title) return "Conversation · " + snapshot().saved.title;
    const detail = tabInspection(tab)?.detail;
    if (detail) return tabTitle(tab) + " · " + detail;
    if (tab.kind === "snapshot") {
      const data = workspaceDocument(tab.id)?.data;
      return data ? [data.reference, data.commit, data.root, "Read only"].join(" · ") : tab.title;
    }
    if (tab.kind !== "file" && tab.kind !== "review") return tabTitle(tab);
    const document = workspaceDocument(tab.id);
    if (!document?.data) return tabTitle(tab);
    const owner = workspaceContainer(document.containerId);
    const peers = workspaceContainers().filter(container => container.kind === owner?.kind);
    const position = peers.findIndex(container => container.id === document.containerId) + 1;
    const machine = documentMachine(document);
    return [tabTitle(tab), machine, document.data.root || owner?.label, document.data.path, document.data.basis,
      owner ? `${owner.kind === "files" ? "Files" : "Git"} view ${position}` : ""].filter(Boolean).join(" · ");
  }
  const [dashboardView, setDashboard] = createSignal(null);
  const dashboard = () => dashboardView()?.tab === activeTab() && appMode() === "workspace";
  const reviewSelected = () => dashboardView()?.preset === "code-review" && canReview();
  const codeReview = () => dashboard() && reviewSelected();
  const terminalTab = () => tabs().some(tab => tab.id === "terminals");
  createEffect(canReview, allowed => {
    if (!allowed && dashboardView()?.preset === "code-review") setDashboard(null);
  });
  createEffect(terminalsEnabled, allowed => {
    if (!allowed && terminalTab()) closeTab("terminals");
  });
  const [centerPage, setCenterPage] = createSignal(null);
  createEffect(centerPage, page => { if (page !== "Sessions") centerAgents.clear(); });
  const [sessionReturn, setSessionReturn] = createSignal(null);
  const finishReturn = () => setSessionReturn(null);
  const [watch, setWatch] = createSignal(new Set());
  const [machineTime, setMachineTime] = createSignal(Date.now() * 1000);
  function showCenter(page = "Sessions") {
    setMachineTime(Date.now() * 1000);
    setCenterPage(page);
  }
  function pulseAgentViews() {
    if (centerPage()) setMachineTime(Date.now() * 1000);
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
  createEffect(() => snapshot()?.instance, (instance, previous) => {
    if (previous && instance !== previous) {
      promptLookup = null;
      setPromptReceipt(null);
      originalPrompt = null;
      clearAgentViews("Owner changed; reopen the read-only view.");
      clearWorkspaceSource();
    }
  });


  const choices = createMemo(() => accountChoices(snapshot()));
  const agentState = () => activityState(snapshot(), account());
  const surface = createMemo(() =>
    tabs().find(tab => tab.id === activeTab()) || tabs()[0] || { id: "chat", kind: "chat", title: "Agent" }
  );
  function activeGitItem(containerId) {
    const target = revealTarget(activeTab());
    return target?.view.id === containerId ? target.selected : null;
  }
  const activeFilePath = containerId => {
    const active = workspaceDocument(activeTab());
    if (active?.containerId === containerId && active.kind === "file" && active.data) return active.data.path;
    const documentId = containedDocuments()[containerId];
    const document = documentId ? workspaceDocument(documentId) : null;
    return document?.kind === "file" && document.data ? document.data.path : null;
  };
  // A late title or folder can move the selected tab after activation.
  function revealActiveTab() {
    tabTargets.get(activeTab())?.parentElement?.scrollIntoView({ block: "nearest", inline: "nearest" });
  }
  const tabSizes = new ResizeObserver(revealActiveTab);
  function watchTabSize(element) {
    tabSizes.observe(element);
    onCleanup(() => tabSizes.unobserve(element));
  }
  createEffect(activeTab, () => queueMicrotask(revealActiveTab));
  const currentSession = createMemo(() => {
    const id = snapshot()?.saved?.session_id;
    return id ? sessions().find(session => session.id === id) || null : null;
  });
  const agentTabTitle = createMemo(() => {
    const value = snapshot()?.saved?.title?.trim();
    return value ? `Agent: ${value}` : "Agent";
  });

  const teamSharing = createMemo(() => Boolean(teamInfo()?.peer_sharing && snapshot()?.saved));
  const sharedActive = createMemo(() => Boolean(sharedDraft() && sharedClient?.active?.()));
  const privateBranch = createMemo(() => {
    const session = currentSession(), value = snapshot(), saved = value?.saved, source = viewSource();
    if (!paired() || !session || session.shared || sharedActive() || !saved ||
        !source?.store_id || source.source_epoch !== value.instance) return null;
    const branch = session.branches.find(item => item.id === saved.branch_id);
    return branch ? branchKey(source, session, branch) : null;
  });
  const family = createMemo(() => privateBranch() ? sessionFamily(sessions(), untrack(snapshot).saved) : []);
  const relatives = createMemo(() => family().filter(row => row.relation === "Parent" || row.relation === "Child"));
  const dashboardBranch = createMemo(() =>
    snapshot()?.identity?.actor && !snapshot().saved?.imported ? privateBranch() : null);
  // Summary settlement advances the web revision, not the branch revision.
  const summaryScope = createMemo(() => {
    const value = snapshot(), saved = value?.saved;
    if (!dashboardBranch() || !Number.isSafeInteger(saved?.branch_revision) ||
        !value.turns.length || sessionBusy(value) || value.needs_reconciliation) return null;
    return JSON.stringify([dashboardBranch(), value.identity.actor, saved.head, saved.branch_revision]);
  });
  const dashboards = createDashboardViews(dashboardBranch, summaryScope);
  createEffect(() => snapshot()?.identity?.actor, (actor, previous) => {
    if (previous && previous !== actor) {
      dashboards.clear();
      setParkedDrafts(new Map());
    }
  });
  const firstMessage = () => snapshot() && !snapshot().saved && emptyChat() && !snapshot().context_checkpoint
    && !sessionBusy(snapshot()) && !snapshot().needs_reconciliation && !sharedActive();
  const draftFolder = createMemo(() => {
    const place = draftPlace(), local = workspaceLocalSource();
    return place && firstMessage() && place.instance === snapshot().instance && place.scope === local?.draft_scope
      && place.scope === local.view_root?.id ? local.view_root.label : null;
  });
  // Never drop a precondition from an unsent message on owner or view changes.
  const stalePlace = () => draftPlace() && !draftFolder();
  createEffect(() => stalePlace() && !prompt().trim() && !hasDraftFiles(), empty => {
    if (empty) setDraftPlace(null);
  });
  const draftRetargetRequired = createMemo(() => Boolean(snapshot()) && !sharedActive()
    && (draftTargetChanged(draftOrigin(), snapshot(), prompt(), hasDraftFiles())
      || Boolean(stalePlace() && (prompt().trim() || hasDraftFiles()))));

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

  const parkedHere = () => parkedDrafts().get(privateBranch());
  function restoreComposer(draft, value) {
    const origin = draftTarget(value);
    setDraftPlace(null);
    setDraftFiles(draft?.files || { media: [], schema: null });
    setDraftOrigin(draft ? origin : null);
    setPromptValue(draft?.text || "");
    if (draft) onSettled(() => {
      if (draftOrigin() !== origin || !sameDraftTarget(origin, draftTarget()) || prompt() !== draft.text) return;
      if (draft.selection) composerTextarea?.setSelectionRange(...draft.selection);
      if (composerTextarea) composerTextarea.scrollTop = draft.scroll;
    });
  }

  // Another client may have activated a branch which already has a draft
  // here. Never displace the foreground text or merge the two implicitly.
  function resolveParkedDraft(discard) {
    const draft = parkedHere(), key = privateBranch();
    if (!draft || filesLocked()) return;
    if (discard) {
      if (!confirm("Discard the stored draft for this branch in this tab?")) return;
    } else if (prompt() || hasDraftFiles() || draftPlace()) return;
    const next = new Map(parkedDrafts());
    next.delete(key);
    setParkedDrafts(next);
    if (!discard) {
      restoreComposer(draft, snapshot());
      focusPaletteSurface("chat");
    }
  }

  function useDraftHere() {
    const current = snapshot();
    if (!current || sharedActive() || switching() || parkedHere() || (!prompt().trim() && !hasDraftFiles())) return;
    setDraftPlace(null);
    setDraftOrigin(draftTarget(current));
    setError("");
    composerTextarea?.focus();
  }

  createEffect(() => [choices(), account()], ([all, current]) => {
    if (!all.length) {
      setAccount(null);
      return;
    }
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
    setCatalogStatus(status => status === "ready" || status === "refreshing" ? "refreshing" : "loading");
    try {
      const catalog = await api("/api/sessions");
      if (lifetime !== observationLifetime || ticket !== sessionCatalogRequest || catalog.source_epoch !== snapshot()?.instance) return;
      const nextSource = typeof catalog.store_id === "string" && catalog.store_id
        ? { store_id: catalog.store_id, source_epoch: catalog.source_epoch } : null;
      const currentSource = viewSource();
      if (currentSource && (currentSource.store_id !== nextSource?.store_id || currentSource.source_epoch !== nextSource?.source_epoch)) {
        clearAgentViews("Store changed; reopen the read-only view.", true);
      }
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
      if (lifetime !== observationLifetime || ticket !== sessionCatalogRequest || catalog.source_epoch !== snapshot()?.instance) return;
      dashboards.retain(nextSource, own);
      setViewSource(nextSource);
      setRules(nextSource && Array.isArray(catalog.rules) ? catalog.rules : null);
      setCatalogStatus("ready");
      const seen = new Set();
      const watched = watch(), drafts = parkedDrafts();
      if (watched.size || drafts.size) {
        const retained = new Set(), keptDrafts = new Map();
        for (const session of own) {
          for (const branch of session.branches) {
            const key = branchKey(nextSource, session, branch);
            if (watched.has(key)) retained.add(key);
            if (drafts.has(key)) keptDrafts.set(key, drafts.get(key));
          }
        }
        if (retained.size !== watched.size) setWatch(retained);
        if (keptDrafts.size !== drafts.size) setParkedDrafts(keptDrafts);
      }
      setSessions([...own, ...shared].filter(session => {
        if (seen.has(session.id)) return false;
        seen.add(session.id);
        return true;
      }));
    } catch (error) {
      if (lifetime !== observationLifetime) return;
      if (ticket === sessionCatalogRequest) {
        setCatalogStatus("unavailable");
        setRules(null);
      }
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
      const localCapabilities = local?.enabled ? Object.freeze({ ...local.capabilities, draft_scope: local.draft_scope, file_activity: local.file_activity, git_snapshots: local.git_snapshots }) : null;
      setWorkspaceTargets(targets);
      workspaceViews.revalidateTargets(targets);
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
      if (!canNavigate(nav())) setNav("activity");
    } catch (error) {
      if (lifetime !== observationLifetime || discovery !== workspaceDiscoveryLifetime || owner !== snapshot()?.instance) return;
      if (error.status === 401) expireBrowserAccess();
      else if (error.status === 403) clearWorkspaceSource();
      else setError(error.message || "Workspace source unavailable.");
      if (!canNavigate(nav())) setNav("activity");
    }
  }

  const presenceClientId = "web-" + randomUUID();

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
    if (!teamSharing() || sharedActive() || switching() || draftRetargetRequired()) return;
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
        onSettled(() => { if (current()) void sideQuestion.inspect(); });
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
    listen("context_revoked", () => closeBrowserViews(true));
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
      void openSession(saved.session_id, saved.branch_id, shared, {
        preserveDraft: false,
        quiet: true,
      });
    });
    if (trustedBrowser) {
      const refreshDevices = () => setDeviceRevision(n => n + 1);
      listen("devices_changed", refreshDevices);
      listen("open", refreshDevices);
    }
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
      // Only temporary pairing allows sibling invitations instead of owner Settings.
      if (!trustedBrowser && error?.status === 403) setPairedBrowserMode(true);
    }
  }

  async function refresh(reconnect = true) {
    let lifetime = observationLifetime;
    try {
      const next = await api("/api/session");
      if (lifetime !== observationLifetime) return;
      setSnapshot(current => acceptSnapshot(current, next));
      setContextWithheld(false);
      setPaired(true);
      setError("");
      setConnection("Connected");
      setOnline(true);
      await detectTeam(lifetime);
      if (lifetime !== observationLifetime) return;
      if (reconnect || awaitingPromptReceipt() || promptReceipt()?.receipt?.state === "accepted") void inspectPromptReceipt();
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
            setPairedBrowserMode(false);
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
        if (e.status === 403) closeBrowserViews(true);
        setError(e.message);
      }
    }
  }

  onSettled(() => {
    const pulse = setInterval(pulseAgentViews, 500);
    const wake = () => pulseAgentViews();
    const presentationKey = event => {
      if (event.defaultPrevented || event.isComposing || event.altKey || event.ctrlKey || event.metaKey || event.shiftKey) return;
      if (event.key === "Escape" && drawer() && !document.querySelector('dialog[open]')) {
        event.preventDefault();
        if (returnDocument()) backToDocument();
        else closeExplorer();
        return;
      }
      if (document.querySelector('[aria-modal="true"], dialog[open]')) return;
      if (event.key === "Escape" && event.target.closest?.(".agent-dashboard, .dashboard-presets, .review-switch")) {
        event.preventDefault();
        closeDashboard();
        return;
      }
      if (event.key === "Escape" && (returnToActivity(event.target) || returnToPreviewRow(event.target))) {
        event.preventDefault();
        return;
      }
      if (event.key === "Escape" && surface().results && window.getSelection()?.isCollapsed
        && !event.target.closest("input, textarea, select, [contenteditable=true], .agent-view-find")
        && (event.target === tabTargets.get(activeTab()) || event.target.closest(".pinned-agent-panel:not([hidden])"))
        && backToResults(activeTab())) {
        event.preventDefault();
        return;
      }
      if (event.key !== "F2") return;
      event.preventDefault();
      togglePresentationMode();
    };
    document.addEventListener("visibilitychange", wake);
    window.addEventListener("focus", wake);
    window.addEventListener("keydown", presentationKey);
    const retireDockOnPageHide = () => {
      documentDocking.retire();
      delegatedSurfaceDocking.reset();
      agentDocking.reset();
    };
    window.addEventListener("pagehide", retireDockOnPageHide);
    void loadPresentation();
    finishBoot();
    void refresh().then(() => {
      void receivePendingDocumentDock();
      void receivePendingSurfaceDock();
      void receivePendingAgentDock();
    });
    return () => {
      window.removeEventListener("pagehide", retireDockOnPageHide);
      window.removeEventListener("keydown", presentationKey);
      clearInterval(pulse);
      document.removeEventListener("visibilitychange", wake);
      window.removeEventListener("focus", wake);
    };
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
      const payload = { code: pairCode().trim() };
      if (trustedBrowser) {
        const form = new FormData(event.currentTarget);
        payload.trust = form.has("trust");
        payload.name = form.get("name")?.trim() || undefined;
      }
      await api("/api/pair", payload);
      setPairedBrowserMode(!trustedBrowser);
      setPairCode("");
      if (trustedBrowser) await loadPresentation();
      await refresh();
      await receivePendingDocumentDock();
      await receivePendingSurfaceDock();
      await receivePendingAgentDock();
    } catch (e) {
      setError(e.message);
    }
  }

  const canNavigate = kind => kind === "sessions" || kind === "activity"
    || Boolean(workspaceEnabled() && (kind === "files" ? workspaceSource()?.files : workspaceSource()?.git_read));
  createEffect(() => canNavigate(nav()), available => { if (!available) setNav("activity"); });
  function showNav(kind) {
    if (!canNavigate(kind)) return false;
    if (kind === "files" || kind === "git") {
      void preloadCodeSurfaces().catch(() => {});
      try { ensureWorkspaceContainer(kind); }
      catch (error) { setError(error.message); return false; }
    }
    setPresentationMode("workspace", false);
    setExplorerHidden(false);
    if (kind === "sessions") showLibrary(false);
    else { setNav(kind); showDock(); }
    if (compact() && !drawer()) openExplorer();
    return true;
  }

  // Pinned history is inspection only. A missing or expired view cannot
  // fall through to a same-numbered turn in the current writer.
  const activityView = () => surface().kind === "agent-view" ? activeTab() : null;
  const activitySnapshot = () => activityView() ? pinnedView(activityView())?.snapshot : snapshot();
  function activityMessages(role = "user") {
    const panel = activityView() ? ".pinned-agent-panel:not([hidden])" : ".current-agent-panel";
    return document.querySelectorAll(panel + " .message." + role);
  }
  function activityMessage(index, call) {
    if (!(index >= 0)) return null;
    if (!call) return activityMessages()[index];
    const tools = activityMessages("assistant")[index]?.querySelectorAll("[data-tool-call]");
    return [...(tools || [])].find(row => row.dataset.toolCall === call);
  }
  const [activityReturn, setActivityReturn] = createSignal(null);
  const activityScope = () => sessionTarget(snapshot());
  createEffect(() => [activeTab(), activityScope()], ([tab, scope]) => {
    if (tab !== "chat" || activityReturn()?.scope !== scope) setActivityReturn(null);
  });
  function showActivityNow() {
    activateWorkspaceTab("activity");
    onSettled(() => {
      if (activeTab() !== "activity") return;
      const list = document.querySelector(".activity-surface .activity-log");
      if (!list) return;
      list.scrollTop = 0;
      (list.querySelector(".activity-now button") || tabTargets.get("activity"))?.focus({ preventScroll: true });
    });
  }
  function jumpToTurn(turn, call = null) {
    const view = activityView();
    const point = activeTab() === "activity" && turn ? activityPoint(snapshot(), turn, call) : null;
    const original = turn && !point ? activitySnapshot()?.turns.indexOf(turn) : -1;
    if (turn && !point && !(original >= 0)) return;
    setActivityReturn(point);
    if (view) setMobileNav(false);
    else showChat();
    onSettled(() => {
      if (activeTab() !== (view || "chat")) return;
      if (!turn && !view) {
        const request = document.querySelector(snapshot()?.pending?.approval
          ? ".current-agent-panel .tool-approval" : ".current-agent-panel .turn-question textarea:enabled");
        (request || composerTextarea)?.focus();
        return;
      }
      if (point ? activityReturn() !== point : activitySnapshot()?.turns[original] !== turn) return;
      const row = activityMessage(point ? activityPosition(snapshot(), point)?.index : original, call);
      if (!row) {
        document.querySelector(".activity-back")?.focus();
        return;
      }
      row.focus({ preventScroll: true });
      row.scrollIntoView({ block: "start" });
    });
  }

  function returnToActivity(origin) {
    const point = activityReturn();
    const view = activityView();
    let index;
    if (point) {
      if (point.scope !== activityScope() || activeTab() !== "chat") return false;
      // Settlement removes the focused pending message from the transcript.
      const retired = point.run && snapshot()?.pending?.run_id !== point.run;
      if (origin && !origin.matches(".activity-back") && !(retired && origin === document.body)) {
        const position = activityPosition(snapshot(), point);
        if (!activityMessage(position?.index, point.call)?.contains(origin)) return false;
      }
      activateWorkspaceTab("activity");
    } else {
      if (!origin?.matches(".message.user") || nav() !== "activity") return false;
      index = Array.from(activityMessages()).indexOf(origin);
      if (!activitySnapshot()?.turns[index]) return false;
      showNav("activity");
    }
    onSettled(() => {
      if (activityView() !== view || (point && (activeTab() !== "activity" || point.scope !== activityScope()))) return;
      const position = point ? activityPosition(snapshot(), point) : { index };
      const root = document.querySelector(point ? ".activity-surface" : ".sidebar");
      const prompt = position && root?.querySelector(position.live ? ".activity-now .activity-item"
        : '.activity-item[data-activity-index="' + position.index + '"]');
      if (!prompt && !point) return;
      const link = prompt && point?.call
        ? [...prompt.parentElement.querySelectorAll("[data-activity-call]")].find(item => item.dataset.activityCall === point.call)
        : prompt;
      // Never substitute another run when the original leaves this view.
      if (!link) setError(current => current || "The original item is no longer visible in this Activity view.");
      const target = link || prompt || root?.querySelector('.activity-log .segmented [aria-pressed="true"]') || tabTargets.get("activity");
      target?.focus({ preventScroll: true });
      target?.scrollIntoView({ block: "nearest" });
    });
    return true;
  }

  function openBrowser(kind) {
    if (!canNavigate(kind)) return false;
    try {
      const id = ensureWorkspaceContainer(kind);
      activateWorkspaceTab(containerTabId(id));
      showListing(id);
      return true;
    } catch (error) { setError(error.message); return false; }
  }

  const listingPane = () => document.querySelector(".workspace-container-host:not([hidden]) .contained-navigator-pane");
  function showListing(id, selected) {
    setMobileListing(id);
    if (!compact() && maximizedPanes()[id] === "preview") toggleContainerMax(id, "preview");
    onSettled(() => {
      if (activeTab() !== containerTabId(id)) return;
      const pane = listingPane();
      const row = selected ? navigatorRow(pane, selected) : pane?.querySelector(".nav-row.active");
      (row || pane?.querySelector("input, button:not([hidden])"))?.focus();
    });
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

  function setPresentationMode(mode, restoreTab = true) {
    const next = mode === "minimal" ? "minimal" : "workspace";
    if (next === appMode()) return;
    if (next === "minimal") {
      workspaceReturnTab = activeTab();
      setImmersiveDocumentId(null);
      setActiveTab("chat");
      setMobileNav(false);
    } else if (restoreTab && tabs().some(tab => tab.id === workspaceReturnTab)) {
      setActiveTab(workspaceReturnTab);
    }
    setAppMode(next);
    try { localStorage.setItem("aw.presentation.mode", next); } catch {}
    // Only a mode toggle restores the previous focus. Explicit navigation
    // already knows its destination (panel, document or navigator).
    if (restoreTab) queueMicrotask(() => next === "minimal" ? composerTextarea?.focus({ preventScroll: true }) : tabTargets.get(activeTab())?.focus({ preventScroll: true }));
  }

  function togglePresentationMode() {
    setPresentationMode(appMode() === "minimal" ? "workspace" : "minimal");
  }

  createEffect(() => [immersiveDocumentId(), activeTab()], ([documentId, active]) => {
    if (documentId && active !== documentId) setImmersiveDocumentId(null);
  });

  const [returnPoint, setReturnPoint] = createSignal(null);
  const focusedDocument = createMemo(() => {
    const tab = tabs().find(tab => tab.id === activeTab());
    if (codeReview()) return reviewDocument()?.id;
    return tab?.containerId ? containedDocuments()[tab.containerId] : tab?.id;
  });
  function revealTarget(id) {
    workspaceChange();
    return workspaceViews.revealTarget(id);
  }
  const returnDocument = createMemo(() => {
    const point = returnPoint();
    if (!point || point.tab !== activeTab() || point.id !== focusedDocument()) return null;
    const target = revealTarget(point.id);
    if (target?.view.id !== point.view || target.view.generation !== point.generation
      || nav() !== target.view.kind || selectedContainers()[nav()] !== point.view) return null;
    return point;
  });
  createEffect(returnDocument, point => { if (!point) setReturnPoint(null); });

  function navigatorRow(root, selected) {
    return root && [...root.querySelectorAll("[data-item]")].find(button => button.dataset.item === selected);
  }

  function focusRow(view, selected) {
    onSettled(() => {
      if (nav() !== view.kind || selectedContainers()[view.kind] !== view.id) return;
      const row = navigatorRow(document.querySelector(".sidebar-activity .scoped-navigator:not([hidden])"), selected);
      row?.focus({ preventScroll: true });
      row?.scrollIntoView({ block: "nearest" });
    });
  }

  // Escape returns within this tab. Reveal is the separate route into the dock.
  function returnToPreviewRow(origin) {
    const id = surface().containerId;
    if (!id || origin.closest('input, textarea, select, [contenteditable="true"], .sidebar, .contained-navigator-pane')
      || !window.getSelection()?.isCollapsed) return false;
    const target = revealTarget(focusedDocument());
    if (!target || target.view.id !== id || (compact() && mobileListing() === id)) return false;
    if (!compact() && !navigatorRow(listingPane(), target.selected)) return false;
    showListing(id, target.selected);
    return true;
  }

  async function revealDocument(id) {
    const tab = activeTab();
    const origin = document.activeElement;
    const current = () => activeTab() === tab && focusedDocument() === id && document.activeElement === origin;
    try {
      const shown = await workspaceViews.revealDocument(id, current);
      if (!current()) return false;
      const target = shown && revealTarget(id);
      if (!target) {
        setError("This document no longer has a matching row in its original view.");
        return false;
      }
      const { view, selected } = target;
      setReturnPoint({ id, tab, view: view.id, generation: view.generation, immersive: immersiveDocumentId() === id });
      setImmersiveDocumentId(null);
      setSelectedContainers(value => ({ ...value, [view.kind]: view.id }));
      showNav(view.kind);
      focusRow(view, selected);
      return true;
    } catch (error) { if (current()) setError(error.message); return false; }
  }

  function backToDocument() {
    const point = returnDocument();
    if (!point || !workspaceViews.getDocument(point.id)?.data) return false;
    setReturnPoint(null);
    setMobileNav(false);
    if (point.immersive) setImmersiveDocumentId(point.id);
    onSettled(() => {
      const panel = document.querySelector(".workspace-document-panel > :not([hidden]):has(.reveal-document)");
      (panel?.querySelector(".cm-content") || panel?.querySelector(".reveal-document") || tabTargets.get(point.tab))
        ?.focus({ preventScroll: true });
    });
    return true;
  }

  function showChat() {
    setMobileReview("agent");
    setReviewMaximizedPane(null);
    setActiveTab("chat");
    setMobileNav(false);
    return true;
  }

  const startView = () => ["files-container", "git-container", "file", "review"].includes(surface().kind)
    && firstMessage() && !posting() && !awaitingPromptReceipt() && !draftRetargetRequired();
  const startFolder = createMemo(() => {
    if (!startView() || workspaceSourceMode() !== "ordinary" || activeWorkspaceTarget() !== "local") return null;
    const local = workspaceLocalSource();
    workspaceChange();
    return workspaceViews.canStartHere(local, surface().containerId, focusedDocument()) ? local.view_root.label : null;
  });
  function startHere() {
    if (!startFolder()) return false;
    setDraftPlace({ scope: workspaceLocalSource().draft_scope, instance: snapshot().instance, tab: activeTab() });
    showChat();
    focusPaletteSurface("chat");
    return true;
  }
  const draftReturn = createMemo(() => tabs().find(tab => tab.id === draftPlace()?.tab));
  function returnToBrowse() {
    const tab = draftReturn();
    if (!tab) return;
    activateWorkspaceTab(tab.id);
    focusPaletteSurface("tab");
  }

  function showDashboard(id = activityView(), preset = "overview") {
    if (preset === "code-review" && (id || !canReview())) return false;
    setPresentationMode("workspace", false);
    if (id) setMobileNav(false);
    else showChat();
    setDashboard({ tab: id || "chat", preset });
    onSettled(() => document.querySelector('.dashboard-presets [aria-pressed="true"], .agent-dashboard header button')?.focus());
  }
  const showCodeReview = () => showDashboard(null, "code-review");
  function showTerminals() {
    if (!terminalsEnabled()) return false;
    setPresentationMode("workspace", false);
    if (terminalTab()) return activateWorkspaceTab("terminals");
    setMobileNav(false);
    upsertTab({ id: "terminals", kind: "terminals", title: "Terminals", returnTab: activeTab() });
  }
  function closeDashboard() {
    setDashboard(null);
    onSettled(() => document.querySelector(".dashboard-toggle")?.focus());
  }
  function revealReport(turn) {
    if (!dashboard()) return;
    const index = activitySnapshot()?.turns.indexOf(turn);
    if (!(index >= 0)) return;
    const reply = activityMessages("assistant")[index];
    reply?.focus({ preventScroll: true });
    reply?.scrollIntoView({ block: "start" });
  }
  function focusPaletteSurface(target) {
    onSettled(() => {
      if (target === "chat") {
        const selection = textSelection(composerTextarea);
        composerTextarea?.focus();
        if (selection) composerTextarea.setSelectionRange(...selection);
      } else if (target === "tab") tabTargets.get(activeTab())?.focus();
      else if (target === "settings") document.querySelector('.modal[role="dialog"] button')?.focus();
      else if (target === "nav") focusNavigator();
    });
  }

  function activateWorkspaceTab(id) {
    const tab = tabs().find(item => item.id === id);
    if (!tab) return false;
    if (id !== "chat") setPresentationMode("workspace", false);
    if (tab?.containerId && (tab.kind === "files-container" || tab.kind === "git-container")) {
      const kind = tab.kind === "files-container" ? "files" : "git";
      setSelectedContainers(current => ({ ...current, [kind]: tab.containerId }));
    }
    setActiveTab(id);
    setMobileNav(false);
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
    try {
      if (!document.delegated && !document.pinned) {
        const { reader, authorityKey } = workspacePin();
        id = workspaceViews.pinDocument(id, reader, authorityKey);
      }
      showStandaloneDocument(id, document.kind);
      return true;
    } catch (error) { setError(error.message); return false; }
  }

  // A repeated open focuses the original tab without replacing its return point.
  function showStandaloneDocument(id, kind) {
    setPresentationMode("workspace", false);
    setMobileNav(false);
    if (tabs().some(tab => tab.id === id)) setActiveTab(id);
    else {
      setBrokenOutDocuments(current => new Set(current).add(id));
      upsertTab({ id, kind, title: kind === "file" ? "File" : "Diff", returnTab: activeTab() });
    }
    onSettled(() => { if (activeTab() === id) tabTargets.get(id)?.focus(); });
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
    if (id === "chat" || id === "activity") return;
    const current = tabs();
    const tab = current.find(item => item.id === id);
    if (tab?.kind === "files-container" || tab?.kind === "git-container") return;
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
      const origin = next.find(item => item.id === tab?.returnTab);
      const fallback = containedOwner ? containerTabId(containedOwner) : next[Math.min(index, next.length - 1)]?.id;
      activateWorkspaceTab(origin?.id || fallback || "chat");
      onSettled(() => { tabTargets.get(activeTab())?.focus(); });
    }
  }

  function startSidebarResize(event) {
    if (window.matchMedia("(max-width: 820px)").matches) return;
    resizingSidebar = true;
    event.currentTarget.setPointerCapture?.(event.pointerId);
    document.body.classList.add("resizing-sidebar");
  }

  function moveSidebarResize(event) {
    if (!resizingSidebar) return;
    setSidebarWidth(clampSidebar(event.clientX));
  }

  function persistSidebar(width) {
    try { localStorage.setItem("aw.sidebar.width", String(width)); } catch {}
  }

  function resizeSidebarKey(event) {
    if (event.altKey || event.ctrlKey || event.metaKey || event.isComposing) return;
    let width = sidebarWidth();
    switch (event.key) {
      case "ArrowLeft": width -= 10; break;
      case "ArrowRight": width += 10; break;
      case "Home": width = sidebarMin; break;
      case "End": width = sidebarMax; break;
      default: return;
    }
    event.preventDefault();
    width = clampSidebar(width);
    setSidebarWidth(width);
    persistSidebar(width);
  }

  function stopSidebarResize(event) {
    if (!resizingSidebar) return;
    resizingSidebar = false;
    event.currentTarget.releasePointerCapture?.(event.pointerId);
    document.body.classList.remove("resizing-sidebar");
    persistSidebar(sidebarWidth());
  }

  function openSession(sessionId, branch, shared = false, options = {}) {
    return changeConversation({ session_id: sessionId, branch }, shared, options);
  }

  function newChat() {
    return changeConversation(null, false, {});
  }

  async function changeConversation(destination, shared, options) {
    const current = snapshot();
    if (!current || switching()) return false;
    if (destination && current.saved?.session_id === destination.session_id && current.saved.branch_id === destination.branch) {
      return showChat();
    }
    if (!destination && !current.saved && emptyChat()) {
      showChat();
      focusPaletteSurface("chat");
      return true;
    }
    if (sessionBusy(current) || posting() || awaitingPromptReceipt() || steering.busy() || followup.busy()) {
      if (!options.quiet) setError("Wait for the turn or check the outstanding request before switching Agents.");
      return false;
    }
    const lifetime = observationLifetime;
    const original = prompt(), origin = draftOrigin(), files = draftFiles(), place = draftPlace();
    const target = draftTarget(current);
    const drafts = parkedDrafts();
    const outgoing = original || hasDraftFiles() ? {
      text: original, files, selection: textSelection(composerTextarea), scroll: composerTextarea?.scrollTop || 0,
    } : null;
    const from = !options.quiet && !place && !draftRetargetRequired() ? privateBranch() : null;
    const session = destination && !shared && sessions().find(row => row.id === destination.session_id && !row.shared);
    const branch = session && session.branches.find(row => row.id === destination.branch);
    const to = !options.quiet && branch ? branchKey(viewSource(), session, branch) : null;
    try {
      const exchange = exchangeDrafts(drafts, from, to, outgoing);
      const consent = !options.quiet && !from && outgoing;
      if (consent && !confirm(destination
        ? "Move this draft to the selected branch? Nothing will be sent."
        : "Start a new chat? Your unsent draft will be cleared.")) return false;

      setSwitching(true);
      setError("");
      if (destination && sharedActive()) await leaveSharedDraft(options.preserveDraft !== false);
      if (lifetime !== observationLifetime) return false;
      const path = !destination ? "/api/reset" : shared ? "/api/team/session/open-shared" : "/api/session/open";
      const next = await api(path, { expected_revision: current.revision, ...destination });
      if (lifetime !== observationLifetime) return false;

      // SSE may install this selection before the POST returns. A later
      // selection, changed draft or revoked catalog must win over this reply.
      const before = draftTarget();
      if (before?.instance !== current.instance || next.instance !== current.instance) return false;
      const installed = setSnapshot(value => acceptSnapshot(value, next));
      const exact = sameDraftTarget(draftTarget(next), draftTarget(installed))
        && (sameDraftTarget(target, before) || sameDraftTarget(draftTarget(next), before))
        && (destination ? next.saved?.session_id === destination.session_id && next.saved.branch_id === destination.branch
          : !sameDraftTarget(target, draftTarget(next)) || !current.saved);
      if (!exact) {
        setError("The active Agent changed during selection. Your draft was not moved.");
        return false;
      }
      if (drafts === parkedDrafts() && !sharedActive() && prompt() === original && draftFiles() === files
          && draftPlace() === place && sameDraftTarget(origin, draftOrigin())) {
        if (from || exchange.incoming) {
          setParkedDrafts(exchange.drafts);
          restoreComposer(exchange.incoming, installed);
        } else if (consent) {
          if (destination) {
            setDraftPlace(null);
            setDraftOrigin(draftTarget(installed));
          } else restoreComposer(null, installed);
        }
      }
      showChat();
      await Promise.allSettled([loadSessions(), loadCollaboration()]);
      return true;
    } catch (e) {
      if (lifetime !== observationLifetime) return false;
      if (destination && e.status === 400 && !current.saved && !current.model) {
        setError("Select a model before resuming a session. Read-only views do not require a model.");
      } else if (destination && e.status === 403 && !shared) {
        setError("This owner cannot resume that branch in the current context. Try a read-only view.");
      } else setError(e.message);
      return false;
    } finally {
      if (lifetime === observationLifetime) setSwitching(false);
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
    if (originalPrompt && !sharedActive() && prompt() === originalPrompt.draftText
        && draftOrigin() === originalPrompt.origin && draftFiles() === originalPrompt.files) {
      setDraftFiles({ media: [], schema: null });
      setDraftPlace(null);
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
        if (ticket.refresh) onSettled(() => {
          if (lifetime === observationLifetime && id === promptId() && promptReceipt()?.receipt?.state === "accepted") void inspectPromptReceipt();
        });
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
      if (original.documentId && focusedDocument() === original.documentId) showChat();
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
        if (original.documentId && [403, 409].includes(error.status)) {
          void workspaceViews.refreshDocument(original.documentId);
        }
        setError(error.message);
      } else {
        // Keep receipt lookup, never retain a file excerpt for blind replay.
        if (original.documentId) original.body = { request_id: original.body.request_id };
        setPromptReceipt({ message: "Checking whether the owner accepted the prompt…" });
      }
    } finally {
      if (lifetime === observationLifetime) {
        setPosting(false);
        onSettled(() => {
          if (lifetime === observationLifetime && promptId() === original.body.request_id
            && (awaitingPromptReceipt() || (promptReceipt()?.receipt && original.body.output_schema))) void inspectPromptReceipt();
        });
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
    && originalPrompt && !originalPrompt.documentId && canUseFiles(originalPrompt.files) && canRetryPrompt(snapshot(), originalPrompt);

  const [fileReview, setFileReview] = createSignal(null);
  function questionBlocked() {
    const current = snapshot();
    if (!current || !paired() || !online() || sharedActive() || currentSession()?.shared || current.saved?.imported
        || teamSharing() || current.tool_host !== "local") {
      return "File questions need a connected private owner conversation.";
    }
    if (posting() || awaitingPromptReceipt() || sessionBusy(current) || current.needs_reconciliation || draftRetargetRequired()) {
      return "Finish or inspect the current turn and review the draft destination first.";
    }
    if (hasDraftFiles()) return "Send or remove the existing attachments and answer schema before asking about code.";
    return "";
  }

  function askFile(id, readSelection) {
    try {
      const doc = workspaceDocument(id);
      const local = workspaceLocalSource();
      const selection = readSelection();
      const source = reviewFileSource(doc, local, selection);
      const blocked = questionBlocked();
      if (blocked) throw new Error(blocked);
      const current = snapshot(), recipient = account();
      if (!recipient) {
        setSettings(true);
        return;
      }
      setError("");
      setFileReview({ id, source, recipient, readSelection, selection, data: doc.data,
        target: draftTarget(current), revision: current.revision, draft: prompt(), folder: local.view_root.label,
        destination: current.saved ? current.saved.title + " · " + current.saved.branch_name
          : emptyChat() ? "New conversation" : "Current conversation" });
    } catch (error) { setError(error.message); }
  }

  function sameFileReview(review) {
    const doc = workspaceDocument(review.id), local = workspaceLocalSource();
    return !questionBlocked() && focusedDocument() === review.id && doc?.data === review.data
      && !doc.pending && !doc.unavailable && !doc.blocked
      && local?.source_id === review.source.file.source_id && local.view_root.id === review.source.file.scope_id
      && sameDraftTarget(review.target, draftTarget()) && snapshot().revision === review.revision
      && account() === review.recipient && prompt() === review.draft;
  }
  function cancelFileReview(review) {
    if (fileReview() === review) setFileReview(null);
  }
  createEffect(() => {
    const review = fileReview();
    return review && !sameFileReview(review) ? review : null;
  }, review => {
    if (review) {
      cancelFileReview(review);
      if (paired()) setError("The file, draft or recipient changed. Review again before sending.");
    }
  });
  function sendFileQuestion(review, question, message) {
    if (fileReview() !== review) return;
    const selection = review.readSelection();
    cancelFileReview(review);
    if (!sameFileReview(review) || !selection || selection.from !== review.selection.from || selection.to !== review.selection.to) {
      setError("The selection or destination changed. Review again before sending.");
      return;
    }
    void send(null, { message, question, file: review.source.file, id: review.id });
  }

  async function send(event, reviewed = null) {
    event?.preventDefault();
    const current = snapshot();
    if (!current || switching() || draftRetargetRequired()) return;
    const original = reviewed?.question ?? prompt();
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
    const message = reviewed?.message ?? original;
    if (!canSend(current, posting(), message, files.media.length) || !canUseFiles(files)) return;
    if (!sharedActive()) {
      if (!current.identity && !account()) {
        if (pairedBrowserMode()) setError("Ask the owner to configure an account and model. Draft retained.");
        else setSettings(true);
        return;
      }
      const lifetime = observationLifetime;
      const origin = reviewed ? draftTarget(current) : draftOrigin();
      try {
        const body = submission(current, message, randomUUID(), account(), files.media.length);
        if (reviewed) {
          // Keep only the question in the draft. Acknowledge this exact edit
          // even when the dialog and an empty composer update in one batch.
          setPrompt(original, origin);
          body.reviewed_file = reviewed.file;
        }
        if (draftPlace()) body.expected_draft_scope = draftPlace().scope;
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
        originalPrompt = { body, draftText: original, documentId: reviewed?.id, instance: current.instance, identity: current.identity, origin, files };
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

  const sendDisabled = () => switching() || awaitingPromptReceipt() || draftRetargetRequired()
    || !canUseFiles(draftFiles()) || !canSend(snapshot(), posting(), prompt(), draftFiles().media.length);

  const reviewPane = () => {
    const pane = compact() ? mobileReview() : reviewMaximizedPane();
    return pane === "terminal" && !terminalsEnabled() ? (compact() ? "agent" : null) : pane;
  };
  const chatVisible = () => activeTab() === "chat" && (!codeReview() || !reviewPane() || reviewPane() === "agent");
  const privateComposer = () => chatVisible() && !sharedActive() && !currentSession()?.shared;
  const canDraftReport = () => privateComposer() && !filesLocked()
    && !sessionBusy(snapshot()) && !prompt() && !hasDraftFiles() && !draftRetargetRequired();
  function recallPrompt(text) {
    if (!canDraftReport() || parkedHere() || draftPlace() || !text) return false;
    setPrompt(text, draftTarget());
    focusPaletteSurface("chat");
    return true;
  }
  function draftReport() {
    recallPrompt(dashboards.current()?.prompt || progressRequest.trim());
  }
  const attachmentsEnabled = () => Boolean(snapshot()?.prompt_attachments) && privateComposer() && !sessionBusy(snapshot());
  const schemaEnabled = () => Boolean(snapshot()?.structured_answers) && privateComposer() && !sessionBusy(snapshot());
  const canUseFiles = files => (!files.media.length || attachmentsEnabled()) && (!files.schema || schemaEnabled());
  const filesLocked = () => switching() || posting() || awaitingPromptReceipt();
  function selectSchema(file) {
    if (filesLocked() || (file && !schemaEnabled())) return;
    if (file && (!file.size || file.size > 64 * 1024)) {
      setError("Choose a nonempty JSON Schema file of at most 64 KiB.");
      return;
    }
    if (file && !draftOrigin()) setDraftOrigin(draftTarget());
    setDraftFiles(current => ({ ...current, schema: file }));
    if (!file && !draftFiles().media.length && !prompt().trim()) setDraftOrigin(null);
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
    const next = setDraftFiles(current => ({ ...current, media: current.media.filter((_, position) => position !== index) }));
    if (!next.media.length && !next.schema && !prompt().trim()) setDraftOrigin(null);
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
    snapshot,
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
  // The queue can unmount before Run next gets a reply.
  const [queueRun, setQueueRun] = createSignal(null);
  const canInspect = () => idleComposer() && online() && !switching() && !teamInfo()
    && !acknowledging() && !followup.busy();
  const inspection = () => canInspect() && followupInspectionTarget(snapshot(), followup.receipt());
  const questionInspection = () => canInspect() && !inspection() && stoppedQuestionInspectionTarget(snapshot());

  async function acknowledgeEffects(question = false) {
    const project = question ? stoppedQuestionInspectionTarget : followupInspectionTarget;
    const target = question ? questionInspection() : inspection();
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
          || !online() || switching() || teamInfo() || followup.busy()
          || !sameView(project(fresh, receipt))
          || !sameView(project(snapshot(), receipt))) return;
      if (!confirm("Have you inspected all interrupted effects and any imported history in this Session? Confirm to record your inspection for the entire Session.")) return;
      const next = await api("/api/acknowledge", {...target, confirmed_inspected: true});
      const current = snapshot();
      if (lifetime !== observationLifetime || current?.instance !== target.expected_instance
          || current.saved?.session_id !== target.session_id || current.saved?.branch_id !== target.branch_id) return;
      setSnapshot(value => acceptSnapshot(value, next));
      if (receipt) await followup.inspect();
    } catch (error) {
      if (lifetime !== observationLifetime) return;
      if (error.status === 401) expireBrowserAccess();
      else setError(error.message);
    } finally {
      if (lifetime === observationLifetime) setAcknowledging(false);
    }
  }

  const inputDisabled = action => sideCommand(prompt()) !== null || (action === steering && Boolean(waitingQuestion())) || hasDraftFiles() || filesLocked() || steering.busy() || followup.busy() || draftRetargetRequired()
    || !canSteerText(prompt()) || !action.canStart();
  function sendTurnInput(action, target) {
    if (!inputDisabled(action)) void action.send(target, {text: prompt(), origin: draftOrigin()});
  }
  createEffect(() => [snapshot()?.pending?.run_id, snapshot()?.busy, snapshot()?.turns.at(-1)?.id],
    ([run, busy, last], previous) => {
      if (!previous) return;
      if (previous[0] != null && run !== previous[0]) void steering.inspect();
      if (run !== previous[0] || (previous[1] && !busy) || last !== previous[2]) void followup.inspect();
    });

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

  function backToResults(id) {
    const tab = surface();
    const view = pinnedView(id);
    if (id !== tab.id || !tab.results || !view || view.delegated || centerPage()) return false;
    if (view.remote) {
      if (tab.results.from !== "machine") return false;
      if (!sameDraftTarget(tab.results.origin, draftTarget())) {
        setError("The original conversation changed. Choose its branch explicitly.");
        return true;
      }
      showChat();
      focusPaletteSurface("chat");
      return true;
    }
    const point = { ...tab.results, target: view.target };
    if (point.from === "activity" || point.from === "dashboard") {
      if (point.origin !== privateBranch()) {
        setError("The original Agent changed. Return to its branch to inspect that family.");
        return true;
      }
      setSessionReturn(point);
      if (point.from === "activity") activateWorkspaceTab("activity");
      else showDashboard(null);
      return true;
    }
    setSessionReturn(point);
    if (tab.results.from === "center") {
      if (tab.results.mode === "History") showAutomations("History");
      else showCenter();
    }
    else {
      showNav("sessions");
    }
    return true;
  }

  function inspectionTarget(source, session, branch) {
    return { ...source, session_id: session.id, branch_id: branch.id };
  }

  function branchInspection(session, branch) {
    const source = viewSource();
    return source && !session.shared && pinnedIds().length
      ? agentViews.findInspection(inspectionTarget(source, session, branch)) : null;
  }
  function inspected(session, branch) {
    return Boolean(branchInspection(session, branch));
  }
  const familyActivity = {
    origin: privateBranch, rows: family, status: catalogStatus, refresh: () => loadSessions(),
    pin: row => { viewChange(); return branchInspection(row.session, row.branch); },
    inspect: inspectRelative,
    restore: () => sessionReturn()?.from === "activity" ? sessionReturn() : null,
    restored: finishReturn,
  };
  function inspectRelative(row, point) {
    if (privateBranch() && family().includes(row)) {
      openReadonly(row.session, row.branch, { ...point, origin: privateBranch() });
    }
  }

  function showInspection(target, results, remote = null) {
    // Recheck on click, before charging either tab limit. Preserve the panel
    // and its Find/scroll state, but return to the latest invoking results.
    const existing = agentViews.findInspection(target, remote?.route, remote?.grantExpiry);
    if (!existing) workspaceViews.assertCanOpenDocument();
    const id = existing?.id ?? (remote ? agentViews.openRemote(remote) : agentViews.open(target));
    setPresentationMode("workspace", false);
    upsertTab({ id, kind: "agent-view", title: remote ? "Remote Agent view" : "Read-only view", results });
    setMobileNav(false);
    if (results?.from !== "center") focusPaletteSurface("tab");
    if (!existing?.pending && !existing?.snapshot) void agentViews.refresh(id);
    return true;
  }

  function openReadonly(session, branch, results) {
    const source = viewSource();
    if (!source || session.shared || !branch.id) return false;
    try {
      return showInspection(inspectionTarget(source, session, branch), results);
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

  // The dock and palette open independent tabs. Only the full navigators
  // replace a preview, and only while their original inventory is current.
  const openStandalone = (id, item) => openWorkspaceItem(id, item, true);
  const previewItem = (id, item) => openWorkspaceItem(id, item, false);
  const fileInspector = {
    snapshot,
    target: doc => isOwnerFile(doc, workspaceLocalSource()) ? fileOwner() : null,
    history: (request, denied) => fileProjection("/api/workspace/file-history", request, denied),
    refresh: id => workspaceViews.refreshDocument(id),
    jump(event) {
      const origin = observedCall(snapshot(), event);
      if (origin) jumpToTurn(origin.turn, origin.call.id);
    },
    gitView: workspaceContainer,
    async checkGit(doc) {
      if (!fileInspector.target(doc)) return null;
      const view = workspaceViews.listContainers().find(view => view.kind === "git" && !view.blocked
        && !view.unavailable && view.scope_id === doc.target.scope_id && view.navigator.mode === "changes");
      const id = view?.id || workspaceViews.openContainer("git");
      if (view?.pending || !await workspaceViews.loadNavigator(id, { op: "git_list", mode: "changes" })) return null;
      return id;
    },
    openGit(doc, view, item) {
      if (!fileInspector.target(doc) || !gitFileItems(view, doc).includes(item)) return;
      void openStandalone(view.id, { inventory_id: view.inventory.inventory_id, item_id: item.id });
    },
  };
  let lastDocumentOpen;
  const snapshotBrowser = () => workspaceSourceMode() === "ordinary" && activeWorkspaceTarget() === "local"
    && workspaceSource()?.git_snapshots && browseSnapshot;
  async function browseSnapshot(origin, choice) {
    const from = activeTab(), ticket = lastDocumentOpen = {};
    const generation = workspaceViews.getContainer(origin)?.generation;
    const current = () => ticket === lastDocumentOpen && activeTab() === from && snapshotBrowser()
      && generation === workspaceViews.getContainer(origin)?.generation;
    try {
      await preloadCodeSurfaces();
      if (!current()) return;
      const id = await workspaceViews.openSnapshot(origin, choice);
      if (!id || !current()) return;
      activateWorkspaceTab(id);
      onSettled(() => { if (activeTab() === id) tabTargets.get(id)?.focus(); });
    } catch (error) { if (current()) setError(error.message); }
  }
  async function openWorkspaceItem(containerId, item, standalone) {
    const view = workspaceViews.getContainer(containerId);
    if (!view) return false;
    const from = activeTab();
    const ticket = lastDocumentOpen = {};
    try {
      await preloadCodeSurfaces();
      const live = workspaceViews.getContainer(containerId);
      if (ticket !== lastDocumentOpen || activeTab() !== from || live?.generation !== view.generation ||
          (view.kind === "git" && live.inventory?.inventory_id !== item.inventory_id)) return false;
      const pin = standalone ? workspacePin() : null;
      const id = view.kind === "files"
        ? workspaceViews.openFile(containerId, item, pin)
        : workspaceViews.openReview(containerId, item, pin);
      if (standalone) {
        showStandaloneDocument(id, view.kind === "files" ? "file" : "review");
      } else {
        if (view.kind === "git") workspaceViews.patchNavigator(containerId, { selected: item.item_id });
        setContainedPreview(containerId, id);
        setMobileListing(null);
        if (compact()) onSettled(() => {
          if (activeTab() === from) document.querySelector(".workspace-container-host:not([hidden]) .preview-back")?.focus();
        });
      }
      return true;
    } catch (error) { setError(error.message); return false; }
  }

  const title = createMemo(() => snapshot()?.saved?.title || "New Agent");

  const workspaceTargetChoices = createMemo(() => {
    const choices = [];
    if (workspaceLocalSource()) choices.push({ id: "local", label: "Local" });
    for (const target of workspaceTargets()) if (target.files || target.git) choices.push({ id: target.id, label: target.label });
    return choices;
  });
  const workspaceRootLabel = createMemo(() => {
    if (workspaceSourceMode() === "remote" && workspaceContainers().some(view => view.unavailable)) return "Remote Workspace";
    const active = tabs().find(tab => tab.id === activeTab());
    const owner = codeReview() ? selectedContainers().git : active?.containerId;
    return workspaceContainer(owner)?.label || workspaceSource()?.view_root?.label;
  });
  const projectLabel = createMemo(() => basename(workspaceRootLabel() || "") || "workspace");
  const agentLocation = createMemo(() => [snapshot()?.tool_host || "Owner", currentSession()?.directory,
    snapshot()?.saved?.branch_name].filter(Boolean).join(" · "));
  const composerDestination = () => {
    const host = snapshot()?.tool_host;
    const recipient = snapshot()?.saved?.title || "aw";
    if (!snapshot()?.saved && (!host || host === "local")) return "Ask about your work…";
    return "Message " + recipient + (host && host !== "local" ? " · " + host : "") + "…";
  };
  const dirtyLabel = createMemo(() => workspaceSource()?.view_root?.dirty ? "Modified" : "");

  return (
    <Show
      when={paired()}
      fallback={
        <main class="pair-screen">
          <Show when={!contextWithheld()} fallback={
            <section class="pair-card">
              <h1>Conversation unavailable</h1>
              <p>Access to this history changed. Check access again or start a private Agent without this history.</p>
              <button type="button" class="primary" disabled={recovering()} onClick={() => recoverContext(false)}>Check access</button>
              <button type="button" class="quiet" disabled={recovering()} onClick={() => recoverContext(true)}>New private Agent</button>
              <Show when={error()}><p class="error" role="alert">{error()}</p></Show>
            </section>
          }>
            <form class="pair-card" onSubmit={pair}>
              <Mark />
              <h1>{trustedBrowser ? "Trust this browser?" : "Connect to aw"}</h1>
              <Show when={trustedBrowser} fallback={
                <p>Use the one-time code from your aw owner or an explicitly paired browser. The code selects the browser identity and its assigned access; it does not grant authority beyond that identity.</p>
              }>
                <p>Get a code from the host terminal or from Settings → Devices &amp; Access in a trusted browser. Anyone using this profile will have owner access to conversations, provider settings and enabled tools.</p>
              </Show>
              <label class="field">
                <span>Pairing code</span>
                <input type="password" value={pairCode()} onInput={event => setPairCode(event.currentTarget.value)} autocomplete="one-time-code" required />
              </label>
              <Show when={trustedBrowser}>
                <label class="field">
                  <span>Browser name (optional)</span>
                  <input name="name" autocomplete="off" maxlength="64" placeholder="e.g. Home laptop" />
                </label>
                <label class="trust-consent">
                  <input type="checkbox" name="trust" required />
                  Trust this private browser for 30 days
                </label>
              </Show>
              <button class="primary" type="submit">{trustedBrowser ? "Trust this browser" : "Connect"}</button>
              <Show when={error()}><div class="error" role="alert">{error()}</div></Show>
              <Show when={trustedBrowser}>
                <p class="trust-help">Lost access to every trusted browser? Restart aw web once with <code>--web-reset-trust</code> to revoke all browsers and get a new code.</p>
              </Show>
            </form>
          </Show>
        </main>
      }
    >
      <div class={"shell mode-" + appMode() + (immersiveDocumentId() && activeTab() === immersiveDocumentId() ? " immersive-document" : "")
        + (explorerHidden() && !compact() ? " explorer-hidden" : "")} style={{ "--sidebar-width": String(sidebarWidth()) + "px" }}>
        <header class="workspace-chrome" inert={drawer()}>
          <div class="workspace-breadcrumb">
            <button type="button" class="icon-button open-explorer" aria-label={compact() || explorerHidden() ? "Open Explorer" : "Hide Explorer"}
              aria-expanded={String(compact() ? drawer() : !explorerHidden())} title="Toggle Explorer"
              onClick={() => compact() ? openExplorer() : setExplorerHidden(!explorerHidden())}>
              <Icon name="sidebar" size={16} />
            </button>
            <strong class="wordmark">aw</strong><span class="breadcrumb-sep">/</span>
            <button type="button" class="quiet center-launcher" aria-label="Command Center" title={"Command Center · " + (workspaceRootLabel() || "Sessions and machines")}
              aria-haspopup="dialog" onClick={() => showCenter()}>
              <Icon name="board" size={15} /><span>Command Center</span><span class="breadcrumb-sep">/</span>
              <strong>{projectLabel()}</strong><Icon name="chevronDown" size={12} />
            </button>
            <Show when={snapshot()?.saved && ["chat", "activity"].includes(activeTab())}>
              <span class="breadcrumb-sep">/</span>
              <span class="session-crumb" title={title()}>{title()}</span>
              <Show when={snapshot().saved.branch_name}>{branch =>
                <span class="branch-mark" title={"Session branch: " + branch()}><Icon name="branch" size={12} />{branch()}</span>
              }</Show>
            </Show>
            <Show when={workspaceSourceMode() === "team-delegated"}><span class="branch-mark">Delegated</span></Show>
            <Show when={dirtyLabel()}><span class="project-dirty" title="Modified workspace">M</span></Show>
          </div>
          <div class="workspace-actions">
            <button type="button" class="quiet connection" onClick={() => showCenter("Machines")}
              aria-label="Machines" aria-description={connection()} aria-haspopup="dialog" title={"Machines · " + connection()}>
              <i class={"connection-dot " + (online() ? "online" : "")} />
              <span>{online() ? "Connected" : connection()}</span>
              <Icon name="chevronDown" size={12} />
            </button>
            <Show when={workspaceTargetChoices().length > 1 || workspaceTargets().some(target => target.files || target.git)}>
              <select class="workspace-target-switch" aria-label="Workspace target"
                value={activeWorkspaceTarget() || ""}
                onChange={event => {
                  const select = event.currentTarget;
                  const next = select.value;
                  select.value = activeWorkspaceTarget() || "";
                  void selectWorkspaceTarget(next);
                }}>
                <Show when={!activeWorkspaceTarget()}><option value="" disabled>Choose target</option></Show>
                <For each={workspaceTargetChoices()}>{target => <option value={target.id}>{target.label}</option>}</For>
              </select>
            </Show>
            <CommandBar
              registerWindows={open => { listWindows = open; }}
              findConversation={chatVisible() ? openChatFind : null}
              codeReview={canReview() && !activityView() ? showCodeReview : null}
              terminals={terminalsEnabled() ? showTerminals : null}
              workspaceEnabled={canNavigate("files")} gitEnabled={canNavigate("git")}
              automations={() => showAutomations()} history={() => showAutomations("History")}
              machines={() => showCenter("Machines")} center={() => showCenter()} dashboard={showDashboard} source={viewSource()} saved={snapshot()?.saved}
              revealKind={revealTarget(focusedDocument())?.view.kind} reveal={() => revealDocument(focusedDocument())}
              canReturn={Boolean(returnDocument())} back={backToDocument}
              sessions={sessions()}
              currentTab={activeTab()}
              tabs={tabs().map(tab => ({ id: tab.id, icon: tabIcon(tab), title: tabTitle(tab),
                path: tabDescription(tab), detail: tabInspection(tab)?.detail }))}
              agent={{ title: agentTabTitle() }}
              newChat={newChat}
              startFolder={startFolder()} startHere={startHere}
              chat={showChat}
              nav={showNav}
              settings={() => setSettings(true)}
              activateTab={activateWorkspaceTab}
              openSession={openSession}
              openFile={openStandalone}
              searchFiles={searchWorkspaceFiles}
              fileSearchContainer={() => ensureWorkspaceContainer("files")}
              workspaceToken={workspaceToken()} remote={workspaceSourceMode() === "remote"}
              focusSurface={focusPaletteSurface}
            />
            <button class="mode-switch" type="button" aria-label="Minimal" onClick={() => setPresentationMode("minimal")}
              title="Minimal mode · F2"><Icon name="focus" size={15} /><span>Minimal</span></button>
            <button class="icon-button chrome-settings" title="Settings" onClick={() => setSettings(true)} aria-label="Settings">
              <Icon name="settings" size={15} />
            </button>
          </div>
        </header>
        <aside class={"sidebar " + (drawer() ? "open" : "")} inert={compact() && !drawer()}
          role={drawer() ? "dialog" : undefined} aria-modal={drawer() ? "true" : undefined} aria-label="Explorer">
          <div class="explorer-stack">
            <section class="sidebar-section session-library" aria-label="Session library" data-folded={String(libraryFolded())}>
              <div class="explorer-header">
                <button type="button" class="section-toggle" aria-label={libraryTitle() + " library"} aria-expanded={String(!libraryFolded())}
                  onClick={() => toggleLibrary()}><Icon name={libraryFolded() ? "chevronRight" : "chevronDown"} size={12} />
                  {libraryTitle()}
                </button>
                <button class="mini-icon new-agent" type="button" aria-label="New Agent" title="New Agent"
                  disabled={sessionBusy(snapshot())} onClick={newChat}><Icon name="plus" size={15} /></button>
                <nav class="nav-tabs" aria-label="Library">
                  <button class="nav-tab" aria-label="Sessions" title="Sessions" aria-pressed={String(!recentLibrary())}
                    onClick={() => showLibrary(false)}><Icon name="dashboard" /></button>
                  <button class="nav-tab" aria-label="Recents" title="Recently visited tabs" aria-pressed={String(recentLibrary())}
                    onClick={() => showLibrary(true)}><Icon name="clock" /></button>
                </nav>
                <button class="icon-button mobile-nav" type="button" aria-label="Close Explorer" onClick={closeExplorer}>
                  <Icon name="close" size={18} />
                </button>
              </div>
              <div class="sidebar-body" hidden={libraryFolded()}>
                <Show when={recentLibrary()}><RecentTabs /></Show>
                <div class="scoped-navigator session-scope" hidden={recentLibrary()} onKeyDown={navigateRows}>
                  <Show when={remoteAgentTargets().length || explorerAgents.error()}>
                    <div class="navigator remote-sessions">
                      <div class="navigator-caption">Remote Agents · read only</div>
                      <div class="navigator-views">
                        <select aria-label="Remote Agent target" value={explorerAgents.selected()} onChange={event => void explorerAgents.load(event.currentTarget.value)}>
                          <option value="">Choose target</option>
                          <For each={remoteAgentTargets()}>{target => <option value={target.id}>{target.label}</option>}</For>
                        </select>
                        <button class="mini-icon" type="button" aria-label="Refresh remote Agents" disabled={!explorerAgents.selected() || explorerAgents.pending()}
                          onClick={() => void explorerAgents.load(explorerAgents.selected())}><Icon name="refresh" size={13}/></button>
                      </div>
                      <div class="tree-list">
                        <Show when={explorerAgents.pending() || explorerAgents.error()}>
                          <div class="navigator-empty" role="status">{explorerAgents.error() || "Checking authorized remote Agents…"}</div>
                        </Show>
                        <Show when={explorerAgents.listing() && !explorerAgents.listing().targets.length}>
                          <div class="navigator-empty">No authorized recent Agents.</div>
                        </Show>
                        <For each={explorerAgents.listing()?.targets || []}>{target => {
                          const open = createMemo(() => remoteInspected(target));
                          return <button class="nav-row" type="button" onClick={() => openRemoteAgent(target)}
                            aria-label={`${open() ? "Go to tab for" : "Open remote read-only view of"} ${target.title || "Untitled"} · ${target.branch_name}`}>
                            <Icon name="chat" size={13}/>
                            <span class="nav-row-main"><span class="nav-row-name">{target.title || "Untitled"}</span>
                              <span class="nav-row-detail">{target.branch_name}{open() ? "" : " · read only"}</span></span>
                            <Show when={open()}><span class="open-inspection">Go to tab</span></Show>
                          </button>;
                        }}</For>
                      </div>
                    </div>
                  </Show>
                  <SessionNavigator sessions={sessions()} drafts={draftKeys()} source={viewSource()} history={() => showAutomations("History")} snapshot={snapshot()} openSession={openSession} openReadonly={openReadonly} inspected={inspected} canInspect={Boolean(viewSource())}
                    restore={sessionReturn()?.from === "explorer" ? sessionReturn() : null} restored={finishReturn} />
                </div>
              </div>
            </section>
            <DockDivider hidden={libraryFolded() || dockFolded()} />
            <section class="sidebar-section sidebar-activity" aria-label="Workspace navigator" data-folded={String(dockFolded())}>
              <div class="explorer-header">
                <button type="button" class="section-toggle" aria-label={dockTitle() + " navigator"}
                  aria-expanded={String(!dockFolded())} onClick={() => toggleDock()}>
                  <Icon name={dockFolded() ? "chevronRight" : "chevronDown"} size={12} />
                  {dockTitle()}
                </button>
                <nav class="nav-tabs" aria-label="Explorer">
                  <For each={[["activity", "Activity", "pulse"], ["git", "Git", "git"], ["files", "Files", "folder"]]}>
                    {item => <button class="nav-tab" onClick={() => showNav(item[0])} disabled={!canNavigate(item[0])}
                      aria-pressed={String(nav() === item[0])} aria-label={item[1]}
                      title={canNavigate(item[0]) ? item[1] : item[1] + " unavailable for this view"}>
                      <Icon name={item[2]} size={15} />
                    </button>}
                  </For>
                </nav>
              </div>
              <div class="sidebar-body" hidden={dockFolded()}>
                <Show when={returnDocument()}>
                  <button class="quiet return-document" type="button" onClick={backToDocument}>← Back to Document</button>
                </Show>
                <Show when={nav() === "activity"}>
                  <Show when={!recentLibrary() && recentTabs().length > 1}>
                    <details class="dock-recents">
                      <summary>Recents</summary>
                      <RecentTabs short />
                    </details>
                  </Show>
                  <Show when={activeTab() !== "activity"} fallback={
                    <button class="nav-row" onClick={showChat}><Icon name="chat" />Return to conversation</button>
                  }>
                    <ActivityNavigator snapshot={activitySnapshot()} account={account()} readonly={Boolean(activityView())}
                      showTools={presentationUi().show_tool_calls} jump={jumpToTurn} />
                  </Show>
                </Show>
                <Show when={nav() === "files" || nav() === "git"}>
                  <div class="navigator-views">
                    <select aria-label={dockTitle() + " views"} value={selectedContainers()[nav()] || ""}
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
                    <button class="mini-icon" type="button" aria-label={"New " + dockTitle() + " view"}
                      title="Open another independent view" onClick={() => void newWorkspaceContainer(nav())}><Icon name="plus" size={13} /></button>
                    <button class="mini-icon" type="button" aria-label={"Close " + dockTitle() + " view and its preview"}
                      title="Close this view and its preview. Pinned tabs stay open." disabled={!selectedContainers()[nav()]} onClick={() => closeWorkspaceContainer(nav())}><Icon name="close" size={13} /></button>
                  </div>
                  <Show when={!selectedContainers()[nav()]}>
                    <div class="navigator-empty">Open a {dockTitle()} view to browse independently.</div>
                  </Show>
                </Show>
                <For each={workspaceContainers().map(container => container.id)}>
                  {id => {
                    const kind = workspaceViews.getContainer(id).kind;
                    const state = createMemo(() => workspaceContainer(id));
                    const visible = () => !dockFolded() && nav() === kind && selectedContainers()[kind] === id;
                    // A tab label is not a read request. Mount once on first use,
                    // then keep the navigator and its scroll position across tabs.
                    const visited = createMemo(previous => previous || visible() || activeTab() === containerTabId(id));
                    return <div class="scoped-navigator" hidden={!visible()}
                      data-mini={String(!compact() && activeTab() === containerTabId(id) && maximizedPanes()[id] !== "preview")}>
                      <Show when={visited()}>
                        <Show when={kind === "files"} fallback={
                          <GitNavigator id={id} state={state()} controller={workspaceViews} fail={setError} openReview={openStandalone} browse={snapshotBrowser()}
                            activeItem={activeGitItem(id)} />
                        }>
                          <FilesNavigator id={id} state={state()} controller={workspaceViews} fail={setError} openFile={openStandalone}
                            activity={fileScope(state()) && fileActivity} activePath={activeFilePath(id)} />
                        </Show>
                      </Show>
                    </div>;
                  }}
                </For>
              </div>
            </section>
          </div>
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
          tabindex="0"
          aria-label="Resize Explorer"
          aria-valuemin={sidebarMin} aria-valuemax={sidebarMax} aria-valuenow={sidebarWidth()}
          title="Resize Explorer · Drag or use ← and →"
          onKeyDown={resizeSidebarKey}
          onPointerDown={startSidebarResize}
          onPointerMove={moveSidebarResize}
          onPointerUp={stopSidebarResize}
          onPointerCancel={stopSidebarResize}
        />

        <Show when={drawer()}>
          <div class="mobile-scrim" aria-hidden="true" onClick={closeExplorer} />
        </Show>

        <main class="main" inert={drawer()}>
            <div class="document-tabs">
              <div ref={watchTabSize} class="tab-strip" role="tablist" aria-label="Workspace documents" onKeyDown={navigateTabs} aria-orientation="horizontal">
                <For each={tabs()}>
                  {tab => (
                    <div ref={watchTabSize} class={"doc-tab " + (activeTab() === tab.id ? "active" : "")} role="presentation">
                      <button
                        ref={element => { tabTargets.set(tab.id, element); }}
                        id={tabElementId(tab.id)}
                        class="doc-tab-target"
                        role="tab"
                        aria-selected={String(activeTab() === tab.id)}
                        aria-label={tabDescription(tab)}
                        aria-controls="workspace-document-panel"
                        tabindex={activeTab() === tab.id ? 0 : -1}
                        onClick={() => activateWorkspaceTab(tab.id)}
                        title={tabDescription(tab)}
                      >
                        <Show when={tab.kind === "file" || tab.kind === "review" || tab.kind === "snapshot" || tab.kind === "agent-view"}>
                          <Icon name={tabIcon(tab)} size={13} />
                        </Show>
                        <span>{tabTitle(tab)}
                          <Show when={tabInspection(tab)?.hint}>{hint =>
                            <small class="tab-folder"><bdi>{hint()}</bdi></small>
                          }</Show>
                        </span>
                      </button>
                      <Show when={tab.id !== "chat" && tab.id !== "activity" && tab.kind !== "files-container" && tab.kind !== "git-container"}>
                        <button class="doc-tab-close" tabindex={activeTab() === tab.id ? 0 : -1} onClick={() => closeTab(tab.id)} aria-label={"Close " + (tab.kind === "agent-view" ? tabDescription(tab) : tabTitle(tab))}>
                          <Icon name="close" size={11} />
                        </button>
                      </Show>
                    </div>
                  )}
                </For>
              </div>
              <Show when={terminalsEnabled() && !terminalTab()}>
                <button type="button" class="tab-add" aria-label="Open local terminals" title="Open local terminals · F1 $"
                  onClick={() => { showTerminals(); focusPaletteSurface("tab"); }}><Icon name="command" size={16} /></button>
              </Show>
              <Show when={tabs().length > 1}>
                <button type="button" class="tab-add" aria-label="List open tabs" title="List open tabs"
                  aria-haspopup="dialog" onClick={() => listWindows()}>
                  <Icon name="chevronDown" size={16} />
                </button>
              </Show>
              <Show when={startView()}>
                <Show when={startFolder()} fallback={
                  <span class="browse-only" title="Start a draft from the owner’s live launch folder, not a snapshot or another checkout.">Browse only</span>
                }>
                  <button type="button" class="tab-add start-here" onClick={startHere}
                    title={"Draft on the owner in " + startFolder() + " · No file will be attached"}>
                    <Icon name="chat" size={15} />Start here
                  </button>
                </Show>
              </Show>
              <Show when={activeTab() === "chat" || activityView()}>
                <button type="button" disabled={!activitySnapshot()} class="tab-add dashboard-toggle" aria-label="Agent dashboard" aria-pressed={String(dashboard())}
                  title="Agent dashboard" onClick={() => dashboard() ? closeDashboard() : showDashboard()}>
                  <Icon name="dashboard" size={15} /><span>Dashboard</span>
                </button>
                <Show when={chatVisible()}><ConversationSearchButton class="tab-add" open={openChatFind} /></Show>
              </Show>
          </div>

          <Show when={error()}>
            <div class="notice">
              <span>{error()}</span>
              <button class="notice-close" onClick={() => setError("")} aria-label="Dismiss">
                <Icon name="close" size={11} />
              </button>
            </div>
          </Show>

          <Show when={releaseNotice()}>{notice =>
            <div class="dock-link-share">
              <span role="status">{releaseMessage[notice().result.state]}</span>
              <div>
                <Show when={["unknown", "pending"].includes(notice().result.state)}>
                  <button type="button" class="quiet" disabled={notice().result.checking}
                    onClick={() => void notice().dock.checkRelease(notice().result.documentId)}>
                    {notice().result.checking ? "Checking…" : "Check handoff status"}
                  </button>
                </Show>
                <button type="button" class="quiet" onClick={() => notice().dock.dismissRelease()}>Dismiss</button>
              </div>
            </div>
          }</Show>
          <Show when={fileReview()}>{review =>
            <FileQuestion review={review()} cancel={cancelFileReview} send={sendFileQuestion} />
          }</Show>
          <Show when={!teamInfo() && snapshot()?.needs_reconciliation && snapshot()?.last_error}>
            <div class="notice" role="status">{snapshot().last_error}</div>
          </Show>
          <InputReceiptNotice action={steering} label="Steering status" />
          <InputReceiptNotice action={followup} label="Follow-up status" inspection={inspection} acknowledge={() => acknowledgeEffects()} />
          <Show when={questionInspection()}>
            <div class="notice" role="status">
              <span>Question stopped. Review the interrupted call and any earlier effects in this Session.</span>
              <button class="quiet" type="button" onClick={() => acknowledgeEffects(true)}>Acknowledge inspected effects</button>
            </div>
          </Show>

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

          <Show when={dashboard() && activeTab() === "chat" && canReview()}>
            <div class="dashboard-presets" role="group" aria-label="Dashboard">
              <button type="button" class="quiet" aria-pressed={String(!codeReview())} onClick={() => showDashboard()}>Overview</button>
              <button type="button" class="quiet" aria-pressed={String(codeReview())} onClick={showCodeReview}>Code review</button>
              <button type="button" class="icon-button" aria-label="Close dashboard" onClick={closeDashboard}><Icon name="close" /></button>
            </div>
          </Show>
          <Show when={codeReview() && compact()}>
            <div class="review-switch" role="group" aria-label="Code review pane">
              <For each={["agent", "diff", ...(terminalsEnabled() ? ["terminal"] : [])]}>{pane =>
                <button class="quiet" type="button" aria-pressed={String(reviewPane() === pane)} onClick={() => setMobileReview(pane)}>
                  {pane === "agent" ? "Conversation" : pane === "diff" ? "Diff" : "Terminal"}
                </button>
              }</For>
            </div>
          </Show>
          <div class={["workspace-document-panel", {
            "review-grid": codeReview(), "review-pair": codeReview() && !terminalsEnabled(), "single-pane": codeReview() && reviewPane(),
          }]} id="workspace-document-panel" role="tabpanel" aria-labelledby={tabElementId(activeTab())}>
            <ConversationPane visible={chatVisible()} split={codeReview() && !compact()}
              maximized={reviewPane() === "agent"} toggleMax={() => toggleReviewMax("agent")}>
              <Show when={dashboard() && !codeReview() && activeTab() === "chat" && snapshot()}>
                <AgentDashboard presets={canReview()} snapshot={snapshot()} account={account()} close={closeDashboard} reveal={revealReport}
                  activity={showActivityNow} family={relatives()} inspect={inspectRelative}
                  restore={sessionReturn()?.from === "dashboard" ? sessionReturn() : null} restored={finishReturn}
                  history={currentSession()?.automation ? () => showAutomations("History") : null}
                  canDraft={canDraftReport()} draft={draftReport}
                  scope={summaryScope()} enabled={online() && !filesLocked()} choices={choices()}
                  views={dashboards} receipt={dashboards.receipt()} track={dashboards.track} expire={expireBrowserAccess} />
              </Show>
              <Show when={activityReturn()}>
                <button class="quiet activity-back" type="button" onClick={() => returnToActivity()}>← Back to Activity</button>
              </Show>
              <Transcript class="chat-scroll" contentClass="chat" snapshot={snapshot()} empty={emptyChat()} active={chatVisible()} jump={jumpToTurn}
                recallPrompt={!teamInfo() && privateComposer() && paired() && online() ? recallPrompt : null}
                registerFind={open => { findChat = open; }}>
                <ResourceHeader snapshot={snapshot()} />
                <Show when={!emptyChat()} fallback={
                  <div class="welcome">
                    <div>
                      <Mark />
                      <h1>What are we working on?</h1>
                      <p>{snapshot()?.identity || account()
                        ? "Send a message or explore the workspace. Browsing won’t add files to your conversation."
                        : pairedBrowserMode() ? "Ask the owner to configure an account and model." : "Set up a provider to start a conversation."}</p>
                      <div class="welcome-actions">
                        <Show when={!snapshot()?.identity && !account() && !pairedBrowserMode()}>
                          <button type="button" class="primary" onClick={() => setSettings(true)}>
                            <Icon name="settings" size={16} />Set up provider
                          </button>
                        </Show>
                        <Show when={canNavigate("files")}>
                          <button type="button" onClick={() => openBrowser("files")}>
                            <Icon name="folder" size={16} />Browse files
                          </button>
                        </Show>
                        <Show when={canNavigate("git")}>
                          <button type="button" onClick={() => openBrowser("git")}>
                            <Icon name="git" size={16} />View changes
                          </button>
                        </Show>
                      </div>
                    </div>
                  </div>
                }>
                  <ConversationMessages snapshot={snapshot()} context={snapshot()?.context_blocks}
                    commandOutput={privateComposer()} ui={presentationUi()} />
                </Show>
              </Transcript>

              <div class="composer-dock">

                <Show when={!emptyChat() && (sessionBusy(snapshot()) || snapshot()?.needs_reconciliation)}>
                  <button class="now-line" type="button" onClick={showActivityNow}>
                    <Icon name="pulse" size={14} /><strong>{activityState(snapshot(), account(), presentationUi().show_tool_calls)}</strong><span>View activity ›</span>
                  </button>
                </Show>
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
                <Show when={draftFolder()}>
                  <div class="draft-place">
                    <span id="draft-folder">Draft · Owner · <bdi dir="ltr">{draftFolder()}</bdi></span>
                    <Show when={draftReturn()}>{tab =>
                      <button type="button" onClick={returnToBrowse} title={tabDescription(tab())}>← Back to <bdi>{tabTitle(tab())}</bdi></button>
                    }</Show>
                  </div>
                </Show>
                <Show when={!switching() && parkedHere()}>
                  <div class="notice" role="status">
                    <span>This branch has another draft in this tab. {prompt() || hasDraftFiles() || draftPlace() ? "Clear the composer to restore it." : ""}</span>
                    <button type="button" class="quiet" disabled={filesLocked() || Boolean(prompt() || hasDraftFiles() || draftPlace())}
                      onClick={() => resolveParkedDraft(false)}>Restore draft</button>
                    <button type="button" class="quiet" disabled={filesLocked()} onClick={() => resolveParkedDraft(true)}>Discard stored draft</button>
                  </div>
                </Show>
                <Show when={draftRetargetRequired()}>
                  <div class="notice" role="status">
                    <span>{stalePlace() ? "The draft folder is no longer available." : "The active Agent changed to " + title() + " · " + (snapshot()?.saved?.branch_name || "new chat") + "."} Your unsent draft is still here.</span>
                    <button class="quiet" type="button" disabled={switching() || Boolean(parkedHere())} onClick={useDraftHere}>Use draft here</button>
                  </div>
                </Show>
                <TurnQuestions target={chatVisible() && paired() && steerTarget()} sequence={snapshot()?.sequence}
                  calls={questionCalls()} waiting={waitingQuestion()}
                  online={online()} expire={expireBrowserAccess} />
                <ToolApproval active={chatVisible()} approval={toolApproval} />
                <SideQuestion active={chatVisible()} side={sideQuestion} />
                <form class="composer" aria-label="Conversation" onSubmit={send}>
                  <textarea
                    readOnly={switching()}
                    aria-label="Message aw"
                    aria-describedby={draftFolder() ? "draft-folder" : undefined}
                    rows="1"
                    ref={element => { composerTextarea = element; }}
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
                    placeholder={composerDestination()}
                    disabled={posting() || (sharedActive() && sharedDraft()?.state !== "active")}
                  />
                  {promptFileControls()}
                  <div class="composer-foot">
                    <Show when={choices().length}>
                      <select
                        class="model-select"
                        aria-label="Conversation account and model"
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
                    <Show when={idleComposer() && online() && !teamInfo() && snapshot()?.followup_queue && !switching() && !acknowledging()}>
                      <FollowupQueue snapshot={snapshot()} recall={recallPrompt} expire={expireBrowserAccess}
                        draftMatches={text => privateComposer() && prompt() === text && !draftRetargetRequired() && !filesLocked()}
                        run={queueRun()} setRun={setQueueRun} jump={jumpToTurn} changed={() => { void followup.inspect(); }} />
                    </Show>
                    <span class="composer-hint">{steerTarget() ? "Shift+Enter newline" : "Enter send · Shift+Enter newline"}</span>
                    <PromptAction side={sideQuestion} target={cancelTarget()} cancel={cancel} disabled={sendDisabled()}
                      steerTarget={steerTarget()} steer={target => sendTurnInput(steering, target)} steerDisabled={inputDisabled(steering)}
                      followup={target => sendTurnInput(followup, target)} followupDisabled={inputDisabled(followup)} />
                  </div>
                </form>

              </div>
              <Show when={appMode() === "minimal"}>
                <div class="minimal-status">
                  <button class="quiet" type="button" onClick={togglePresentationMode} title="Return to workspace · F2">
                    <Icon name="dashboard" size={15} />Workspace
                  </button>
                  <button class="mini-icon" type="button" aria-label="Command Center" title="Command Center"
                    aria-haspopup="dialog" onClick={() => showCenter()}><Icon name="board" /></button>
                  <ConversationSearchButton class="mini-icon" open={openChatFind} />
                  <span class="minimal-location" title={agentLocation()}>Agent · {agentLocation()}</span>
                  <span role="status" aria-label="Minimal Agent status">
                    {[account()?.model || snapshot()?.model, account()?.account_id || snapshot()?.profile, agentState()].filter(Boolean).join(" · ")}
                  </span>
                </div>
              </Show>
            </ConversationPane>
            <div class="activity-surface" hidden={activeTab() !== "activity"}>
              <ActivityNavigator snapshot={snapshot()} account={account()} showTools={presentationUi().show_tool_calls}
                jump={jumpToTurn} dashboard={() => showDashboard(null)} family={familyActivity} />
            </div>
            {/* Hiding a dashboard must not unmount the local input owner. */}
            <Show when={canReview()}>
              <CodeReviewPanes active={codeReview()} compact={compact()} maximized={reviewPane()} toggleMax={toggleReviewMax}
                review={reviewSelected() ? reviewDocument() : null} controller={workspaceViews} git={() => openBrowser("git")} breakOut={breakOutDocument}
                revealTarget={revealTarget} reveal={revealDocument} terminals={terminalsEnabled()} request={workspaceTerminalRequest} />
            </Show>
            <Show when={terminalTab()}>
              <TerminalGrid active={() => activeTab() === "terminals"} enabled={terminalsEnabled} request={workspaceTerminalRequest} />
            </Show>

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
                    activity={fileScope(state()) && fileActivity}
                    document={() => preview()}
                    activeTab={activeTab}
                    tabId={tabId}
                    maximized={() => maximizedPanes()[containerId] || null}
                    controller={workspaceViews} askFile={askFile} inspector={fileInspector} browse={snapshotBrowser()}
                    compact={compact()} listing={mobileListing() === containerId}
                    back={() => showListing(containerId, revealTarget(preview()?.id)?.selected)}
                    revealTarget={revealTarget}
                    codeReview={canReview() && selectedContainers().git === containerId ? showCodeReview : null}
                    reveal={revealDocument}
                    fail={setError}
                    preview={previewItem}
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
                  <AgentViewPanel id={id} machine={agentMachine(view())} active={activeTab() === id} snapshot={data()} pending={view()?.pending} blocked={view()?.blocked} error={view()?.error}
                    back={activeTab() === id && surface().results ? () => backToResults(id) : null}
                    backLabel={surface().results?.from === "machine" ? "local draft" : surface().results?.from === "activity" ? "Activity" : surface().results?.from === "dashboard" ? "Dashboard" : "results"}
                    dashboard={<Show when={dashboard() && activeTab() === id && data()}>
                      <AgentDashboard readonly snapshot={data()} close={closeDashboard} reveal={revealReport}
                        activity={() => { showNav("activity"); focusPaletteSurface("nav"); }} />
                    </Show>}
                    find={view()?.find} viewport={view()?.viewport} prompts={view()?.prompts}
                    jump={turn => { if (activityView() === id && agentViews.get(id)?.snapshot === data()) jumpToTurn(turn); }}
                    remote={view()?.remote} delegatable={!view()?.remote && !view()?.delegated && Boolean(teamInfo()?.delegated_agent_views)} recipients={delegationRecipients()}
                    delegating={dockingAgentView() === id} handoffLink={agentHandoffLink()?.viewId === id ? agentHandoffLink().url : null}
                    onDelegate={recipientId => void sendHandoff(agentDocking, id, recipientId, { external: true })} onCopyLink={value => void copyPrivateLink(value)}
                    onFind={find => agentViews.updateView(id, { find })} onViewport={viewport => agentViews.updateView(id, { viewport })}
                    onRefresh={() => void agentViews.refresh(id)} onCheckAccess={() => Boolean(agentViews.get(id)?.snapshot)}>
                    <Show when={data()?.omitted_turns > 0}>
                      <div class="navigator-empty">Earlier {data().omitted_turns} committed turns are outside this bounded remote view.</div>
                    </Show>
                    <For each={data()?.turns || []}>
                      {(turn, index) => <>
                        <For each={(data()?.context_blocks || []).filter(block => block.before_turn === index())}>{block => <ContextCard block={block} />}</For>
                        <Message role="user" text={turn.prompt} opening={view()?.remote} />
                        <Message role="assistant" text={turn.answer} outcome={turn.outcome} tools={turn.tool_records} showTools={presentationUi().show_tool_calls} showThinking={false} />
                      </>}
                    </For>
                    <For each={(data()?.context_blocks || []).filter(block => block.before_turn === (data()?.turns?.length || 0))}>{block => <ContextCard block={block} />}</For>
                  </AgentViewPanel>
                );
              }}
            </For>

            <For each={gitSnapshotIds()}>{id =>
              <GitSnapshot document={workspaceDocument(id)} controller={workspaceViews} active={activeTab() === id}
                editor={codeSurfaceModule.CodeFile} diff={codeSurfaceModule.CodeDiff} open={browseSnapshot} compact={compact()} />
            }</For>
            <For each={workspaceStandaloneDocumentIds()}>
              {id => {
                const document = createMemo(() => workspaceDocument(id));
                const data = createMemo(() => document()?.data);
                const [surfaceRecipient, setSurfaceRecipient] = createSignal("");
                createEffect(() => [surfaceRecipient(), delegationRecipients()], ([selected, recipients]) => {
                  if (selected && !recipients.some(recipient => recipient.id === selected)) setSurfaceRecipient("");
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
                    <Show when={data() && (document()?.remoteTargetId || workspaceSourceMode() === "remote")}>
                      <strong class="document-machine">{documentMachine(document())}</strong>
                    </Show>
                    <span class="surface-path">{data()
                      ? immersive()
                        ? [document()?.kind === "review" ? "Diff · " : "", basename(data().path || "document"),
                          document()?.kind === "review" ? data().basis : ""].filter(Boolean).join(" ")
                        : [document()?.kind === "review" ? data().root : "", dirname(data().path), data().basis].filter(Boolean).join(" · ") || "."
                      : "Read-only document"}</span>
                    <RevealButton id={id} kind={document()?.kind} available={revealTarget(id)} reveal={revealDocument} />
                    <span class="surface-badge">{document()?.delegated ? "delegated · " : document()?.kind === "review" ? "diff · " : ""}read only</span>
                    <Show when={!document()?.delegated && !document()?.pinned && destinations().length > 1}>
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
                    <Show when={!document()?.delegated && !document()?.remoteTargetId && workspaceSourceMode() === "ordinary"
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
                        onClick={() => void sendHandoff(documentDocking, id)}>
                        <Icon name="popout" size={13} />
                      </button>
                      <button class="mini-icon" type="button"
                        aria-label={document()?.kind === "review" ? "Move Review to another paired browser" : "Move File to another paired browser"}
                        title="Prepare a short-lived read-only link for a separately paired browser profile"
                        disabled={Boolean(dockingDocument())}
                        onPointerDown={() => documentDocking.stage(id)}
                        onPointerLeave={() => documentDocking.cancelStage(id)}
                        onPointerCancel={() => documentDocking.cancelStage(id)}
                        onClick={() => void sendHandoff(documentDocking, id, { external: true })}>
                        <Icon name="link" size={13} />
                      </button>
                    </Show>
                    <Show when={!document()?.delegated && !document()?.remoteTargetId && workspaceSourceMode() === "team-delegated"
                      && teamInfo()?.delegated_surface_views && data() && !document()?.pending
                      && !document()?.unavailable && delegationRecipients().length > 0}>
                      <select class="surface-delegate-recipient" aria-label="Delegate read-only document to recipient"
                        value={surfaceRecipient()} disabled={dockingDocument() === id}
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
                        onClick={() => void sendHandoff(delegatedSurfaceDocking, id, surfaceRecipient())}>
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
                      <span>Private recipient link. Only the original recipient can use this grant.</span>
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
                    <Show when={document()?.kind === "file"} fallback={<CodeDiff document={document()} active={activeTab() === id} controller={workspaceViews}
                      onPresentationReady={controller => bindPresentation(id, controller)} />}>
                      <CodeFile document={document()} inspector={fileInspector} active={activeTab() === id} onCheckAccess={checkAccess}
                        onAsk={read => askFile(id, read)} onPresentationReady={controller => bindPresentation(id, controller)} />
                    </Show>
                  </Show>
                </div>;
              }}
            </For>
          </div>
        </main>
        <Show when={appMode() === "workspace"}>
          <footer class="workspace-status" inert={drawer()} aria-label="Workspace status">
            <span title={agentLocation()}>{agentLocation()}</span>
            <AgentStatus snapshot={snapshot()} account={account()} ui={presentationUi()} />
            <button class="quiet" type="button" aria-label="Show Activity" onClick={() => showNav("activity")}>
              <Icon name="pulse" size={13} /> <span role="status">{agentState()}</span>
            </button>
          </footer>
        </Show>
      </div>

      <CommandCenter page={centerPage()} drafts={draftKeys()} setPage={setCenterPage} sessions={sessions()} source={viewSource()}
        rules={rules()} catalogStatus={catalogStatus()} refresh={() => loadSessions()}
        automationMode={automationMode()} setAutomationMode={setAutomationMode}
        snapshot={snapshot()} posting={filesLocked()} newChat={newChat} chat={showChat} dashboard={(id = null) => showDashboard(id)} resume={openSession}
        restore={sessionReturn()?.from === "center" ? sessionReturn() : null} restored={finishReturn}
        inspect={openReadonly} inspected={inspected} watch={watch()} setWatch={setWatch} pins={pinnedIds()} pin={pinnedView}
        machine={agentMachine} inspections={inspections()}
        targets={remoteAgentTargets()} now={machineTime() / 1000} catalog={centerAgents}
        inspectRemote={item => openRemoteAgent(item, centerAgents)} remoteOpen={item => remoteInspected(item, centerAgents)}
        activate={activateWorkspaceTab} focusSurface={focusPaletteSurface}>
        {(close, visitPin) => <Machines targets={workspaceTargets()} local={workspaceLocalSource()} selected={activeWorkspaceTarget()} now={machineTime()}
          select={selectWorkspaceTarget} agents={id => { showNav("sessions"); void explorerAgents.load(id); }}
          pins={pinnedIds()} pin={pinnedView} inspections={inspections()} visitPin={visitPin}
          activate={activateWorkspaceTab} documents={standaloneDocuments()} labels={documentTitles()} close={close} />}
      </CommandCenter>
      <Show when={settings()}>
        <Settings paired={pairedBrowserMode()} deviceRevision={deviceRevision()} expired={expireBrowserAccess} close={() => setSettings(false)} changed={async ui => { if (ui) setPresentationUi(normalizedUi(ui)); await refresh(false); }} />
      </Show>
    </Show>
  );
}

render(() => <App />, document.getElementById("root"));
