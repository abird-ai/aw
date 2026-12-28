// Read-only File/immutable Git Review cross-window handoff. The server ticket
// is correlation, not a capability. Receiver independently authenticates and
// reads the exact retained source before accepting. No plaintext or grants
// cross browser windows in a message or ticket.
import { boundedPresentation, documentFingerprint } from "./document-presentation.js";
const ticketSyntax = /^[a-f0-9]{64}$/u;
const opaqueIdSyntax = /^[A-Za-z0-9_-]{1,128}$/u;
const agentIdSyntax = /^[A-Za-z0-9_.:/@-]{1,128}$/u;
const MAX_WAIT_MS = 90_000;
const token = value => typeof value === "string" && ticketSyntax.test(value);
const envelope = ({ window_id, window_proof }, ticket) => Object.freeze({ window_id, window_proof, ticket });
const waitMs = (ms = MAX_WAIT_MS) => Number.isSafeInteger(ms) && ms > 0 ? Math.min(ms, MAX_WAIT_MS) : 0;
const remaining = move => Math.min(move.until - Date.now(), move.deadline - performance.now());
const exactReply = (reply, id) => reply?.document_id === id && Object.keys(reply).length === 2;

// One in-memory origin per controller. Only an ambiguous Release retains the
// envelope. Status can inspect it, never resume the handshake or close a tab.
function createDockSender({
  api, route, sleep, timeoutMs, onProgress, onLinkReady, onRecovery, current, close, popup, navigate, makeLink,
}) {
  let active = null;
  // Reading an Agent view can synchronously expire it and clear the origin.
  const matches = (move, inspecting = false) => active === move
    && move.original.has(current(move.documentId, move.owner, inspecting)) && active === move;
  function finish(move) {
    if (move.external) onLinkReady(move.documentId, null);
    onProgress(move.documentId, false);
  }
  function forgetProof(move) {
    clearTimeout(move.timer);
    move.body = null;
    move.check?.abort();
    move.check = null;
  }
  function reset() {
    const move = active;
    active = null;
    if (!move) return;
    if (!move.state) return finish(move);
    forgetProof(move);
    onRecovery(null);
  }
  function publish(move, state) {
    move.state = state;
    if (state === "released" || state === "unavailable") forgetProof(move);
    onRecovery({ documentId: move.documentId, state, checking: Boolean(move.check) });
  }
  function revalidate() {
    const move = active;
    if (!move?.state) return;
    if (!matches(move, true)) {
      if (active === move) reset();
    } else if (move.body && remaining(move) <= 0) publish(move, "unavailable");
  }
  function remember(move, body) {
    move.body = body;
    const left = remaining(move);
    if (left <= 0) return publish(move, "unavailable");
    move.timer = setTimeout(() => {
      if (active === move && move.body) publish(move, "unavailable");
    }, left);
    publish(move, "unknown");
  }
  async function checkRelease(documentId) {
    revalidate();
    const move = active;
    if (!move?.body || move.documentId !== documentId || move.check) return null;
    const check = new AbortController();
    move.check = check;
    let state = "unknown";
    try {
      const request = api(route + "/status", move.body, Math.min(15_000, remaining(move)), { signal: check.signal });
      if (active === move) publish(move, move.state);
      const result = await request;
      if (exactReply(result, documentId)) {
        if (result.state === "released") state = "released";
        else if (["prepared", "confirming", "accepted"].includes(result.state)) state = "pending";
        else if (["revoked", "declined", "unavailable", "receiver_unavailable"].includes(result.state)) state = "unavailable";
      }
    } catch (error) {
      if ([401, 403, 404, 410].includes(error?.status)) state = "unavailable";
    }
    revalidate();
    if (active !== move || move.check !== check) return null;
    move.check = null;
    publish(move, state);
    return state;
  }

  async function transfer({ documentId, original, owner, external, captured, fields, action = "prepare" }) {
    if (active && !active.state) throw new Error("Another handoff is in progress.");
    const nextWindow = external ? null : popup(); // Only from the direct click.
    if (!external && !nextWindow) throw new Error("The browser blocked the new window. Allow pop-ups for the local owner.");
    reset();
    // Don't keep the document, transcript, presentation or popup alive for a lookup.
    const move = { documentId, original: new WeakSet([original]), owner, external };
    active = move;
    let body, navigated = false, attempted = false, requestedConfirmation = false;
    onProgress(documentId, true);
    try {
      const presentation = captured ? boundedPresentation(original.kind, {
        ...captured, version: 1, fingerprint: await documentFingerprint(original.kind, original.data),
      }) : null;
      if (!matches(move)) throw new Error("The original view changed during handoff.");
      // Start both bounds before dispatch, not after a delayed response or a status check.
      const started = Date.now(), clock = performance.now();
      const origin = await api(route + "/register", {});
      if (!matches(move) || !token(origin?.window_id) || !token(origin.window_proof)) {
        throw new Error("Source changed before handoff preparation.");
      }
      const windowMs = Math.min(waitMs(timeoutMs), waitMs(origin.expires_in_ms));
      if (Date.now() - started >= windowMs || performance.now() - clock >= windowMs) throw new Error("Handoff expired.");
      const prepared = await api(route + "/" + action, {
        window_id: origin.window_id, window_proof: origin.window_proof, document_id: documentId,
        ...fields(origin), ...(presentation ? { presentation } : {}),
      });
      if (!token(prepared?.ticket)) throw new Error("Invalid owner handoff identity.");
      body = envelope(origin, prepared.ticket);
      const ttl = Math.min(windowMs, waitMs(prepared.expires_in_ms));
      move.until = started + ttl;
      move.deadline = clock + ttl;
      if (!matches(move) || remaining(move) <= 0) throw new Error("Original view changed or handoff expired.");
      if (external) onLinkReady(documentId, makeLink(body.ticket));
      else navigate(nextWindow, body.ticket);
      navigated = true;
      const waiting = () => matches(move) && remaining(move) > 0 && !nextWindow?.closed;
      while (waiting()) {
        const result = await api(route + "/status", body);
        if (!waiting()) break;
        if (!exactReply(result, documentId)) throw new Error("Handoff target changed.");
        if (result.state === "accepted") {
          attempted = true;
          try {
            const outcome = await api(route + "/release", body);
            if (!exactReply(outcome, documentId) || outcome.state !== "released") throw new Error();
          } catch (error) {
            if ([400, 401, 403, 404, 409, 410].includes(error?.status)) {
              throw new Error("Handoff release unavailable. The original view was not closed.");
            }
            const releaseUnknown = matches(move, true);
            if (releaseUnknown) remember(move, body);
            throw Object.assign(new Error("Handoff release response lost or invalid. The original view was not closed."), { releaseUnknown });
          }
          if (!matches(move)) return false;
          if (remaining(move) <= 0) {
            publish(move, "unavailable");
            return false;
          }
          if (nextWindow?.closed) {
            publish(move, "released");
            return false;
          }
          close(documentId);
          return true;
        }
        if (result.state === "confirming" && !requestedConfirmation) {
          const acknowledgement = await api(route + "/confirm", body);
          if (acknowledgement.state !== "confirming") throw new Error("Handoff confirmation was rejected.");
          requestedConfirmation = true;
        } else if (result.state === "revoked") {
          throw Object.assign(new Error("The delegated handoff was revoked."), { status: 403 });
        } else if (!["prepared", "confirming"].includes(result.state)) break;
        await sleep(250);
      }
      throw new Error("Handoff not accepted; the original read-only document remains open.");
    } catch (error) {
      if (!attempted && body && active === move) {
        try { await api(route + "/cancel", body); } catch {}
      }
      if (!navigated) {
        try { nextWindow?.close?.(); } catch { /* already closed */ }
      }
      throw error;
    } finally {
      if (active === move) {
        if (!move.state) active = null;
        finish(move);
      }
    }
  }
  function dismissRelease() {
    if (active?.state) reset();
  }
  return { transfer, reset, recovery: { checkRelease, revalidate, dismissRelease } };
}

