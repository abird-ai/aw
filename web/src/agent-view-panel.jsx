import { createEffect, createMemo, createSignal, For, onCleanup, onSettled, Show } from "solid-js";
import { Icon } from "./icons.jsx";
import { TranscriptFind } from "./transcript-find.jsx";

export function AgentViewPanel(props) {
  let panel, content, history;
  let scroller;
  let savedSelection = null;
  const [recipient, setRecipient] = createSignal("");
  const snapshot = createMemo(() => props.snapshot);
  const title = () => props.snapshot?.title || "Read-only view";
  const path = () => props.snapshot ? `${props.machine} · ${title()} · ${props.snapshot.branch_name}` : title();
  function protectedSelection(selection) {
    // A remote prompt preview sits in Find, outside the transcript scroller.
    const root = props.remote ? panel : history;
    return selection?.rangeCount && (root?.contains(selection.anchorNode) || root?.contains(selection.focusNode));
  }
  function clearDerived() {
    savedSelection = null;
    const selection = window.getSelection();
    if (protectedSelection(selection)) selection.removeAllRanges();
  }
  function rememberSelection() {
    const selection = window.getSelection();
    if (props.active && props.snapshot && selection?.rangeCount && content?.contains(selection.anchorNode) && content.contains(selection.focusNode)) {
      savedSelection = selection.getRangeAt(0).cloneRange();
    }
  }
  createEffect(() => [props.recipients || [], recipient()], ([available, id]) => {
    if (id && !available.some(value => value.id === id)) setRecipient("");
  });
  createEffect(snapshot, clearDerived);
  createEffect(() => props.active, active => {
    if (!active) {
      const selection = window.getSelection();
      if (selection?.rangeCount && (content?.contains(selection.anchorNode) || content?.contains(selection.focusNode))) {
        if (content.contains(selection.anchorNode) && content.contains(selection.focusNode)) savedSelection = selection.getRangeAt(0).cloneRange();
        selection.removeAllRanges();
      }
      return;
    }
    queueMicrotask(() => {
      if (!props.active || !props.snapshot || !scroller) return;
      scroller.scrollTop = props.viewport?.top || 0;
      scroller.scrollLeft = props.viewport?.left || 0;
      if (savedSelection && content?.contains(savedSelection.startContainer) && !document.activeElement?.closest(".agent-view-find")) {
        const selection = window.getSelection();
        selection?.removeAllRanges();
        selection?.addRange(savedSelection);
      }
    });
  });
  const copy = event => {
    const selection = window.getSelection();
    if (!protectedSelection(selection)) return;
    if (!props.active || !(props.prompts ? props.prompts.current() : props.onCheckAccess())) {
      event.preventDefault();
      selection.removeAllRanges();
    }
  };
  onSettled(() => {
    document.addEventListener("copy", copy, true);
    document.addEventListener("selectionchange", rememberSelection);
  });
  onCleanup(() => {
    clearDerived();
    document.removeEventListener("copy", copy, true);
    document.removeEventListener("selectionchange", rememberSelection);
  });

  return (
    <section ref={panel} class="pinned-agent-panel" data-agent-view-id={props.id} hidden={!props.active} aria-label={`Read-only Agent view ${path()}`}>
      <div class="surface-bar pinned-agent-bar">
        <span class="surface-path" title={path()}>{path()}</span>
        <span class="surface-badge">{props.remote ? "remote · read only" : "read only"}</span>
        <Show when={props.delegatable && props.recipients?.length}>
          <select class="agent-delegate-recipient" value={recipient()} onChange={event => setRecipient(event.currentTarget.value)}
            aria-label={`Recipient for ${title()}`} disabled={props.delegating}>
            <option value="">Choose recipient</option>
            <For each={props.recipients}>{person => <option value={person.id}>{person.display_name}</option>}</For>
          </select>
          <button class="quiet agent-delegate-button" type="button"
            disabled={!recipient() || props.delegating || !props.snapshot}
            onClick={() => props.onDelegate(recipient())}>
            {props.delegating ? "Waiting…" : "Create read-only link"}
          </button>
        </Show>
        <button class="mini-icon" type="button" onClick={props.onRefresh} disabled={props.pending || props.blocked} aria-label={`Refresh ${title()}`} title="Refresh read-only view">
          <Icon name="refresh" size={13} />
        </button>
      </div>
      <Show when={props.handoffLink}>
        <div class="agent-delegate-link" role="status">
          <span>Private recipient link</span>
          <input type="text" readOnly value={props.handoffLink} aria-label={`Private recipient link for ${title()}`} />
          <button class="quiet" type="button" onClick={() => props.onCopyLink(props.handoffLink)}>Copy</button>
        </div>
      </Show>
      <TranscriptFind viewport={() => scroller} title={title()} active={props.active} disabled={!props.snapshot}
        find={props.find} onFind={props.onFind} snapshot={snapshot()} jump={props.jump}
        remotePrompts={props.remote ? props.prompts : null} />
      <div class="agent-view-state">
        <Show when={props.back}>
          <button type="button" class="quiet" onClick={() => props.back()} title={"Back to " + props.backLabel + " (Esc)"}>← Back to {props.backLabel}</button>
        </Show>
        <span role="status">
          {props.error || (props.pending ? "Checking read access…" : props.snapshot?.needs_inspection ? "History needs inspection. Viewing takes no recovery action." : props.remote ? "Pinned remote committed branch · Local Agent unchanged" : "Pinned branch · Agent unchanged")}
        </span>
      </div>
      <div class="pinned-history" ref={element => { history = element; }}>
        {props.dashboard}
        <div class="chat-scroll pinned-agent-scroll" ref={element => { scroller = element; }} onScroll={() => { if (props.active && props.snapshot) props.onViewport({ top: scroller.scrollTop, left: scroller.scrollLeft, follow: false }); }}>
          <Show when={props.snapshot} fallback={<div class="navigator-empty">{props.error || "Loading authorized read-only view…"}</div>}>
            <div class="chat pinned-agent-transcript" ref={element => { content = element; }}>{props.children}</div>
          </Show>
        </div>
      </div>
    </section>
  );
}
