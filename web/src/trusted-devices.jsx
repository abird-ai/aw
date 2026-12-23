import { createEffect, createSignal, For, onCleanup, onSettled, Show } from "solid-js";
import { api } from "./api.js";

const devices = "/api/browser/devices";
const cancelCode = invite_id => api("/api/browser/invite/revoke", { trust: true, invite_id });

export function TrustedDevices(props) {
  const [roster, setRoster] = createSignal(null);
  const [invite, setInvite] = createSignal(null);
  const [busy, setBusy] = createSignal(false);
  const [editing, setEditing] = createSignal(null);
  const [error, setError] = createSignal("");
  const [notice, setNotice] = createSignal("");
  const dates = new Intl.DateTimeFormat(undefined, { dateStyle: "medium", timeStyle: "short" });
  let closed = false, request = 0, expiry, codeInput, heading;

  function report(e) {
    if (closed) return;
    if (e.status === 401) props.expired();
    else setError(e.message);
  }

  async function refresh() {
    const ticket = ++request;
    try {
      const next = await api(devices);
      if (closed || ticket !== request) return;
      setRoster(next);
      if (invite() && invite().invite_id !== next.invite_id) {
        clearTimeout(expiry);
        setInvite(null);
        setNotice("");
      }
      if (editing() && !next.devices.some(d => d.id === editing())) setEditing(null);
    } catch (e) {
      if (ticket === request) report(e);
    }
  }
  createEffect(() => props.revision, () => { void refresh(); });
  const activity = setInterval(refresh, 60000);
  onCleanup(() => {
    closed = true;
    clearInterval(activity);
    clearTimeout(expiry);
    // Never cancel another profile's replacement code.
    if (invite()) void cancelCode(invite().invite_id).catch(() => {});
  });

  async function run(action) {
    if (busy()) return;
    setBusy(true);
    setNotice("");
    setError("");
    try {
      await action();
    } catch (e) {
      report(e);
    } finally {
      if (!closed) {
        setBusy(false);
        void refresh();
      }
    }
  }

  async function issue() {
    const result = await api("/api/browser/invite", { trust: true });
    if (closed) return cancelCode(result.invite_id);
    ++request;
    setInvite(result);
    expiry = setTimeout(() => {
      setInvite(null);
      setNotice("Pairing code expired.");
      void refresh();
    }, result.expires_in_seconds * 1000);
    onSettled(() => codeInput?.focus());
  }
  async function copy() {
    try {
      await navigator.clipboard.writeText(invite().code);
      setNotice("Pairing code copied.");
    } catch {
      codeInput?.focus();
      codeInput?.select();
      setNotice("Copy the selected code manually.");
    }
  }
  function revoke(device) {
    if (device.current) {
      const last = roster().devices.length === 1;
      if (!confirm("Forget this browser and sign out all its tabs?" +
        (last ? " Restart aw web on the host to pair again." : ""))) return;
      void run(async () => { await api("/api/logout", {}); location.reload(); });
    } else if (confirm("Revoke owner access for “" + device.name + "” and all its tabs?")) {
      void run(async () => {
        await api(devices, { action: "revoke", id: device.id });
        setNotice("Browser access revoked.");
        heading?.focus();
      });
    }
  }

  return <section class="device-access">
    <div class="device-line">
      <h3 tabindex="-1" ref={el => { heading = el; }}>Trusted browsers</h3>
      <Show when={roster()}><span>{roster().devices.length} of {roster().limit}</span></Show>
    </div>
    <p>Each browser profile gets owner access for 30 days, including conversations, provider settings and enabled tools. Only pair your own private browsers.</p>
    <Show when={roster()} fallback={<button class="quiet" onClick={() => void refresh()}>Refresh devices</button>}>
      <div class="device-pair">
        <Show when={invite() || roster().invite_id} fallback={
          <Show when={roster().devices.length < roster().limit} fallback={<span>Revoke a browser before pairing another.</span>}>
            <button class="primary" disabled={busy()} onClick={() => void run(issue)}>Pair another browser</button>
          </Show>
        }>
          <Show when={invite()} fallback={<p>A one-time pairing code is active in another tab or browser.</p>}>
            <p>Open <strong>{location.origin}</strong> in the other browser and enter this code within five minutes. Keep this panel open until paired.</p>
            <input aria-label="One-time pairing code" ref={el => { codeInput = el; }} readOnly
              value={invite()?.code || ""} onFocus={event => event.currentTarget.select()} />
          </Show>
          <div class="device-actions">
            <Show when={invite()}><button class="quiet" onClick={copy}>Copy code</button></Show>
            <button class="quiet device-danger" disabled={busy()} onClick={() => void run(() =>
              cancelCode(invite()?.invite_id || roster().invite_id))}>Cancel code</button>
          </div>
        </Show>
      </div>
    </Show>
    <Show when={error()}><p role="alert" class="device-danger">{error()}</p></Show>
    <div role="status">{notice()}</div>
    <ul>
      <For each={roster()?.devices.map(d => d.id) || []}>{id => {
        const device = () => roster().devices.find(d => d.id === id);
        let nameInput, rename;
        function edit(open) {
          setEditing(open ? id : null);
          onSettled(() => open ? nameInput?.select() : rename?.focus());
        }
        function save(event) {
          event.preventDefault();
          const name = nameInput.value.trim();
          void run(async () => {
            await api(devices, { action: "rename", id, name });
            edit(false);
            setNotice("Browser renamed.");
          });
        }
        return <li class="device-line">
          <div>
            <strong><bdi>{device().name}</bdi></strong>
            <Show when={device().current}><span class="device-current">This browser</span></Show>
            <div class="device-times">
              <span>Last active {dates.format(device().last_active * 1000)}</span>
              <span>Expires {dates.format(device().expires * 1000)}</span>
            </div>
          </div>
          <Show when={editing() === id} fallback={
            <div class="device-actions">
              <button class="quiet" disabled={busy()} ref={el => { rename = el; }} onClick={() => edit(true)}>Rename</button>
              <button class="quiet device-danger" disabled={busy()} onClick={() => revoke(device())}>
                {device().current ? "Forget this browser" : "Revoke"}
              </button>
            </div>
          }>
            <form class="device-actions" onSubmit={save}>
              <label class="field">
                <span>Browser name</span>
                <input ref={el => { nameInput = el; }} value={device().name} autocomplete="off" required maxlength="64" />
              </label>
              <button class="primary" disabled={busy()} type="submit">Save name</button>
              <button class="quiet" disabled={busy()} type="button" onClick={() => edit(false)}>Cancel</button>
            </form>
          </Show>
        </li>;
      }}</For>
    </ul>
  </section>;
}