// A matching path or branch isn't evidence that the accepting renderer is
// still displaying the same read. Recheck after each asynchronous boundary.
async function confirmReceiver(api, route, body, live, sleep) {
  while (live()) {
    const state = await api(route + "/heartbeat", body);
    if (!live()) break;
    if (state.state === "released") return true;
    if (!["confirming", "accepted"].includes(state.state)) break;
    await sleep(250);
  }
  return false;
}

export function takeDocumentDockTicket(location, history) {
  if (!location?.hash?.startsWith("#aw-dock=")) return null;
  const ticket = location.hash.slice("#aw-dock=".length);
  history.replaceState(null, "", location.pathname + location.search);
  return ticketSyntax.test(ticket) ? ticket : null;
}

export function createDocumentDocking({
  api, views, currentOwner, select, close, popup,
  sleep = ms => new Promise(resolve => setTimeout(resolve, ms)),
  timeoutMs = MAX_WAIT_MS, onProgress = () => {}, isRendered = () => true,
  retireWindow = () => {}, onLinkReady = () => {}, onRecovery = () => {},
  makeLink = ticket => new URL("#aw-dock=" + ticket, location.href).href,
  capture = () => null, restore = async () => true,
  navigate = (window, ticket) => {
    window.opener = null;
    window.location.replace(new URL("#aw-dock=" + ticket, location.href).href);
  },
}) {
  if ([api, currentOwner, select, close, popup, sleep, onProgress, isRendered, capture, restore, retireWindow, onLinkReady, onRecovery, makeLink, navigate]
    .some(callback => typeof callback !== "function")) throw new Error("Read-only document docking needs original-browser callbacks.");
  let disposed = false;
  let staged = null;
  let receivingWindow = null, lifetime = {};
  // A pagehide message is best effort. The origin's fresh ACK requirement
  // remains the real gate even when browsers omit unload networking.
  function retire() {
    if (receivingWindow) retireWindow(receivingWindow);
    reset();
  }
  function reset() {
    lifetime = {};
    receivingWindow = staged = null;
    sender.reset();
  }
  // Called on the real button's pointerdown before browser focus moves away
  // from Find/the editor. Keyboard actions capture at send as a fallback.
  function stage(documentId) {
    staged = { documentId, snapshot: capture(documentId), createdAt: Date.now() };
  }
  function cancelStage(documentId) {
    if (staged?.documentId === documentId) staged = null;
  }
  const ownerMatches = expected => {
    const now = currentOwner();
    return !disposed && now?.source_id === expected.source_id
      && now?.owner_epoch === expected.owner_epoch
      && (expected.kind === "review" || now?.scope_id === expected.scope_id);
  };
  const sender = createDockSender({
    api, route: "/api/dock", sleep, timeoutMs, onProgress, onLinkReady, onRecovery, close, popup, navigate, makeLink,
    current: (id, owner) => ownerMatches(owner) && views.getDocument(id),
  });

  async function send(documentId, { external = false } = {}) {
    const document = views.getDocument(documentId);
    const source = currentOwner();
    const kind = document?.kind;
    const target = document?.target;
    const exactResource = kind === "file" ? target?.path : target?.review_id;
    if (disposed || !source || !["file", "review"].includes(kind) || !document.data || document.unavailable
      || document.delegated || document.remoteTargetId || document.pending || document.error || !target || typeof exactResource !== "string"
      || (kind === "review" && (!opaqueIdSyntax.test(exactResource)
        || document.data.kind !== "review" || document.data.id !== exactResource))
      || !ownerMatches({
        ...source, kind, source_id: target.source_id, scope_id: target.scope_id,
      })) throw new Error("Only a currently authorized, loaded File or immutable Review can move to another window.");
    // A pointer press can be cancelled before click. Never reuse a stale
    // captured Find/caret from a previous gesture or different document.
    const captured = staged?.documentId === documentId
      && Date.now() - staged.createdAt <= 2000
      ? staged.snapshot : capture(documentId);
    staged = null;
    const { source_id, scope_id, owner_epoch } = source;
    return sender.transfer({
      documentId, original: document, owner: { source_id, scope_id, owner_epoch }, external, captured,
      action: kind === "file" ? "prepare" : "prepare-review",
      fields(origin) {
        if (origin.source_id !== source_id || origin.scope_id !== scope_id || origin.owner_epoch !== owner_epoch) {
          throw new Error("Source changed before handoff preparation.");
        }
        return { owner_epoch, source_id, scope_id: target.scope_id,
          ...(kind === "file" ? { path: exactResource } : { review_id: exactResource }) };
      },
    });
  }

  async function receive(ticket) {
    if (disposed || !ticketSyntax.test(ticket)) throw new Error("Invalid read-only document docking invitation.");
    const page = lifetime;
    const receiver = await api("/api/dock/register", {});
    if (page !== lifetime) throw new Error("Receiving window changed.");
    const body = envelope(receiver, ticket);
    receivingWindow = body;
    let containerId, documentId, acceptanceAttempted = false;
    try {
      const description = await api("/api/dock/inspect", body);
      const kind = description.kind;
      const resourceKey = kind === "file" ? "path" : "review_id";
      if (receivingWindow !== body || !["file", "review"].includes(kind)
        || !ownerMatches(description)
        || description.source_id !== receiver.source_id
        || description.owner_epoch !== receiver.owner_epoch
        || !opaqueIdSyntax.test(description.scope_id)
        || (kind === "file" && description.scope_id !== receiver.scope_id)
        || (kind === "review" && !opaqueIdSyntax.test(description.review_id))
        || typeof description[resourceKey] !== "string") {
        throw new Error("The original File or Review scope is unavailable in this window.");
      }
      // A Review's original retained Git scope can differ from the default
      // navigator. Do not install it as a general worktree or Files grant.
      containerId = views.openContainer(kind === "file" ? "files" : "git");
      documentId = kind === "file"
        ? views.openFile(containerId, description.path)
        : views.openRetainedReview(containerId, {
            source_id: description.source_id,
            scope_id: description.scope_id,
            review_id: description.review_id,
          });
      select(containerId, documentId, kind);
      const until = Date.now() + waitMs(timeoutMs);
      while (Date.now() < until && receivingWindow === body && ownerMatches(description)) {
        const item = views.getDocument(documentId);
        if (!item || item.target.source_id !== description.source_id
          || item.target.scope_id !== description.scope_id
          || item.target[resourceKey] !== description[resourceKey]
          || item.unavailable || item.error) break;
        // The new browser performs its own authorized read and renders the
        // result before asking the owner to accept the transfer.
        if (!item.pending && item.data && isRendered(documentId)) {
          if (description.presentation) {
            const presentation = boundedPresentation(kind, description.presentation);
            const fingerprint = await documentFingerprint(kind, item.data);
            if (fingerprint !== presentation.fingerprint) {
              throw new Error("The source content changed during handoff; refresh the original document and retry.");
            }
            if (!await restore(documentId, presentation)) {
              throw new Error("Receiving editor is no longer available to restore.");
            }
          }
          const live = () => receivingWindow === body && Date.now() < until && ownerMatches(description)
            && views.getDocument(documentId) === item && isRendered(documentId);
          if (!live()) throw new Error("Receiving document changed before acceptance.");
          acceptanceAttempted = true;
          const result = await api("/api/dock/accept", body);
          if (result.state !== "accepted") {
            const error = new Error("The owner did not accept this view.");
            error.status = 409;
            throw error;
          }
          if (await confirmReceiver(api, "/api/dock", body, live, sleep)) {
            receivingWindow = null;
            return { containerId, documentId };
          }
          throw new Error("Handoff release was not confirmed; read-only receiver remains inspectable.");
        }
        await sleep(120);
      }
      throw new Error("Receiving read-only document failed authorization or timed out; origin retains its view.");
    } catch (error) {
      // A *known* authorization/expiry/conflict denial scrubs plaintext
      // immediately, even after a successful earlier File read. Only a lost
      // response or 5xx after the acceptance request is truly uncertain.
      const knownFailure = Number.isInteger(error?.status)
        && error.status >= 400 && error.status < 500;
      if (!acceptanceAttempted || knownFailure) {
        if (documentId) views.closeDocument(documentId);
        if (containerId) views.closeContainer(containerId);
        if (receivingWindow === body) {
          receivingWindow = null;
          try { await api("/api/dock/decline", body); } catch {}
        }
      }
      // An unknown acceptance response may already have committed on the
      // owner. Keep its read-only, independently authorized view, never claim
      // success or retry the ticket as a new operation.
      throw error;
    }
  }

  return Object.freeze({
    stage, cancelStage, send, receive, retire, reset, ...sender.recovery,
    dispose() { retire(); disposed = true; },
  });
}

