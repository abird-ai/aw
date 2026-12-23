import { randomUUID } from "../model.js";
import { createEffect, createMemo, createSignal, For, onCleanup, onSettled, Show } from "solid-js";

function valueOf(value) {
  return typeof value === "function" ? value() : value;
}

function terminalRunStyle(style = {}) {
  const safe = value => /^#[0-9a-f]{6}$/iu.test(String(value || "")) ? value : undefined;
  return {
    color: safe(style.fg),
    "background-color": safe(style.bg),
    "font-weight": style.bold ? "700" : undefined,
    opacity: style.dim ? ".68" : undefined,
    "font-style": style.italic ? "italic" : undefined,
    "text-decoration": style.underline ? "underline" : undefined,
  };
}

function shortTerminalLabel(terminal) {
  const root = String(terminal?.root || "").replace(/\/+$/u, "");
  const name = root.split("/").filter(Boolean).at(-1);
  const suffix = String(terminal?.id || "").slice(-6);
  return name ? `${name} · ${suffix}` : suffix || "terminal";
}

export function TerminalTile(props) {
  const terminal = createMemo(() => valueOf(props.terminal) || null);
  const terminalId = createMemo(() => terminal()?.id || "");
  const active = () => Boolean(valueOf(props.active));
  const [screen, setScreen] = createSignal(null);
  const [lease, setLease] = createSignal(null);
  const [controlNotice, setControlNotice] = createSignal("");
  const [error, setError] = createSignal("");
  const [busy, setBusy] = createSignal(false);
  const [stopArmed, setStopArmed] = createSignal(false);
  const clientId = "webterm_" + randomUUID().replaceAll("-", "");
  let polling;
  let inputQueue = Promise.resolve();
  let reading = false, disposed = false;
  const unknownInput = "Input outcome unknown. No input retried. Inspect the terminal before taking input.";
  const current = (id, control) => !disposed && terminalId() === id && lease() === control;

  const controlled = () => Boolean(lease());
  const maximized = () => Boolean(valueOf(props.maximized));

  async function request(body) {
    return props.request(body);
  }

  async function releaseExact(id, token) {
    if (!id || !token) return;
    try {
      await request({ op: "terminal_release", terminal_id: id, client_id: clientId, lease: token });
    } catch {}
  }

  async function release() {
    const id = terminalId(), control = lease();
    setLease(null);
    await releaseExact(id, control?.token);
  }

  async function refreshScreen() {
    const id = terminalId();
    if (!id || (!active() && !controlled())) return;
    if (reading || disposed) return;
    const control = lease();
    reading = true;
    try {
      const value = await request({
        op: "terminal_screen", terminal_id: id, scrollback: 0,
        ...(control ? { client_id: clientId, lease: control.token } : {}),
      });
      if (current(id, control)) { setScreen(value); setError(""); }
    } catch (cause) {
      if (!current(id, control)) return;
      setScreen(null);
      if (control) {
        setLease(null);
        setControlNotice(control.sending ? unknownInput : cause.status === 409 ? "Input lease no longer current. Inspect the terminal before taking input."
          : "Input control unconfirmed. Inspect the terminal before taking input.");
      } else { setError(cause.message || "Terminal screen unavailable."); }
    } finally { reading = false; }
  }

  async function claim() {
    const id = terminalId();
    if (!id || busy() || controlled()) return;
    setBusy(true);
    try {
      const result = await request({ op: "terminal_claim", terminal_id: id, client_id: clientId });
      if (!current(id, null)) {
        await releaseExact(id, result.lease);
        return;
      }
      // A fresh user claim can reconcile the same server token. Its queued
      // work still belongs to a new local lifetime and authoritative sequence.
      setLease({ token: result.lease, next: result.next_sequence, sending: false });
      setControlNotice("");
      setError("");
      onSettled(() => { if (terminalId() === id && !disposed) void refreshScreen(); });
    } catch (cause) {
      if (current(id, null)) setError(cause.message || "Input claim unconfirmed; inspect before retrying.");
    } finally {
      setBusy(false);
    }
  }

  function queueInput(input) {
    const id = terminalId(), control = lease();
    if (!id || !control) return;
    inputQueue = inputQueue.then(async () => {
      if (!current(id, control)) return;
      const sequence = control.next;
      control.sending = true;
      try {
        const result = await request({ op: "terminal_input", terminal_id: id, client_id: clientId,
          lease: control.token, sequence, input });
        if (!current(id, control)) return;
        if (result.accepted_sequence !== sequence || result.replayed !== false) throw new Error("Unexpected input acknowledgment");
        control.next++;
      } catch {
        if (!current(id, control)) return;
        setLease(null);
        setControlNotice(unknownInput);
        return;
      } finally { control.sending = false; }
      await refreshScreen();
    });
  }

  function onKeyDown(event) {
    if (!controlled() || event.isComposing) return;
    let input;
    if (event.key.length === 1 && !event.ctrlKey && !event.altKey) {
      input = { kind: "text", text: event.key };
    } else if (["Enter","Tab","Backspace","Escape","ArrowUp","ArrowDown","ArrowLeft","ArrowRight",
      "Home","End","Delete","Insert","PageUp","PageDown"].includes(event.key)
      || /^F\d{1,2}$/u.test(event.key)
      || (event.key.length === 1 && (event.ctrlKey || event.altKey))) {
      input = { kind: "key", key: event.key, ctrl: event.ctrlKey, alt: event.altKey, shift: event.shiftKey };
    }
    if (!input) return;
    event.preventDefault();
    event.stopPropagation();
    queueInput(input);
  }

  function onPaste(event) {
    if (!controlled()) return;
    const text = event.clipboardData?.getData("text") || "";
    if (!text) return;
    event.preventDefault();
    event.stopPropagation();
    queueInput({ kind: "paste", text });
  }

  async function stopTerminal() {
    const id = terminalId();
    if (!id || busy()) return;
    if (!stopArmed()) {
      setStopArmed(true);
      setTimeout(() => setStopArmed(false), 3000);
      return;
    }
    setStopArmed(false);
    setBusy(true);
    try {
      await release();
      await request({ op: "terminal_stop", terminal_id: id, confirmed: true });
      props.onStopped?.(id);
    } catch (cause) {
      setError(cause.message || "Terminal stop failed.");
    } finally {
      setBusy(false);
    }
  }

  createEffect(terminalId, (id, previous) => {
    if (previous && previous !== id) {
      const control = lease();
      setLease(null);
      void releaseExact(previous, control?.token);
    }
    setScreen(null);
    setControlNotice("");
    setError("");
    setStopArmed(false);
    if (id && active()) queueMicrotask(() => void refreshScreen());
  });

  createEffect(controlled, value => { props.onControlChange?.(value); });

  createEffect(() => (active() || controlled()) && terminalId(), id => {
    if (id) queueMicrotask(() => void refreshScreen());
  });

  onSettled(() => {
    polling = setInterval(() => {
      if ((active() || controlled()) && terminalId()) void refreshScreen();
    }, 750);
  });
  onCleanup(() => {
    disposed = true;
    clearInterval(polling);
    void release();
  });

  return (
    <div class={"terminal-tile " + (controlled() ? "controlled" : "viewer")}>
      <Show when={props.pane}>
        <div class="pane-bar terminal-pane-bar">
          <span><span class="terminal-status-dot" />{props.title?.() || shortTerminalLabel(terminal())}</span>
          <span class="terminal-pane-meta">{terminal()?.site || "local"} · {controlled() ? "owner" : "viewer"}</span>
          <button class="pane-icon" type="button" onClick={() => props.toggleMax?.()}
            aria-label={maximized() ? "Restore terminal pane" : "Maximize terminal pane"}
            title={maximized() ? "Restore" : "Maximize"}>
            <span aria-hidden="true">{maximized() ? "❐" : "⛶"}</span>
          </button>
        </div>
      </Show>
      <div class="terminal-toolbar">
        <span class="terminal-runtime-status">{terminal()?.status || "terminal"}</span>
        <Show when={controlled()} fallback={
          <button class="quiet" type="button" disabled={busy()} onClick={() => void claim()}>Take input</button>
        }>
          <button class="quiet" type="button" onClick={() => void release()}>Release input</button>
        </Show>
        <button class={"quiet terminal-stop " + (stopArmed() ? "armed" : "")} type="button"
          disabled={!terminalId() || busy()} onClick={() => void stopTerminal()}>
          {stopArmed() ? "Confirm stop" : "Stop"}
        </button>
        <Show when={!props.pane}>
          <span class="terminal-owner-state">{controlled() ? "input owner · browser" : "viewer"}</span>
        </Show>
      </div>
      <Show when={controlNotice()}><div class="terminal-notice" role="status">{controlNotice()}</div></Show>
      <Show when={error()}><div class="terminal-notice">{error()}</div></Show>
      <div class={"terminal-screen " + (controlled() ? "controlled" : "viewer")}
        tabindex={terminalId() ? 0 : -1}
        aria-label={controlled() ? "Terminal input" : "Read-only terminal screen"}
        onKeyDown={onKeyDown} onPaste={onPaste}>
        <Show when={screen()} fallback={<div class="terminal-placeholder">No terminal screen yet.</div>}>
          <For each={screen()?.lines || []}>{runs =>
            <div class="terminal-line"><For each={runs}>{run =>
              <span style={terminalRunStyle(run.style)}>{run.text}</span>
            }</For></div>
          }</For>
        </Show>
      </div>
    </div>
  );
}

