import { createEffect, createMemo, createSignal, ErrorBoundary, lazy, on, Show, Suspense } from "solid-js";
import { api } from "./api.js";

const CodeDiff = lazy(() => import("./code-surface.jsx").then(({ CodeDiff }) => ({ default: CodeDiff })));

const endpoint = "/api/prompts/approval";
const storageKey = "aw.prompt.approval";
const statuses = {
  pending: "Review file write",
  approved: "File write approved once.",
  declined: "File write declined.",
  consumed: "The tool used this approval.",
  expired: "File write approval expired.",
  closed: "File write approval closed.",
};

function idsOf({request_id, call_id, request_sha256}) {
  return {request_id, call_id, request_sha256};
}

export function createWriteApproval({ snapshot, target, visible, online, expire }) {
  let saved;
  try { saved = JSON.parse(sessionStorage.getItem(storageKey)); } catch {}
  const [receipt, setReceipt] = createSignal(null);
  const [error, setError] = createSignal("");
  const [busy, setBusy] = createSignal(false);
  const source = createMemo(() => {
    if (!visible() || !online()) return null;
    const state = snapshot(), actor = target(), pointer = state?.pending?.approval;
    const session_id = state?.saved?.session_id, branch_id = state?.saved?.branch_id;
    if (!session_id || !branch_id) return null;
    if (pointer && actor) {
      return {session_id, branch_id, ...idsOf({...pointer, request_id: actor.request_id}), actor};
    }
    if (saved?.session_id === session_id && saved.branch_id === branch_id &&
        (!actor || actor.request_id === saved.request_id)) return {...saved, actor: null};
    return null;
  }, null, {equals: (a, b) => a?.actor === b?.actor && a?.session_id === b?.session_id &&
    a?.branch_id === b?.branch_id && a?.request_id === b?.request_id &&
    a?.call_id === b?.call_id && a?.request_sha256 === b?.request_sha256});
  let version = 0;

  function reset() {
    version++;
    setReceipt(null);
    setBusy(false);
    setError("");
  }

  function clear() {
    saved = null;
    try { sessionStorage.removeItem(storageKey); } catch {}
    reset();
  }

  async function inspect() {
    const original = source();
    if (!original) return;
    const token = ++version;
    setBusy(true);
    try {
      const result = await api(endpoint, {action: "inspect", ...idsOf(original)});
      if (token !== version || source() !== original) return;
      if (result.call_id !== original.call_id || result.request_sha256 !== original.request_sha256 ||
          !Object.hasOwn(statuses, result.status)) throw new Error("Unrecognized file write receipt.");
      if (result.status === "pending" && ![result.path, result.root, result.content].every(v => typeof v === "string"))
        throw new Error("The complete file proposal is unavailable.");
      const base = result.review_base;
      if (base != null) {
        const status = result.expected_sha256 ? "matched" : "observed";
        const readable = base.status === status && typeof base.text === "string";
        if (!readable && !(base.status === "changed" && result.expected_sha256))
          throw new Error("Unrecognized file comparison.");
      }
      setReceipt(result);
      setError("");
    } catch (reason) {
      if (token !== version || source() !== original) return;
      setReceipt(null);
      if (reason.status === 401) expire();
      else setError(reason.message);
    } finally {
      if (token === version) setBusy(false);
    }
  }

  createEffect(on(source, original => {
    reset();
    if (!original) return;
    if (original.actor) {
      saved = {session_id: original.session_id, branch_id: original.branch_id, ...idsOf(original)};
      try { sessionStorage.setItem(storageKey, JSON.stringify(saved)); } catch {}
    }
    void inspect();
  }));

  async function decide(action, proposal) {
    const original = source();
    if (!original?.actor || busy() || receipt() !== proposal || proposal.status !== "pending" ||
        original.call_id !== proposal.call_id || original.request_sha256 !== proposal.request_sha256) return;
    if (action === "approve" && proposal.review_base?.status === "changed") return;
    const token = ++version;
    setBusy(true);
    let failure;
    try {
      await api(endpoint, {action, ...original.actor, ...idsOf(original)});
    } catch (reason) {
      if (token !== version || source() !== original) return;
      if (reason.status === 401) { expire(); return; }
      failure = reason.message;
    }
    if (token !== version || source() !== original) return;
    // A decision can settle the Turn before the browser receives its response.
    await inspect();
    if (source() === original && failure && receipt()?.status === "pending") setError(failure);
  }

  return {source, receipt, error, busy, clear, inspect, decide};
}

// JSON preserves exact line endings, trailing spaces and tabs. Escape invisible format controls too.
const hidden = /[\p{Cf}\p{Zl}\p{Zp}\u007f-\u009f]/u;
function quoted(text) {
  return JSON.stringify(text).replace(/[\p{Cf}\p{Zl}\p{Zp}\u007f-\u009f]/gu, char =>
    char.split("").map(unit => "\\u" + unit.charCodeAt(0).toString(16).padStart(4, "0")).join(""));
}