const surfaceDockPrefix = "#aw-surface-dock=";

export function takeDelegatedSurfaceDockTicket(location, history) {
  if (!location?.hash?.startsWith(surfaceDockPrefix)) return null;
  const ticket = location.hash.slice(surfaceDockPrefix.length);
  history.replaceState(null, "", location.pathname + location.search);
  return ticketSyntax.test(ticket) ? ticket : null;
}

export function createDelegatedSurfaceDocking({
  api, views,
  sleep = ms => new Promise(resolve => setTimeout(resolve, ms)),
  timeoutMs = MAX_WAIT_MS, onProgress = () => {}, onLinkReady = () => {},
  onReceiveDocument = () => {}, isRendered = () => true, onRecovery = () => {},
  capture = () => null, restore = async () => true,
  makeLink = ticket => new URL(surfaceDockPrefix + ticket, location.href).href,
}) {
  if (typeof api !== "function" || !views
    || !["getDocument", "openDelegatedDocument", "refreshDocument", "closeDocument"]
      .every(name => typeof views[name] === "function")
    || [sleep, onProgress, onLinkReady, onRecovery, onReceiveDocument, isRendered, capture, restore, makeLink]
      .some(callback => typeof callback !== "function")) {
    throw new Error("Delegated File/Review docking needs the read-only document owner.");
  }
  let disposed = false;
  let staged = null;
  function stage(documentId, { preserveFocus = false } = {}) {
    let snapshot = capture(documentId);
    if (preserveFocus && snapshot?.focus === "none" && staged?.documentId === documentId
      && Date.now() - staged.createdAt <= 60_000
      && staged.snapshot?.focus && staged.snapshot.focus !== "none") {
      snapshot = { ...snapshot, focus: staged.snapshot.focus };
    }
    staged = { documentId, snapshot, createdAt: Date.now() };
  }
  function cancelStage(documentId) {
    if (staged?.documentId === documentId) staged = null;
  }
  let lifetime = {};
  const sender = createDockSender({
    api, route: "/api/dock/surface", sleep, timeoutMs, onProgress, onLinkReady, onRecovery, makeLink,
    current: id => views.getDocument(id), close: id => views.closeDocument(id),
  });
  function reset() {
    lifetime = {};
    staged = null;
    sender.reset();
  }
  const validPath = value => typeof value === "string" && value.length > 0 && value.length <= 4096
    && !value.startsWith("/") && !value.includes("\\") && !/[\u0000-\u001f\u007f-\u009f]/u.test(value)
    && value.split("/").every(part => part && part !== "." && part !== "..");
  const exactTarget = document => {
    if (!document || document.delegated || document.remoteTargetId || !["file", "review"].includes(document.kind)
      || !document.data || document.pending || document.unavailable || document.error
      || !document.target || !opaqueIdSyntax.test(document.target.source_id)
      || !opaqueIdSyntax.test(document.target.scope_id)) return null;
    if (document.kind === "file") {
      return validPath(document.target.path) && document.data.path === document.target.path
        ? { source_id: document.target.source_id, scope_id: document.target.scope_id, path: document.target.path }
        : null;
    }
    return opaqueIdSyntax.test(document.target.review_id)
      && document.data.kind === "review" && document.data.id === document.target.review_id
      ? { source_id: document.target.source_id, scope_id: document.target.scope_id, review_id: document.target.review_id }
      : null;
  };
  const sameTarget = (left, right, kind) => left && right
    && left.source_id === right.source_id && left.scope_id === right.scope_id
    && (kind === "file" ? left.path === right.path : left.review_id === right.review_id);

  async function send(documentId, recipientId) {
    const initial = views.getDocument(documentId);
    const target = exactTarget(initial);
    if (disposed || !target || !opaqueIdSyntax.test(recipientId)) {
      throw new Error("Only a loaded owner File or immutable Review can be delegated.");
    }
    const kind = initial.kind;
    const captured = staged?.documentId === documentId
      && Date.now() - staged.createdAt <= 2000
      ? staged.snapshot : capture(documentId);
    staged = null;
    return sender.transfer({
      documentId, original: initial, external: true, captured,
      fields({ store_id, source_epoch }) {
        if (!agentIdSyntax.test(store_id) || !agentIdSyntax.test(source_epoch)) {
          throw new Error("Invalid delegated Surface owner identity.");
        }
        return { store_id, source_epoch, ...target, owner_epoch: source_epoch, recipient_id: recipientId, kind };
      },
    });
  }

  async function receive(ticket) {
    if (disposed || !ticketSyntax.test(ticket)) {
      throw new Error("Invalid delegated File/Review docking invitation.");
    }
    const page = lifetime;
    const receiver = await api("/api/dock/surface/receive", { ticket });
    if (page !== lifetime) throw new Error("Receiving window changed.");
    const resource = receiver?.resource;
    const kind = ["file", "review"].includes(resource?.kind) ? resource.kind : null;
    const target = kind === "file" ? {
      source_id: resource?.source_id, scope_id: resource?.scope_id, path: resource?.path,
    } : kind === "review" ? {
      source_id: resource?.source_id, scope_id: resource?.scope_id, review_id: resource?.review_id,
    } : null;
    if (!kind || !target || !opaqueIdSyntax.test(target.source_id) || !opaqueIdSyntax.test(target.scope_id)
      || (kind === "file" ? !validPath(target.path) : !opaqueIdSyntax.test(target.review_id))
      || !ticketSyntax.test(receiver.window_id) || !ticketSyntax.test(receiver.window_proof)
      || typeof receiver.grant_generation !== "string"
      || !/^[1-9][0-9]{0,19}$/u.test(receiver.grant_generation)) {
      throw new Error("Delegated File/Review source is unavailable in this browser.");
    }
    const body = envelope(receiver, ticket);
    const authorityKey = `delegated-surface:${ticket}:${receiver.grant_generation}`;
    const reader = async (requested, options = {}) => {
      const command = requested?.request;
      const exact = requested?.op === "view"
        && requested.source_id === target.source_id && requested.scope_id === target.scope_id
        && (kind === "file"
          ? command?.op === "file" && command.path === target.path && Object.keys(command).length === 2
          : command?.op === "review" && command.review_id === target.review_id && Object.keys(command).length === 2);
      if (!exact) throw Object.assign(new Error("Delegated document target changed."), { status: 403 });
      return api("/api/dock/surface/read", body, 15000, options);
    };
    const documentId = views.openDelegatedDocument(kind, target, reader, authorityKey);
    onReceiveDocument(documentId, kind, target);
    let acceptanceAttempted = false;
    try {
      const item = await views.refreshDocument(documentId) && views.getDocument(documentId);
      if (!item?.data || !sameTarget(item.target, target, kind) || item.pending || item.unavailable || item.error) {
        throw Object.assign(new Error("Delegated File/Review read failed authorization."), { status: 403 });
      }
      const until = Date.now() + waitMs(timeoutMs);
      const current = () => page === lifetime && Date.now() < until && views.getDocument(documentId) === item;
      const live = () => current() && isRendered(documentId);
      while (current() && !isRendered(documentId)) await sleep(120);
      if (!live()) throw new Error("Receiving delegated document changed before acceptance.");
      if (receiver.presentation) {
        const presentation = boundedPresentation(kind, receiver.presentation);
        const fingerprint = await documentFingerprint(kind, item.data);
        if (fingerprint !== presentation.fingerprint) {
          throw new Error("The delegated source content changed during handoff; retry from the source document.");
        }
        if (!live() || !await restore(documentId, presentation) || !live()) {
          throw new Error("Receiving delegated editor is no longer available to restore.");
        }
      }
      acceptanceAttempted = true;
      const accepted = await api("/api/dock/surface/accept", body);
      if (accepted.state !== "accepted") {
        throw Object.assign(new Error("Owner rejected delegated File/Review acceptance."), { status: 409 });
      }
      if (await confirmReceiver(api, "/api/dock/surface", body, live, sleep)) return { documentId, kind };
      throw new Error("Delegated File/Review release was not confirmed; receiver remains inspectable until authority expiry.");
    } catch (error) {
      const knownFailure = Number.isInteger(error?.status) && error.status >= 400 && error.status < 500;
      if (!acceptanceAttempted || knownFailure) views.closeDocument(documentId);
      throw error;
    }
  }

  return Object.freeze({
    stage, cancelStage, send, receive, reset, ...sender.recovery,
    dispose() { disposed = true; reset(); },
  });
}