function useTerminalInventory(props) {
  const [terminals, setTerminals] = createSignal([]);
  const [error, setError] = createSignal("");
  const [busy, setBusy] = createSignal(false);
  const active = () => Boolean(valueOf(props.active));
  const enabled = () => Boolean(valueOf(props.enabled));
  let polling;

  async function request(body) {
    return props.request(body);
  }

  async function load() {
    if (!enabled()) return [];
    try {
      const result = await request({ op: "terminals" });
      const list = Array.isArray(result) ? result : [];
      setTerminals(list);
      setError("");
      return list;
    } catch (cause) {
      setError(cause.message || "Terminal list unavailable.");
      return terminals();
    }
  }

  async function start() {
    if (!enabled() || busy()) return null;
    setBusy(true);
    setError("");
    try {
      const result = await request({
        op: "terminal_start",
        request_id: "webterm_" + randomUUID().replaceAll("-", ""),
        context: "root",
        confirmed: true,
        rows: 18,
        cols: 100,
      });
      await load();
      return result.terminal_id || null;
    } catch (cause) {
      setError(cause.message || "Terminal launch failed.");
      return null;
    } finally {
      setBusy(false);
    }
  }

  createEffect(() => [enabled(), active()], ([allowed, visible]) => {
    if (!allowed) {
      setTerminals([]);
      setError("");
      return;
    }
    if (visible) queueMicrotask(() => void load());
  });

  onSettled(() => {
    polling = setInterval(() => {
      if (enabled() && active()) void load();
    }, 1000);
  });
  onCleanup(() => clearInterval(polling));

  return { terminals, error, busy, load, start, active, enabled };
}

