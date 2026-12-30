import { createEffect, createMemo, createSignal, createUniqueId, For, onCleanup, onSettled, Show } from "solid-js";
import { Portal } from "@solidjs/web";
import { canSteerText, followupSettlement, sessionBusy } from "../model.js";
import { api } from "./api.js";
import { Icon } from "./icons.jsx";
import "./followup-queue.css";

export function FollowupQueue(props) {
  const [opened, setOpened] = createSignal(null);
  const scope = createMemo(() => {
    const s = props.snapshot;
    if (!s?.instance || !s.saved?.session_id || !s.saved.branch_id || s.saved.imported || sessionBusy(s)
      || !Number.isSafeInteger(s.revision) || s.revision < 0) return null;
    return JSON.stringify([s.instance, s.saved.session_id, s.saved.branch_id, s.identity, s.accounts, s.profile, s.model]);
  });
  const selection = () => props.run?.scope === scope() ? props.run : null;
  const current = () => opened() !== null && opened() === scope();
  createEffect(scope, () => setOpened(null), { defer: true });
  return <Show when={scope()}>
    <button type="button" class="quiet followup-queue-toggle" aria-haspopup="dialog" onClick={() => setOpened(scope())}>
      <Icon name="list" size={15} /><span>Open Queue<Show when={selection()}> · Check delivery</Show></span>
    </button>
    <Show when={current()}><QueuePanel {...props} scope={scope()} selection={selection()} current={current} close={() => setOpened(null)} /></Show>
  </Show>;
}

function queueStatus({ budget, balances = [], retries, recovery }) {
  const now = Date.now();
  const local = new Intl.DateTimeFormat(undefined, { dateStyle: "medium", timeStyle: "medium" });
  function time(ms) {
    // A valid i64 microsecond deadline can exceed Date’s range. Keep Stop available.
    if (!Number.isInteger(ms) || Math.abs(ms) > 2 ** 63 / 1000) throw new Error();
    const date = new Date(ms);
    return Number.isNaN(date.getTime()) ? "outside browser date range" : local.format(date);
  }
  let limit = "No budget hold reported.";
  if (budget !== null) {
    const reason = budget.reason.trim() || "Reason unknown";
    const reset = budget.reset_at === null ? "No reset time reported" : `Reset ${time(budget.reset_at)}`;
    limit = `Budget hold: ${reason.length > 160 ? reason.slice(0, 159) + "…" : reason} · ${reset}.`;
  }
  // The summary already includes the effective block, including shared caps.
  // Balances are private and optional. An unknown remainder is not zero.
  const totals = balances.filter(row => row.kind === "balance").map(row => {
    const unit = { attempts: "starts", tokens: "tokens", usd_micros: "USD millionths" };
    const [key] = Object.keys(row.limit);
    if (!Object.hasOwn(unit, key) || !["session", "agent"].includes(row.scope)) throw new Error();
    const amount = n => Number.isSafeInteger(n) && n >= 0 ? n.toLocaleString() : "unknown";
    const scope = row.scope === "session" ? "Session" : "Agent";
    const reset = row.renews_at === null ? "" : Number.isSafeInteger(row.renews_at)
      ? ` · Renews ${time(Math.ceil(row.renews_at / 1000))}` : " · Renewal time unavailable";
    return `${scope} · ${amount(row.used)} of ${amount(row.limit[key])} ${unit[key]} used · ${amount(row.reserved)} held · ${amount(row.remaining)} available${reset}`;
  });
  if (!Array.isArray(retries)) throw new Error();
  const waits = retries.slice(0, 16).map(wait => {
    const { turn, next_attempt, max_attempts, at_head, claimed, due_at, deadline_at,
      policy_blocked, unknown_attempts, ...extra } = wait;
    if (Object.keys(extra).length || !Number.isSafeInteger(turn) || turn < 1
      || !Number.isSafeInteger(next_attempt) || next_attempt < 1
      || !Number.isSafeInteger(max_attempts) || max_attempts < 1 || max_attempts > 16
      || typeof at_head !== "boolean" || typeof claimed !== "boolean" || typeof policy_blocked !== "boolean"
      || !Number.isSafeInteger(unknown_attempts) || unknown_attempts < 0) throw new Error();
    const state = deadline_at !== null && deadline_at <= now ? "Expired" : policy_blocked ? "Held by policy"
      : due_at > now ? "Waiting" : "Due";
    const earlier = at_head ? "" : "This Agent has moved past this Turn and can’t retry it. ";
    const deadline = deadline_at === null ? "No deadline reported" : `Deadline ${time(deadline_at)}`;
    const dispatch = unknown_attempts ? ` · Prior attempts with unconfirmed dispatch: ${unknown_attempts}` : "";
    return {
      turn,
      label: `Turn ${turn} · Attempt ${next_attempt} · ${state}${claimed ? " · Claimed, not started" : ""}`,
      detail: `${earlier}Total attempt limit: ${max_attempts} · Due ${time(due_at)} · ${deadline}${dispatch}`,
    };
  });
  const summary = waits.length ? `Retry waits shown: ${waits.length}. Due times don’t guarantee availability.`
    : "No retry waits reported.";
  if (recovery !== undefined && (typeof recovery !== "string" || recovery.length > 512)) throw new Error();
  return { checked: `Checked ${time(now)} local`, summary: [limit, summary, recovery].filter(Boolean).join(" "), totals, waits };
}