// Keep line endings visible while preserving the line structure of the comparison.
function escapedLines(text) {
  return (text.match(/[^\n]*\n|[^\n]+$/gu) || []).map(quoted).join("\n");
}

function Proposal(props) {
  const proposal = props.proposal;
  const base = proposal.review_base;
  const addition = proposal.create_only && !proposal.expected_sha256;
  const before = addition ? "" : base?.text;
  const canCompare = typeof before === "string";
  const changed = base?.status === "changed";
  const [comparing, setComparing] = createSignal(canCompare);
  const needsEscapes = text => hidden.test(text) || /[\0-\x08\x0b-\x1f]/u.test(text);
  const [escaped, setEscaped] = createSignal(needsEscapes(proposal.content) || (canCompare && needsEscapes(before)));
  const documents = createMemo(() => comparing() ? {
    before: escaped() ? escapedLines(before) : before,
    after: escaped() ? escapedLines(proposal.content) : proposal.content,
  } : null);
  const expires = new Date(proposal.expires_at / 1000);
  return <>
    <dl>
      <dt>Workspace root</dt><dd><code>{quoted(proposal.root)}</code></dd>
      <dt>File path</dt><dd><code>{quoted(proposal.path)}</code></dd>
      <Show when={proposal.create_only}><dt>Write condition</dt><dd>Create new file only</dd></Show>
      <Show when={proposal.expected_sha256}><dt>Required SHA-256</dt><dd><code>{proposal.expected_sha256}</code></dd></Show>
    </dl>
    <Show when={changed}>
      <p role="status">The file differs from the required SHA-256.</p>
      <button type="button" disabled={props.approval.busy()} onClick={props.approval.inspect}>Check file again</button>
    </Show>
    <Show when={base?.status === "observed"}>
      <p>This write replaces the file even if it changes after this preview.</p>
    </Show>
    <div class="approval-content-label">
      <Show when={canCompare} fallback={<strong>Proposed contents</strong>}>
        <div class="question-actions" role="group" aria-label="File preview">
          <button type="button" aria-pressed={comparing()} onClick={() => setComparing(true)}>Changes</button>
          <button type="button" aria-pressed={!comparing()} onClick={() => setComparing(false)}>Proposed contents</button>
        </div>
      </Show>
      <label><input type="checkbox" checked={escaped()} onChange={e => setEscaped(e.currentTarget.checked)} />Show escaped text</label>
    </div>
    <Show when={comparing()} fallback={
      <Show when={proposal.content.length || escaped()} fallback={<p>Empty file</p>}>
        <pre dir="ltr">{escaped() ? quoted(proposal.content) : proposal.content}</pre>
      </Show>
    }>
      <Show when={before !== proposal.content} fallback={<p>{addition ? "Create empty file" : "Contents are identical"}</p>}>
        <div class="approval-diff">
          <strong>{addition ? "New file" : "Original"} → Proposed</strong>
          <ErrorBoundary fallback={<p role="status">Diff unavailable. Select Proposed contents to inspect the replacement.</p>}>
            <Suspense fallback={<p role="status">Loading diff…</p>}>
              <CodeDiff documents={documents()} path={proposal.path} inline />
            </Suspense>
          </ErrorBoundary>
        </div>
      </Show>
    </Show>
    <div class="question-actions">
      <Show when={Number.isFinite(expires.getTime())}><span>Expires {expires.toLocaleTimeString()}</span></Show>
      <Show when={props.approval.source()?.actor}>
        <button type="button" disabled={props.approval.busy()} onClick={() => props.approval.decide("decline", proposal)}>Decline</button>
        <button type="button" class="send" disabled={props.approval.busy() || changed}
          onClick={() => props.approval.decide("approve", proposal)}>Approve once</button>
      </Show>
    </div>
  </>;
}

export function WriteApproval(props) {
  const approval = props.approval;
  return <Show when={props.active && approval.source() && (approval.receipt() || approval.error())}>
    <section class="turn-questions" aria-label="File write approval">
      <div class="turn-question write-approval">
        <Show when={approval.receipt()} keyed>{result => <>
          <strong role="status">{statuses[result.status]}</strong>
          <Show when={result.status === "pending"}><Proposal approval={approval} proposal={result} /></Show>
        </>}</Show>
        <Show when={approval.error()}>{error => <div class="question-actions" role="status">
          <span>{error()}</span><button type="button" disabled={approval.busy()} onClick={approval.inspect}>Check status</button>
        </div>}</Show>
      </div>
    </section>
  </Show>;
}