const agentDockPrefix = "#aw-agent-dock=";

export function takeAgentDockTicket(location, history) {
  if (!location?.hash?.startsWith(agentDockPrefix)) return null;
  const ticket = location.hash.slice(agentDockPrefix.length);
  history.replaceState(null, "", location.pathname + location.search);
  return ticketSyntax.test(ticket) ? ticket : null;
}

// Distinct-Actor Agent-view docking uses the same owner-confirmed lifecycle as
// File/Review docking, but the receiver's only reader is the delegated ticket
// endpoint. The ticket remains correlation; every refresh is server-authorized.
export function createAgentDocking({
  api, agentViews, popup,
  sleep = ms => new Promise(resolve => setTimeout(resolve, ms)),
  timeoutMs = MAX_WAIT_MS, onProgress = () => {}, onLinkReady = () => {},
  onReceiveView = () => {}, isRendered = () => true, onRecovery = () => {},
  makeLink = ticket => new URL(agentDockPrefix + ticket, location.href).href,
  navigate = (window, ticket) => {
    window.opener = null;
    window.location.replace(new URL(agentDockPrefix + ticket, location.href).href);
  },
}) {
  if (typeof api !== "function" || !agentViews
    || !["get", "openDelegated", "refresh", "close"].every(name => typeof agentViews[name] === "function")
    || [popup, sleep, onProgress, onLinkReady, onRecovery, onReceiveView, isRendered, makeLink, navigate]
      .some(callback => typeof callback !== "function")) {
    throw new Error("Delegated Agent docking needs the read-only Agent view owner.");
  }
  let disposed = false;
  let lifetime = {};
  const sameTarget = (left, right) => left && right
    && ["store_id", "source_epoch", "session_id", "branch_id"].every(key => left[key] === right[key]);
  const validTarget = target => target && Object.keys(target).length === 4
    && ["store_id", "source_epoch", "session_id", "branch_id"].every(key => agentIdSyntax.test(target[key]));
  const sender = createDockSender({
    api, route: "/api/dock/agent", sleep, timeoutMs, onProgress, onLinkReady, onRecovery, popup, navigate, makeLink,
    close: id => agentViews.close(id),
    current(id, target, inspecting) {
      const view = agentViews.get(id);
      // Scroll/Find republish the view. Only the exact, unexpired snapshot
      // survives an unchanged authorized refresh, including while it loads.
      return view?.target === target && (inspecting || (view.status === "ready" && !view.pending)) && view.snapshot;
    },
  });
  function reset() {
    lifetime = {};
    sender.reset();
  }

  async function send(viewId, recipientId, { external = false } = {}) {
    const initial = agentViews.get(viewId);
    if (disposed || !initial?.snapshot || initial.remote || initial.delegated || initial.pending || initial.status !== "ready"
      || !validTarget(initial.target) || !opaqueIdSyntax.test(recipientId)) {
      throw new Error("Only a loaded read-only Agent view can be delegated.");
    }
    const target = initial.target;
    return sender.transfer({
      documentId: viewId, original: initial.snapshot, owner: target, external,
      fields(origin) {
        if (origin.store_id !== target.store_id || origin.source_epoch !== target.source_epoch) {
          throw new Error("Agent source changed before delegated handoff preparation.");
        }
        return { ...target, recipient_id: recipientId };
      },
    });
  }

  async function receive(ticket) {
    if (disposed || !ticketSyntax.test(ticket)) throw new Error("Invalid delegated Agent docking invitation.");
    const page = lifetime;
    const receiver = await api("/api/dock/agent/receive", { ticket });
    if (page !== lifetime) throw new Error("Receiving window changed.");
    const target = receiver?.resource?.kind === "agent_view" ? {
      store_id: receiver.resource.store_id,
      source_epoch: receiver.resource.source_epoch,
      session_id: receiver.resource.session_id,
      branch_id: receiver.resource.branch_id,
    } : null;
    if (!validTarget(target) || !ticketSyntax.test(receiver.window_id)
      || !ticketSyntax.test(receiver.window_proof)
      || typeof receiver.grant_generation !== "string" || !/^[1-9][0-9]{0,19}$/.test(receiver.grant_generation)) {
      throw new Error("Delegated Agent source is unavailable in this browser.");
    }
    const body = envelope(receiver, ticket);
    const authorityKey = `delegated:${ticket}:${receiver.grant_generation}`;
    const reader = async (requested, options = {}) => {
      if (!sameTarget(requested, target)) throw Object.assign(new Error("Delegated Agent target changed."), { status: 403 });
      return api("/api/dock/agent/read", body, 15000, options);
    };
    const viewId = agentViews.openDelegated(target, reader, authorityKey);
    onReceiveView(viewId, target);
    let acceptanceAttempted = false;
    try {
      const snapshot = await agentViews.refresh(viewId) && agentViews.get(viewId)?.snapshot;
      if (!snapshot) throw Object.assign(new Error("Delegated Agent read failed authorization."), { status: 403 });
      const until = Date.now() + waitMs(timeoutMs);
      const current = () => {
        const view = agentViews.get(viewId);
        return page === lifetime && Date.now() < until && view?.snapshot === snapshot
          && sameTarget(view.target, target) && view.status === "ready" && !view.pending;
      };
      const live = () => current() && isRendered(viewId);
      while (current() && !isRendered(viewId)) await sleep(120);
      if (!live()) throw new Error("Receiving delegated Agent view changed before acceptance.");
      acceptanceAttempted = true;
      const accepted = await api("/api/dock/agent/accept", body);
      if (accepted.state !== "accepted") throw Object.assign(new Error("Owner rejected delegated Agent acceptance."), { status: 409 });
      if (await confirmReceiver(api, "/api/dock/agent", body, live, sleep)) return { viewId };
      throw new Error("Delegated Agent release was not confirmed; receiver remains inspectable until authority expiry.");
    } catch (error) {
      const knownFailure = Number.isInteger(error?.status) && error.status >= 400 && error.status < 500;
      if (!acceptanceAttempted || knownFailure) agentViews.close(viewId);
      throw error;
    }
  }

  return Object.freeze({
    send, receive, reset, ...sender.recovery,
    dispose() { disposed = true; reset(); },
  });
}