function QueuePanel(props) {
  const id = createUniqueId();
  const version = createMemo(() => {
    const s = props.snapshot;
    return JSON.stringify([s?.revision, s?.sequence, s?.saved?.head, s?.saved?.branch_revision, s?.needs_reconciliation]);
  });
  const [items, setItems] = createSignal([]);
  const [admission, setAdmission] = createSignal(null);
  const [unsettled, setUnsettled] = createSignal(null);
  const [recovered, setRecovered] = createSignal(null);
  const [preview, setPreview] = createSignal(null);
  const [draft, setDraft] = createSignal(null);
  const [changing, setChanging] = createSignal(false);
  const [reading, setReading] = createSignal("");
  const [delivery, setDelivery] = createSignal(null);
  const [status, setStatus] = createSignal(null);
  const [notice, setNotice] = createSignal("Loading queue…");
  const busy = () => changing() || reading() === "inspect" || reading() === "status" || reading() === "recover";
  const deliveredTurn = createMemo(() => {
    const id = delivery()?.queue.turn_id;
    return id && props.snapshot.turns.find(turn => turn.id === id);
  });
  const editing = () => draft() !== null;
  const dirty = () => editing() && draft() !== preview()?.text;
  const valid = createMemo(() => editing() && canSteerText(draft()));
  const position = createMemo(() => items().indexOf(preview()?.item));
  const runnable = () => admission()?.held === false && position() === 0 && preview()?.item.next
    && !props.snapshot?.needs_reconciliation;
  let dialog, reader, listed, lastAdmission;
  const live = () => dialog?.open && props.current();
  const current = () => live() && listed === version();
  const canCheck = () => !reading() && !changing() && !editing() && current();
  const focus = selector => onSettled(() => { if (live()) dialog.querySelector(selector)?.focus(); });

  function close() {
    reader?.abort();
    dialog?.close();
    props.close();
  }
  function dismiss() {
    if (!changing() && (!dirty() || confirm("Discard your unsaved follow-up edits?"))) close();
  }
  function invalidate(message) {
    reader?.abort();
    setReading("");
    setDelivery(null);
    setStatus(null);
    listed = null;
    if (!dirty()) setDraft(null);
    setItems([]);
    setAdmission(null);
    setUnsettled(null);
    setRecovered(null);
    setPreview(null);
    setNotice(message);
  }
  onCleanup(() => { reader?.abort(); dialog?.close(); });
  createEffect(version, () => invalidate("Conversation changed. Refresh the queue."), { defer: true });
  onSettled(() => {
    if (!dialog?.isConnected || !props.current()) return;
    dialog.showModal();
    void read();
  });

  function post(action, fields, options) {
    const { instance, revision, saved } = props.snapshot;
    return api("/api/prompts/queue", {
      expected_instance: instance, expected_revision: revision,
      session_id: saved.session_id, branch_id: saved.branch_id, action, ...fields,
    }, 15000, options);
  }
  function failure(error, message, copied = false) {
    if (error.status === 401) { close(); props.expire(); return; }
    if (error.status === 403) {
      setDraft(null);
      invalidate("Private queue unavailable. Refresh the conversation.");
    } else invalidate(error.status === 409 && !copied ? "Queue busy or changed. Refresh before continuing." : message);
  }

  async function read(action = "list", item, message = "") {
    if (!live() || busy() || editing()) return;
    if (action === "status") {
      if (!canCheck()) return;
      setStatus(null);
    } else if (action === "inspect") {
      if (reading() || !item || item !== props.selection) return;
      setDelivery(null);
    } else if (action === "recover") {
      if (!canCheck() || item !== unsettled() || !item?.draft_available) return;
      setRecovered(null);
      setPreview(null);
    } else if (action === "preview") {
      if (!current() || !items().includes(item)) return;
      setPreview(null);
      setRecovered(null);
      setNotice("Loading preview…");
    } else invalidate("Loading queue…");
    reader?.abort();
    setReading(action);
    reader = new AbortController();
    const { signal } = reader, at = version(), origin = document.activeElement;
    const fresh = () => !signal.aborted && live() && at === version() && (action !== "inspect" || item === props.selection);
    try {
      const fields = action === "list" || action === "status" ? {} : { id: item.id, revision: item.revision };
      const result = await post(action, fields, { signal });
      if (!fresh()) return;
      if (action === "status") {
        setStatus(queueStatus(result));
        return;
      }
      if (action === "inspect") {
        const { request_id, state, revision, turn_id } = result.queue;
        const canLink = ["accepted", "settled", "inspected"].includes(state);
        if (request_id !== item.id || !Number.isSafeInteger(revision)
          || (state === "pending" ? revision !== item.revision : revision <= item.revision)
          || (!canLink && !["pending", "claimed", "deleted"].includes(state))
          || (turn_id !== null && (!canLink || !Number.isSafeInteger(turn_id) || turn_id < 1))) throw new Error();
        const { session_id, branch_id } = props.snapshot.saved;
        setDelivery({ session_id, branch_id, queue: { state, revision, turn_id } });
        if (!current()) setNotice("Refresh to see what’s still queued.");
        return;
      }
      if (action === "recover") {
        if (typeof result?.text !== "string" || !canSteerText(result.text)) throw new Error();
        setRecovered(result.text);
        focus(".queue-preview");
      } else if (action === "preview") {
        if (typeof result.text !== "string" || !result.text) throw new Error();
        setPreview({ item, text: result.text });
        if (document.activeElement === origin && origin?.matches(".queue-row")) focus(".queue-preview");
      } else {
        const { items: rows, admission: state, delivery: open } = result;
        if (typeof state?.held !== "boolean" || !Number.isSafeInteger(state.revision) || state.revision < 1) throw new Error();
        if (lastAdmission && (state.revision < lastAdmission.revision
          || (state.revision === lastAdmission.revision && state.held !== lastAdmission.held))) throw new Error();
        if (!Array.isArray(rows) || rows.some(row => typeof row?.id !== "string" || !row.id
          || typeof row.interrupted !== "boolean" || typeof row.next !== "boolean" || (row.interrupted && row.next)
          || !Number.isSafeInteger(row.revision) || row.revision < 1 || !Number.isSafeInteger(row.after) || row.after < 1)
          || new Set(rows.map(row => row.id)).size !== rows.length) throw new Error();
        if (open !== undefined && (typeof open?.id !== "string" || !open.id || rows.some(row => row.id === open.id)
          || !Number.isSafeInteger(open.revision) || open.revision < 1 || !Number.isSafeInteger(open.after) || open.after < 1
          || typeof open.draft_available !== "boolean" || (open.draft_available && open.turn !== null)
          || typeof open.accepted !== "boolean"
          || (open.turn !== null && (!open.accepted || !Number.isSafeInteger(open.turn) || open.turn < 1)))) throw new Error();
        listed = at;
        setUnsettled(open ?? null);
        lastAdmission = state;
        setAdmission(state);
        setItems(rows);
        if (item) {
          const index = rows.findIndex(row => row.id === item.id);
          focus(rows.length ? `li:nth-child(${Math.max(0, index) + 1}) .queue-row` : ".queue-close");
        }
      }
      setNotice(message);
    } catch (error) {
      if (fresh()) failure(error, action === "inspect" ? "Could not confirm delivery. Check again."
        : action === "status" ? "Could not check limits and retries. Refresh the queue."
        : `${message} Could not read the queue. Refresh to check again.`.trim());
    } finally {
      if (!signal.aborted && live()) setReading("");
    }
  }

  function copy() {
    if (!current() || busy() || editing() || !preview()) return;
    if (props.recall(preview().text) === true) close();
    else setNotice("Draft unchanged. Copy needs an empty private draft.");
  }
  function changeAdmission(state) {
    const ready = () => canCheck() && admission() === state;
    const question = state.held ? "Resume future Turns for this Agent? This won’t run anything."
      : "Hold future Turns for this Agent? This blocks new prompts and queued follow-ups, not a running Turn.";
    if (!ready() || !confirm(question) || !ready()) return;
    return sendChange(state.held ? "resume" : "hold", { agent_revision: state.revision });
  }
  function stopRetry(wait) {
    const ready = () => canCheck() && status()?.waits.includes(wait);
    if (!ready() || !confirm(`Stop retry for Turn ${wait.turn}? This won’t cancel a running Turn.`) || !ready()) return;
    return sendChange("stop_retry", { turn: wait.turn });
  }
  function mutate(action, step) {
    const item = preview()?.item;
    if (!current() || busy() || !item || position() < 0 || editing() !== (action === "edit")) return;
    const fields = { id: item.id, revision: item.revision };
    if (action === "edit") {
      if (!dirty() || !valid()) return;
      fields.text = draft();
    } else if (action === "move") {
      const neighbor = items()[position() + step];
      if (!neighbor) return;
      fields.anchor = neighbor.id;
      fields.anchor_revision = neighbor.revision;
      fields.before = step < 0;
    } else if (action === "drop") {
      if (!confirm(`Drop follow-up ${position() + 1} after Turn ${item.after}? This removes it from the queue. Your draft won’t change.`)) return;
    } else if (action !== "run" || !runnable()) return;
    return sendChange(action, fields, item);
  }

  function retire(open) {
    const text = recovered();
    const ready = () => canCheck() && unsettled() === open && open.draft_available && text && recovered() === text;
    if (!ready() || !confirm("Copy this unstarted follow-up to your private draft and remove it from the queue? Nothing will be sent.") || !ready()) return;
    // Keep the text before requesting retirement, even if the reply is lost.
    if (props.recall(text) !== true) return setNotice("Queue unchanged. Recovery needs an empty private draft.");
    onSettled(() => {
      if (!ready()) return;
      if (!props.draftMatches(text)) return setNotice("Draft changed. The delivery is still in the queue.");
      void sendChange("retire", { id: open.id, revision: open.revision }, open);
    });
  }

  function reconcile(open) {
    const ready = () => canCheck() && unsettled() === open && open.accepted && open.turn;
    if (!ready() || !confirm(`Check Turn ${open.turn} and close this delivery only if its result is safely recorded? This won’t resend the prompt or run the next follow-up.`) || !ready()) return;
    return sendChange("reconcile", { id: open.id, revision: open.revision }, open);
  }

  async function sendChange(action, fields, item) {
    // Consume only the affected view. A lost reply is not permission to send again.
    const at = listed;
    const stopping = action === "stop_retry";
    const changingAdmission = action === "hold" || action === "resume";
    const retryNotice = summary => setStatus({ summary, waits: [] });
    const attempt = action === "run" ? { scope: props.scope, ...fields, after: item.after } : null;
    setChanging(true);
    if (stopping) {
      retryNotice(`Stopping retry for Turn ${fields.turn}…`);
      focus(".queue-limits button");
    } else {
      listed = null;
      setDelivery(null);
      setStatus(null);
      if (attempt) props.setRun(attempt);
      setNotice(attempt ? "Starting follow-up…" : changingAdmission ? "Updating future Agent Turns…" : "Updating queue…");
    }
    let uncertain = false, reconciled;
    const fresh = () => live() && version() === at;
    try {
      // Strict JSON: api's default fallback for a truncated body is also {}.
      const ack = await post(action, fields, { reviver: (_, value) => value });
      if (action === "reconcile") {
        if (ack?.turn !== item.turn || typeof ack.completed !== "boolean") throw new Error();
        reconciled = `Delivery closed · Turn ${ack.turn} ${ack.completed ? "completed" : "did not complete"}. Nothing resent.`;
      } else if (!ack || typeof ack !== "object" || Array.isArray(ack) || Object.keys(ack).length) throw new Error();
    } catch (error) {
      uncertain = !error.status || error.status === 408 || error.status >= 500;
      if (!fresh()) return;
      if (stopping && ![401, 403].includes(error.status)) {
        const result = uncertain ? "not confirmed" : "refused";
        return retryNotice(`Stop retry was ${result} for Turn ${fields.turn}. Check limits and retries again.`);
      }
      failure(error, action === "retire" ? "Copied to draft. Removal not confirmed. Refresh the queue before sending."
        : action === "reconcile" ? "Delivery not confirmed. Refresh the queue and inspect the original Turn. Nothing resent."
        : changingAdmission ? "Change not confirmed. Refresh the queue to check future Agent Turns."
        : attempt && uncertain ? "Refresh to see what’s still queued."
        : "Change not confirmed. Check the queue and conversation before trying again.", action === "retire");
      if (changingAdmission || action === "reconcile" || action === "retire") focus("header button");
      else if (uncertain && attempt) focus(".queue-inspect");
      else if (uncertain) props.changed();
      return;
    } finally {
      // A late acknowledgement can retire only its own selection, even after unmount.
      if (attempt && !uncertain) props.setRun(saved => saved === attempt ? null : saved);
      if (live()) setChanging(false);
    }
    if (!fresh()) return;
    if (stopping) return retryNotice(`Retry stopped for Turn ${fields.turn}.`);
    if (changingAdmission) {
      // Neither state is valid at the consumed revision. Only a newer list can enable actions.
      lastAdmission = { revision: fields.agent_revision, held: null };
      focus("header button");
    } else props.changed();
    if (action === "run" || action === "retire") { close(); return; }
    setDraft(null);
    invalidate("Updating queue…");
    const message = {
      edit: "Replacement saved.", move: "Follow-up moved.", drop: "Follow-up dropped.",
      hold: "Hold confirmed.", resume: "Resume confirmed.", reconcile: reconciled,
    }[action];
    onSettled(() => { if (fresh()) void read("list", item, message); });
  }

  return <Portal>
    <dialog class="command-palette followup-queue" ref={dialog} aria-labelledby={id}
      closedby={changing() || dirty() ? "none" : "closerequest"} onCancel={event => { event.preventDefault(); dismiss(); }}>
      <header>
        <div><h1 id={id}>Queue</h1><span>Private browser follow-ups for this Agent</span></div>
        <button type="button" class="quiet" aria-label="Refresh queue" disabled={busy() || editing()} onClick={() => read()}><Icon name="refresh" /></button>
        <button type="button" class="quiet queue-close" autofocus aria-label="Close Queue" disabled={changing()} onClick={dismiss}><Icon name="close" size={18} /></button>
      </header>
      <Show when={!changing() && props.selection}>{item =>
        <section class="queue-actions queue-delivery">
          <h2>Run next · After Turn {item().after} · Revision {item().revision}</h2>
          <button type="button" class="quiet queue-inspect" aria-disabled={String(Boolean(reading()) || editing())}
            onClick={() => read("inspect", item())}>{reading() === "inspect" ? "Checking…" : "Check delivery"}</button>
          <button type="button" class="quiet" aria-label="Dismiss delivery check" disabled={busy()} onClick={() => {
            props.setRun(null); setDelivery(null); focus(".queue-close");
          }}>Dismiss</button>
          <div class="queue-actions">
            <p role="status" aria-label="Run next delivery">
              <Show when={delivery()} fallback="Delivery unconfirmed. Checking won’t run it again.">{receipt => <>
                Current revision {receipt().queue.revision} · {receipt().queue.state}
                <Show when={receipt().queue.turn_id && !deliveredTurn()}> · Turn {receipt().queue.turn_id}</Show>
                <Show when={followupSettlement(props.snapshot, receipt())}>{outcome => <span>{outcome()}</span>}</Show>
              </>}</Show>
            </p>
            <Show when={deliveredTurn()}>{turn =>
              <button type="button" class="quiet" disabled={editing()} onClick={() => {
                const original = deliveredTurn();
                if (!live() || editing() || !original) return;
                close(); props.jump(original);
              }}>Show Turn {turn().id}</button>
            }</Show>
          </div>
        </section>
      }</Show>
      <Show keyed when={unsettled()}>{open =>
        <section class="queue-actions queue-delivery">
          <h2>Unsettled follow-up · After Turn {open.after} · Revision {open.revision}</h2>
          <Show when={open.draft_available}>
            <p>No Turn started. Previewing won’t remove this follow-up.</p>
            <Show when={recovered()} fallback={
              <button type="button" class="quiet" disabled={!canCheck()} onClick={() => read("recover", open)}>Preview unstarted text</button>
            }>{text => <div class="queue-actions">
              <div class="queue-preview" role="region" aria-label="Unstarted follow-up" tabindex="0">{text()}</div>
              <button type="button" class="quiet" disabled={!canCheck()} onClick={() => retire(open)}>Move to draft</button>
            </div>}</Show>
          </Show>
          <Show when={!open.draft_available && !open.turn}>
            <p>{open.accepted ? "Accepted" : "Claimed"} · No verified Turn. Don’t resend until you’ve checked delivery.</p>
          </Show>
          <Show when={open.turn}>
            <p>Turn {open.turn} · Check the recorded result without resending.</p>
            <button type="button" class="quiet" disabled={!canCheck()} onClick={() => reconcile(open)}>Check and close delivery</button>
          </Show>
        </section>
      }</Show>
      <div class="queue-limits">
        <div class="queue-actions">
          <button type="button" class="quiet" aria-disabled={String(!canCheck())}
            onClick={() => read("status")}>Check limits and retries</button>
          <p>{reading() === "status" ? "Checking…" : status()?.checked}</p>
        </div>
        <p role="status" aria-label="Limits and retries">{status()?.summary}</p>
        <Show when={status()?.totals.length}>
          <ul aria-label="Private budget balances">
            <For each={status()?.totals}>{total => <li>{total}</li>}</For>
          </ul>
        </Show>
        <Show when={status()?.waits.length}>
          <p>Stopping a retry won’t cancel a running Turn.</p>
          <ol role="list" aria-label="Retry waits" tabindex="0">
            <For each={status()?.waits}>{wait => <li>
              <div class="queue-actions">
                <h2>{wait.label}</h2>
                <button type="button" class="quiet" disabled={!canCheck()} aria-label={`Stop retry for Turn ${wait.turn}`}
                  onClick={() => stopRetry(wait)}>Stop retry</button>
              </div>
              <p>{wait.detail}</p>
            </li>}</For>
          </ol>
        </Show>
      </div>
      <Show keyed when={admission()}>{state =>
        <section class="queue-limits">
          <div class="queue-actions">
            <h2>Future Agent Turns · {state.held ? "Held" : "Open"}</h2>
            <button type="button" class="quiet" disabled={!canCheck()}
              aria-label={state.held ? "Resume future Agent Turns" : "Hold future Agent Turns"}
              onClick={() => changeAdmission(state)}>{state.held ? "Resume" : "Hold"}</button>
          </div>
          <p>{state.held ? "New prompts and queued follow-ups are on hold. Resume won’t run them."
            : "Hold applies to new prompts and queued follow-ups."}</p>
        </section>
      }</Show>
      <Show when={items().length}>
        <ol role="list" aria-label="Queued follow-ups">
          <For each={items()}>{(item, index) =>
            <li><button type="button" class="quiet queue-row" disabled={busy() || editing()}
              aria-current={preview()?.item === item ? "true" : undefined} onClick={() => read("preview", item)}>
              <span class="queue-number">{index() + 1}</span>
              <span>After Turn {item.after}</span>
              <Show when={item.next}><strong>Next</strong></Show>
              <span class="queue-revision">Revision {item.revision}</span>
              <Icon name="chevronRight" size={13} />
            </button></li>
          }</For>
        </ol>
      </Show>
      <div role="status">{notice() || (!items().length ? "No pending browser follow-ups."
        : !preview() ? "Select a follow-up to preview it." : "")}</div>
      <Show when={editing()} fallback={
        <Show when={preview()}>{value => <div class="queue-detail">
          <div class="queue-actions">
            <h2>Follow-up {position() + 1}</h2>
            <button type="button" class="quiet" disabled={busy() || position() === 0} onClick={() => mutate("move", -1)}>Move up</button>
            <button type="button" class="quiet" disabled={busy() || position() === items().length - 1} onClick={() => mutate("move", 1)}>Move down</button>
          </div>
          <div class="queue-preview" dir="auto" role="region" aria-label={`Follow-up ${position() + 1} preview`} tabindex="0">{value().text}</div>
          <div class="queue-actions">
            <button type="button" class="quiet queue-edit" disabled={busy()} onClick={() => {
              if (!current() || busy()) return;
              setNotice(""); setDraft(value().text); focus("textarea");
            }}>Edit</button>
            <button type="button" class="quiet" disabled={busy()} onClick={copy}>Copy to draft</button>
            <button type="button" class="quiet queue-drop" disabled={busy()} onClick={() => mutate("drop")}>Drop…</button>
            <Show when={runnable()}><button type="button" class="primary" disabled={busy()} onClick={() => mutate("run")}>Run next</button></Show>
          </div>
          <p>Copy keeps the follow-up queued. Drop removes it.</p>
          <Show when={value().item.interrupted}>
            <p>Turn {value().item.after} was interrupted. Check its outcome before reusing this text. This follow-up can’t run.</p>
          </Show>
          <Show when={position() === 0 && !value().item.next && !value().item.interrupted && !admission()?.held}>
            <p>This follow-up isn’t next. Check pending work before running it.</p>
          </Show>
          <Show when={position() === 0 && props.snapshot?.needs_reconciliation}><p>Inspect outstanding effects before running the next follow-up.</p></Show>
        </div>}</Show>
      }>
        <div class="queue-detail">
          <label for={`${id}-edit`}>{preview() ? `Replace follow-up ${position() + 1}` : "Local replacement"}</label>
          <textarea id={`${id}-edit`} rows="4" dir="auto" autocomplete="off" spellcheck={false} value={draft()}
            readOnly={busy() || !preview()} onInput={event => setDraft(event.currentTarget.value)} />
          <Show when={!preview()}><p>Copy your edits before discarding them to refresh.</p></Show>
          <Show when={preview() && !valid()}><p>Enter nonempty text up to 64 KiB without control characters.</p></Show>
          <div class="queue-actions">
            <button type="button" class="quiet" disabled={busy()} onClick={() => {
              setDraft(null); focus(preview() ? ".queue-edit" : "header button");
            }}>{dirty() ? "Discard edits" : "Cancel"}</button>
            <Show when={preview()}><button type="button" class="primary" disabled={busy() || !dirty() || !valid()}
              onClick={() => mutate("edit")}>Save</button></Show>
          </div>
        </div>
      </Show>
    </dialog>
  </Portal>;
}