export function TerminalPane(props) {
  const inventory = useTerminalInventory(props);
  const [terminalId, setTerminalId] = createSignal("");
  const [controlled, setControlled] = createSignal(false);
  const selected = createMemo(() => inventory.terminals().find(item => item.id === terminalId()) || null);

  createEffect(() => [inventory.terminals(), terminalId()], ([list, current]) => {
    if (!current || !list.some(item => item.id === current)) setTerminalId(list[0]?.id || "");
  });

  async function start() {
    const id = await inventory.start();
    if (id) setTerminalId(id);
  }

  return (
    <div class="review-terminal-content">
      <Show when={inventory.enabled()} fallback={
        <div class="terminal-unavailable">
          <strong>PTY unavailable in this browser</strong>
          <span>Start the local owner with <code>--web-allow-terminals</code> to expose real browser terminal custody. No fake shell is rendered.</span>
        </div>
      }>
        <div class="terminal-selector-row">
          <Show when={inventory.terminals().length} fallback={
            <button class="quiet terminal-start" type="button" disabled={inventory.busy()} onClick={() => void start()}>
              {inventory.busy() ? "Starting…" : "Start terminal"}
            </button>
          }>
            <select aria-label="Terminal" value={terminalId()} disabled={controlled()}
              title={controlled() ? "Release input before switching terminals" : "Choose retained terminal"}
              onChange={event => setTerminalId(event.currentTarget.value)}>
              <For each={inventory.terminals()}>{item =>
                <option value={item.id}>{item.status} · {shortTerminalLabel(item)}</option>
              }</For>
            </select>
          </Show>
        </div>
        <Show when={inventory.error()}><div class="terminal-notice">{inventory.error()}</div></Show>
        <Show when={selected()} fallback={<div class="terminal-placeholder">No retained terminal.</div>}>
          <TerminalTile terminal={selected} active={inventory.active} request={props.request}
            onControlChange={setControlled}
            onStopped={() => { setControlled(false); void inventory.load(); }} />
        </Show>
      </Show>
    </div>
  );
}

export function TerminalGrid(props) {
  const inventory = useTerminalInventory(props);
  const [maximizedId, setMaximizedId] = createSignal(null);
  const active = () => inventory.active();

  createEffect(() => [inventory.terminals(), maximizedId()], ([list, id]) => {
    if (id && !list.some(item => item.id === id)) setMaximizedId(null);
  });

  async function start() {
    await inventory.start();
  }

  return (
    <div class="terminals-layout" hidden={!active()}>
      <Show when={inventory.enabled()} fallback={
        <div class="terminal-unavailable">
          <strong>PTY unavailable in this browser</strong>
          <span>Local terminals require <code>--web-allow-terminals</code> on the owner.</span>
        </div>
      }>
        <Show when={inventory.error()}><div class="terminal-notice">{inventory.error()}</div></Show>
        <div class={["terminals-grid", {
          "one-terminal": inventory.terminals().length === 1,
          "two-terminals": inventory.terminals().length === 2,
          "max-terminal": Boolean(maximizedId()),
        }]}>
          <For each={inventory.terminals().map(item => item.id)}>
            {id => {
              const terminal = createMemo(() => inventory.terminals().find(item => item.id === id) || null);
              const maximized = () => maximizedId() === id;
              return (
                <section class="terminals-tile" hidden={Boolean(maximizedId()) && !maximized()}>
                  <TerminalTile pane terminal={terminal}
                    title={() => shortTerminalLabel(terminal())}
                    active={() => active() && (!maximizedId() || maximized())}
                    request={props.request}
                    maximized={maximized}
                    toggleMax={() => setMaximizedId(maximized() ? null : id)}
                    onStopped={() => void inventory.load()} />
                </section>
              );
            }}
          </For>
          <Show when={!inventory.terminals().length}>
            <div class="terminals-empty">
              <strong>No local terminals</strong>
              <span>Start a shell on the local owner. Closing this tab leaves the shell running.</span>
              <button class="quiet terminals-start" type="button" disabled={inventory.busy()} onClick={() => void start()}>
                {inventory.busy() ? "Starting…" : "Start terminal"}
              </button>
            </div>
          </Show>
        </div>
        <Show when={inventory.terminals().length > 0 && inventory.terminals().length < 4 && !maximizedId()}>
          <button class="terminals-add" type="button" disabled={inventory.busy()} onClick={() => void start()}>
            <span aria-hidden="true">＋</span> Terminal
          </button>
        </Show>
      </Show>
    </div>
  );
}
