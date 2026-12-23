import { createMemo, createSignal, Errored, For, onSettled, Show } from "solid-js";
import { Icon } from "./icons.jsx";
import { escapeHidden, escapedLines, needsEscapes } from "./review.js";
import { navigateRows, navigateTabs } from "./workspace-explorer.jsx";
import { validSnapshotQuery } from "./workspace-views.js";

// Both sides are captured reads. CodeMirror normalizes newlines, so check
// equality before rendering and make otherwise invisible changes inspectable.
function SnapshotComparison(props) {
  const Diff = props.diff;
  const { blob, workingAt } = props.document;
  const other = props.other;
  const change = props.overview || props.document.fileView === "change";
  const compareCommit = change ? other.commit : props.document.compareCommit;
  const slot = props.overview ? "overviewDiff" : "compared";
  const version = !compareCommit && /^[a-f0-9]{64}$/.test(other.file_sha256) ? other.file_sha256 : null;
  const readAt = compareCommit ? "" : new Date(workingAt).toLocaleTimeString();
  const left = change ? other.before : blob, right = change ? other.after : other;
  const parent = other.merge ? "First parent " : "Parent ";
  const first = !change ? "Commit " + blob.commit.slice(0, 9)
    : other.base ? "Commit " + other.base.commit.slice(0, 9)
    : other.parent ? parent + other.parent.slice(0, 9) : "Empty tree";
  const second = compareCommit ? "Commit " + compareCommit.slice(0, 9) : "Working copy · " + (version?.slice(0, 10) || readAt);
  const label = (name, file) => name + (!file ? " · No file" : file.text ? "" : " · Empty")
    + (file?.executable ? " · Executable" : "");
  const a = left?.text ?? "", b = right?.text ?? "";
  const equal = a === b;
  const endings = !equal && a.replace(/\r\n?/g, "\n") === b.replace(/\r\n?/g, "\n");
  const modeChanged = change && left && right && left.executable !== right.executable;
  const detail = modeChanged ? (right.executable ? " · Made executable" : " · Removed executable bit")
    : endings ? " · Only line endings differ" : "";
  const [escaped, setEscaped] = createSignal(endings || needsEscapes(a) || needsEscapes(b));
  const [reverse, setReverse] = createSignal(false);
  const beforeLabel = () => reverse() ? label(second, right) : label(first, left);
  const afterLabel = () => reverse() ? label(first, left) : label(second, right);
  const documents = createMemo(() => {
    if (equal) return null;
    const [before, after] = reverse() ? [b, a] : [a, b];
    return {
      before: escaped() ? escapedLines(before) : before,
      after: escaped() ? escapedLines(after) : after,
      beforeLabel: beforeLabel(), afterLabel: afterLabel(),
    };
  });
  return <>
    <div class="snapshot-comparison">
      <span role="status" title={version ? "Working copy SHA-256: " + version : undefined}>
        {change ? beforeLabel() + " → " + afterLabel() + detail
          : equal ? first + " → " + second + " · Identical contents"
          : endings ? "Only line endings differ" : compareCommit
            ? (reverse() ? second + " → " + first : first + " → " + second)
            : "Working copy read at " + readAt}
      </span>
      <Show when={!equal}>
        <Show when={compareCommit}>
          <button type="button" class="snapshot-action" onClick={() => setReverse(value => !value)}>Swap sides</button>
        </Show>
        <label><input type="checkbox" checked={escaped()} onChange={event => setEscaped(event.currentTarget.checked)} />Show escaped text</label>
      </Show>
    </div>
    <Show when={!equal}>
      <Errored fallback={<div class="navigator-empty" role="status">Comparison unavailable.</div>}>
        <Diff documents={documents()} path={other.path} active={props.active}
          onCheckAccess={() => props.controller.getDocument(props.document?.id)?.[slot] === other} />
      </Errored>
    </Show>
  </>;
}

function CommitInput(props) {
  let input;
  onSettled(() => input?.focus());
  return <form class="snapshot-controls" onSubmit={event => {
    event.preventDefault();
    const commit = input.value.toLowerCase();
    if (props.compare && commit === props.current) {
      input.setCustomValidity("Choose a commit different from the open file’s commit.");
      input.reportValidity();
      return;
    }
    props.submit(commit);
  }}>
    <input ref={input} aria-label={props.compare ? "Full comparison commit ID" : "Full commit ID"}
      placeholder="Full commit ID from this history" required spellcheck={false} autocomplete="off"
      pattern={`[0-9a-fA-F]{${props.current.length}}`} title={`Enter ${props.current.length} hexadecimal characters`}
      onInput={event => event.currentTarget.setCustomValidity("")} />
    <button class="snapshot-action" disabled={props.pending}>{props.compare ? "Compare" : "Open commit"}</button>
    <button class="snapshot-action" type="button" onClick={props.cancel}>Cancel</button>
  </form>;
}

function ComparisonPicker(props) {
  const [custom, setCustom] = createSignal(false);
  const selected = () => props.document?.compareCommit;
  const choose = commit => {
    setCustom(commit === "other");
    props.compare("commit", commit === "other" ? null : commit);
  };
  const choices = createMemo(() => props.controller.comparisonChoices(props.document?.id));
  return <>
    <div class="snapshot-controls comparison-picker">
      <label>Compare with
        <select aria-label="Compare with commit" onChange={event => choose(event.currentTarget.value)}>
          <option value="" disabled selected={!selected() && !custom()}>Choose a commit…</option>
          <For each={choices()} keyed={row => row[0]}>{row =>
            <option value={row()[0]} selected={selected() === row()[0]}>{row()[0].slice(0, 9)} · {row()[1]}</option>
          }</For>
          <option value="other" selected={custom()}>Other commit…</option>
        </select>
      </label>
    </div>
    <Show when={custom()}>
      <CommitInput compare current={props.document.target.commit} submit={choose} cancel={() => setCustom(false)} />
    </Show>
    <Show when={selected()}><code class="comparison-id">{selected()}</code></Show>
  </>;
}

function RevisionPicker(props) {
  const choices = createMemo(() => props.controller.comparisonChoices(props.document?.id, true));
  const length = props.document.target.commit.length;
  const [from, setFrom] = createSignal({ pick: choices()[1]?.[0] ?? "other", typed: "" });
  const [to, setTo] = createSignal({ pick: props.document.target.commit, typed: "" });
  const [duplicate, setDuplicate] = createSignal(false);
  const value = side => side.pick === "other" ? side.typed.toLowerCase() : side.pick;
  let form;
  onSettled(() => form?.querySelector("select")?.focus());
  function field(label, side, setSide) {
    return <div class="revision-field">
      <label>{label}
        <select title={side().pick === "other" ? undefined : side().pick} aria-invalid={String(duplicate())}
          onChange={event => { setDuplicate(false); setSide({ ...side(), pick: event.currentTarget.value }); }}>
          <For each={choices()} keyed={row => row[0]}>{row =>
            <option value={row()[0]} selected={side().pick === row()[0]}>{row()[0].slice(0, 9)} · {row()[1]}</option>
          }</For>
          <Show when={side().pick !== "other" && !choices().some(([id]) => id === side().pick)}>
            <option value={side().pick} selected>{side().pick.slice(0, 9)} · Selected commit</option>
          </Show>
          <option value="other" selected={side().pick === "other"}>Other commit…</option>
        </select>
      </label>
      <Show when={side().pick === "other"}>
        <input aria-label={label + " commit ID"} required pattern={`[0-9a-fA-F]{${length}}`} title={`Enter ${length} hexadecimal characters`}
          placeholder="Full commit ID" spellcheck={false} autocomplete="off" value={side().typed}
          onInput={event => { setDuplicate(false); setSide({ pick: "other", typed: event.currentTarget.value }); }} />
      </Show>
    </div>;
  }
  function swap() {
    const original = from();
    setFrom(to());
    setTo(original);
  }
  function submit(event) {
    event.preventDefault();
    if (value(from()) === value(to())) {
      setDuplicate(true);
      form.querySelector("select")?.focus();
      return;
    }
    props.controller.compareRevisions(props.document.id, value(from()), value(to()));
  }
  return <form ref={form} class="snapshot-controls revision-picker" aria-label="Compare revisions" hidden={props.hidden} onSubmit={submit}>
    {field("From", from, setFrom)}
    <button class="snapshot-action" type="button" onClick={swap}>Swap revisions</button>
    {field("To", to, setTo)}
    <div class="revision-actions">
      <button class="snapshot-action" type="submit" disabled={props.document?.pending}>Compare files</button>
      <button class="snapshot-action" type="button" onClick={props.cancel}>Cancel</button>
    </div>
    <Show when={duplicate()}><span role="alert">Choose two different commits.</span></Show>
  </form>;
}

const changeLabels = { A: "Added", M: "Modified", D: "Deleted", T: "Type changed" };

function SnapshotPages(props) {
  const page = () => props.result?.page ?? 0;
  return <Show when={page() || props.result?.more}>
    <div class="history-pages">
      <button type="button" class="snapshot-action" disabled={props.busy || !page()} onClick={() => props.load(page() - 1)}>{props.previous || "Newer"}</button>
      <span aria-live="polite">Page {page() + 1}</span>
      <button type="button" class="snapshot-action" disabled={props.busy || !props.result?.more} onClick={() => props.load(page() + 1)}>{props.next || "Older"}</button>
    </div>
  </Show>;
}

function HistoryMessage(props) {
  const row = props.row;
  return <span class="history-message">
    <bdi class="nav-row-name">{row.subject || "Untitled commit"}</bdi>
    <small><code>{row.commit.slice(0, 9)}</code> · <time datetime={row.date}>{row.date}</time>{props.detail && " · " + props.detail}</small>
  </span>;
}

function SnapshotSearch(props) {
  const [draft, setDraft] = createSignal(props.applied);
  let input;
  function search(event) {
    event.preventDefault();
    const query = input.value.trim();
    if (query && !validSnapshotQuery(query)) {
      input.setCustomValidity("Use up to 256 UTF-8 bytes without control characters.");
      input.reportValidity();
      return;
    }
    setDraft(query);
    props.submit(query);
  }
  function clear() {
    setDraft("");
    input.setCustomValidity("");
    input.focus();
    props.submit("");
  }
  return <search aria-label={props.label}>
    <form class="snapshot-controls snapshot-search" onSubmit={search}>
      <input type="search" ref={input} aria-label={props.prompt} placeholder={props.placeholder} title={props.title}
        spellcheck={false} autocomplete="off" autocorrect="off" autocapitalize="none" value={draft()}
        onInput={event => { input.setCustomValidity(""); setDraft(event.currentTarget.value); }} />
      <button type="submit" class="snapshot-action" disabled={props.busy && draft().trim() === props.applied}>{props.action}</button>
      <Show when={props.applied}><button type="button" class="snapshot-action" onClick={clear}>Clear</button></Show>
    </form>
  </search>;
}

function BranchHistory(props) {
  const pin = props.document.target.commit;
  const result = () => props.document?.commits;
  const busy = () => props.document?.readingCommits;
  const [from, setFrom] = createSignal(null);
  const [to, setTo] = createSignal(pin);
  const applied = () => props.document?.commitQuery || "";
  let back, list;
  onSettled(() => { if (props.active) back?.focus(); });
  async function load(page, query) {
    const next = await props.controller.snapshotCommits(props.document.id, page, query);
    if (next) onSettled(() => {
      if (props.active && next === result() && document.activeElement === document.body) {
        (list?.querySelector("button:enabled") || back)?.focus();
      }
    });
  }
  function navigate(event) {
    const pick = event.target.dataset.pick;
    navigateRows(event, pick ? `button[data-pick="${pick}"]:enabled` : undefined);
  }
  return <section class="surface branch-history" aria-label="Branch history" hidden={props.hidden}>
    <div class="snapshot-comparison">
      <button type="button" class="snapshot-action" ref={back} onClick={props.close}>Back to files</button>
      <span>Through <code title={pin}>{pin.slice(0, 9)}</code></span>
      <SnapshotPages result={result()} busy={busy()} load={load} />
    </div>
    <SnapshotSearch label="Commit search" prompt="Search commits by message or ID" placeholder="Message or commit ID"
      title="Search messages or enter at least 7 hexadecimal digits of a commit ID"
      action="Search" applied={applied()} busy={busy()} submit={query => load(0, query)} />
    <div class="snapshot-comparison">
      <span role="status">From <code title={from() || undefined}>{from()?.slice(0, 9) || "Choose a commit"}</code>
        {" → To "}<code title={to()}>{to().slice(0, 9)}</code>{from() === to() && " · Choose different commits"}</span>
      <button type="button" class="snapshot-action" data-branch-compare disabled={busy() || !from() || from() === to()}
        onClick={() => props.controller.compareRevisions(props.document.id, from(), to())}>Compare files</button>
    </div>
    <div role="status" class="history-status">
      {busy() ? (applied() ? "Searching commits…" : "Reading branch history…") : !result() ? "Branch history unavailable."
        : applied() ? <>{result().entries.length ? "Matches" : "No matching commits"} for <bdi title={applied()}>“{applied()}”</bdi></>
        : !result().entries.length ? "No commits on this page." : ""}
    </div>
    <Show when={!result() && !busy()}>
      <button type="button" class="snapshot-action" onClick={() => load(props.document.commitPage)}>Retry history</button>
    </Show>
    <Show keyed when={result()}>{data => {
      const [cursor, setCursor] = createSignal(data.entries[0]?.commit);
      return <ol class="tree-list commit-history" ref={list} aria-label="Commits" onKeyDown={navigate}>
        <For each={data.entries}>{row => {
          const tab = () => cursor() === row.commit ? 0 : -1;
          const focus = () => setCursor(row.commit);
          return <li>
            <button type="button" class="nav-row" disabled={busy()} data-commit={row.commit} tabindex={tab()} onFocus={focus}
              title={row.commit + " · " + row.subject} onClick={() => props.controller.snapshotOverview(props.document.id, row.commit)}>
              <HistoryMessage row={row} detail={row.commit === pin ? "Pinned" : ""} />
              <span class="history-action">Overview</span>
            </button>
            <button type="button" class="snapshot-action" disabled={busy()} data-pick="from" tabindex={tab()} onFocus={focus}
              aria-label={"From " + row.commit.slice(0, 9)} aria-pressed={String(from() === row.commit)} onClick={() => setFrom(row.commit)}>From</button>
            <button type="button" class="snapshot-action" disabled={busy()} data-pick="to" tabindex={tab()} onFocus={focus}
              aria-label={"To " + row.commit.slice(0, 9)} aria-pressed={String(to() === row.commit)} onClick={() => setTo(row.commit)}>To</button>
          </li>;
        }}</For>
      </ol>;
    }}</Show>
  </section>;
}

function FileHistory(props) {
  const history = () => props.document?.history;
  const busy = () => props.document?.readingHistory;
  const load = number => props.controller.snapshotHistory(props.document.id, number);
  return <section class="file-source" role="tabpanel" aria-label="File history" hidden={!props.visible}>
    <div class="snapshot-comparison">
      <span>Through <code>{props.document?.target.commit.slice(0, 9)}</code> · Renames not followed</span>
      <SnapshotPages result={history()} busy={busy()} load={load} />
    </div>
    <div role="status" class="history-status">
      {busy() ? "Reading file history…" : !history() ? "File history unavailable."
        : !history().entries.length ? "No changes to this exact file on this page." : ""}
    </div>
    <Show when={!history() && !busy()}>
      <button type="button" class="snapshot-action" onClick={() => load(0)}>Retry history</button>
    </Show>
    <Show keyed when={history()}>{result =>
      <ol class="tree-list commit-history" aria-label="Changes to this path"
        onKeyDown={event => navigateRows(event, event.target.hasAttribute("data-change") ? "button[data-change]:enabled" : undefined)}>
        <For each={result.entries}>{row => {
          const pinned = row.commit === result.commit, removed = row.status === "D";
          return <li>
            <button type="button" class="nav-row" disabled={pinned || removed || busy()}
              title={row.commit + " · " + row.subject} onClick={() => props.compare(row.commit)}>
              <HistoryMessage row={row} detail={changeLabels[row.status]} />
              <span class="history-action">{pinned ? "Pinned" : removed ? "Absent" : "Compare"}</span>
            </button>
            <button type="button" class="snapshot-action" data-change={row.commit} disabled={busy()}
              aria-label={"Show changes for " + row.commit.slice(0, 9) + " · " + row.subject}
              onClick={() => props.showChange(row.commit)}>Show changes</button>
          </li>;
        }}</For>
      </ol>
    }</Show>
  </section>;
}

function CommitIdentity(props) {
  return <div class="commit-identity">
    <span>{props.label}</span>
    <Show keyed when={props.person} fallback={<span>Unavailable</span>}>{person => {
      // Render the recorded wall clock, not the browser's time zone.
      const { timestamp, offset } = person;
      const minutes = (Number(offset.slice(1, 3)) * 60 + Number(offset.slice(3))) * (offset[0] === "-" ? -1 : 1);
      const local = new Date((timestamp + minutes * 60) * 1000).toISOString().slice(0, 19);
      const zone = offset.slice(0, 3) + ":" + offset.slice(3);
      return <>
        <bdi>{escapeHidden(person.name)}{person.email && " <" + escapeHidden(person.email) + ">"}</bdi>
        <time datetime={local + zone}>{local.replace("T", " ")} {zone}</time>
      </>;
    }}</Show>
  </div>;
}

function CommitDetails(props) {
  const same = () => {
    const { author, committer } = props.details;
    return author && committer && author.name === committer.name && author.email === committer.email
      && author.timestamp === committer.timestamp && author.offset === committer.offset;
  };
  const message = createMemo(() => props.details.message?.replaceAll("\r\n", "\n"));
  const escaped = createMemo(() => needsEscapes(message() || ""));
  return <details class="commit-details" open>
    <summary>Commit details</summary>
    <CommitIdentity label={same() ? "Authored and committed by" : "Authored by"} person={props.details.author} />
    <Show when={!same()}><CommitIdentity label="Committed by" person={props.details.committer} /></Show>
    <Show when={message()} fallback={<p>{message() === "" ? "No commit message." : "Message unavailable: not UTF-8 text or over 512 KiB."}</p>}>
      <Show when={escaped()}><p>Hidden characters shown as escapes.</p></Show>
      <pre dir="auto">{escaped() ? escapedLines(message()) : message()}</pre>
    </Show>
  </details>;
}

function CommitOverview(props) {
  const { commit, base } = props.target;
  const subject = base ? "Compare revisions" : props.document.commits?.entries.find(row => row.commit === commit)?.subject
    ?? props.document.history?.entries.find(row => row.commit === commit)?.subject
    ?? props.document.data.recent?.find(([id]) => id === commit)?.[1];
  const result = () => props.document?.overview;
  const selected = () => props.document?.overviewPath;
  const busy = () => props.document?.readingOverview;
  let close, list, back;
  async function page(number) {
    const next = await props.controller.snapshotOverviewPage(props.document.id, number);
    if (next) onSettled(() => {
      if (props.active && next === result() && document.activeElement === document.body) {
        (list?.querySelector("button:enabled") || close)?.focus();
      }
    });
  }
  onSettled(() => { if (props.active) close?.focus(); });
  function select(path) {
    props.controller.snapshotOverviewFile(props.document.id, path);
    if (props.compact) onSettled(() => {
      if (props.active) (path ? back : list?.querySelector("button[tabindex='0']"))?.focus();
    });
  }
  return <section class="surface commit-overview" aria-label={base ? "Revision comparison" : "Commit overview"}>
    <div class="snapshot-comparison history-detail">
      <button ref={close} type="button" class="snapshot-action" onClick={props.close}>
        {props.fromBranch ? "Back to branch history" : base ? "Back to revisions" : props.fromChange ? "Back to change" : "Back to files"}
      </button>
      <strong class="nav-row-name" title={subject}><bdi>{subject || "Commit overview"}</bdi></strong>
      <Show when={!base}>
        <button type="button" class="snapshot-action" title="Open the repository at this commit in a new read-only tab"
          disabled={!result() || props.document?.pending} onClick={() => props.open(props.document.id, commit)}>Browse this commit</button>
      </Show>
    </div>
    <div class="snapshot-state">
      <Show when={base}><span>From <code>{base?.commit}</code></span></Show>
      <span>{base ? "To " : ""}<code>{commit}</code></span>
      <Show when={result()}>{data => <div>
        <Show when={!base}>
          {data().parent ? <>{data().merge ? "First parent " : "Parent "}<code title={data().parent}>{data().parent.slice(0, 9)}</code></> : "Root commit"}{" · "}
        </Show>
        {data().total} {data().total === 1 ? "changed file" : "changed files"}
      </div>}</Show>
    </div>
    <Show when={result()?.details}>{details => <CommitDetails details={details()} />}</Show>
    <Show when={result()} keyed fallback={<div class="navigator-empty" role="status">
      {busy() ? "Reading changed files…" : <button class="snapshot-action" type="button" onClick={() => page(0)}>Retry overview</button>}
    </div>}>{data => {
      const pages = Math.ceil(data.total / data.page_size);
      const [cursor, setCursor] = createSignal(data.entries.find(row => row.path)?.path);
      return <div class="snapshot-body">
        <nav aria-label="Changed files" hidden={props.compact && !!selected()}>
          <Show when={pages > 1}>
            <div class="snapshot-comparison" aria-live="polite">
              <button class="snapshot-action" type="button" disabled={busy() || data.page === 0} onClick={() => page(data.page - 1)}>Previous</button>
              <span>{busy() ? "Loading…" : `Page ${data.page + 1} of ${pages}`}</span>
              <button class="snapshot-action" type="button" disabled={busy() || data.page + 1 === pages} onClick={() => page(data.page + 1)}>Next</button>
            </div>
          </Show>
          <div class="tree-list" ref={list} onKeyDown={navigateRows}>
            <Show when={!data.total}><div class="navigator-empty" role="status">{base ? "No file differences between these revisions." : "No file changes in this commit."}</div></Show>
            <For each={data.entries}>{row => {
              const active = () => row.path && row.path === selected();
              return <button class={"nav-row" + (active() ? " active" : "")} type="button" disabled={busy() || !row.path}
                aria-current={active() ? "true" : undefined} tabindex={row.path === cursor() ? 0 : -1}
                onFocus={() => setCursor(row.path)} onClick={() => { setCursor(row.path); select(row.path); }}>
                <span class={"change-kind status-" + row.status.toLowerCase()}>{changeLabels[row.status]}</span>
                <bdi>{row.path ?? row.label}{!row.path && " · Unsupported"}</bdi>
              </button>;
            }}</For>
          </div>
        </nav>
        <section class="surface" aria-label="File changes" hidden={!data.total || (props.compact && !selected())}>
          <Show when={selected()} fallback={<div class="navigator-empty">Choose a file to see its changes.</div>}>
            <div class="surface-bar">
              <Show when={props.compact}><button ref={back} class="snapshot-action" type="button" onClick={() => select(null)}>Back to list</button></Show>
              <bdi class="surface-path" title={selected()}>{selected()}</bdi>
            </div>
            <Show keyed when={props.document?.overviewDiff} fallback={<div class="navigator-empty" role="status">
              {props.document?.pending ? "Reading file changes…" : "No text diff available for this file."}
            </div>}>
              {diff => <SnapshotComparison overview document={props.document} controller={props.controller} other={diff}
                diff={props.diff} active={props.active} />}
            </Show>
          </Show>
        </section>
      </div>;
    }}</Show>
  </section>;
}

// One immutable commit per tab. Changing revision never replaces this reader.
export function GitSnapshot(props) {
  const Editor = props.editor;
  const data = createMemo(() => props.document?.data);
  const tree = createMemo(() => props.document?.tree);
  const blob = createMemo(() => props.document?.blob);
  const pending = () => props.document?.pending;
  const mode = () => props.document?.fileView || "source";
  const compare = (mode, commit) => props.controller.compareSnapshot(props.document.id, mode, commit);
  const inHistory = () => mode() === "history" || mode() === "change";
  const selectedChange = () => props.document?.history?.entries.find(row => row.commit === props.document.compareCommit);
  function comparisonStatus() {
    if (mode() === "change") return props.document?.readingComparison ? "Reading commit changes…"
      : "Changes unavailable. Both revisions must be readable in this checkout.";
    if (mode() === "working") return props.document?.readingComparison ? "Reading working copy…"
      : "Working copy unavailable. The file may be missing, unreadable or unsupported.";
    if (!props.document?.compareCommit) return "Choose a commit from this history or another open snapshot of this checkout.";
    return props.document.readingComparison ? "Reading committed file…" : "This path cannot be compared at the selected commit.";
  }
  const [custom, setCustom] = createSignal(false);
  const [listing, setListing] = createSignal(false);
  const preview = () => !props.compact || (blob() && !listing());
  const crumbs = createMemo(() => {
    const parts = tree()?.path?.split("/").filter(Boolean) || [];
    return ["Root", ...parts].map((name, i) => ({ name, path: parts.slice(0, i).join("/") }));
  });
  const fileQuery = createMemo(() => props.document?.fileQuery || "");
  const matches = createMemo(() => props.document?.fileMatches);
  const searching = () => props.document?.readingFileSearch;
  const entries = createMemo(() => fileQuery()
    ? (matches()?.paths || []).map(path => ({ kind: "file", path, name: path.slice(path.lastIndexOf("/") + 1) }))
    : [...(tree()?.entries || [])].sort((a, b) =>
      Number(b.kind === "directory") - Number(a.kind === "directory") || a.name.localeCompare(b.name)));
  const overview = () => props.document?.overviewTarget;
  const branch = () => props.document?.commitPage != null;
  const browsing = () => !branch() && !overview();
  const [revisions, setRevisions] = createSignal(false);
  let shell, rows, back, compareTab, historyBack, viewer, overviewButton, changeButton, fromChange, revisionsButton, branchButton;
  function closeBranch() {
    props.controller.snapshotCommits(props.document.id, null);
    onSettled(() => { if (props.active && browsing()) branchButton?.focus(); });
  }
  function openOverview(commit, history = false) {
    fromChange = history;
    props.controller.snapshotOverview(props.document.id, commit);
  }
  function closeOverview() {
    const origin = branch() ? shell.querySelector(overview().base ? "[data-branch-compare]" : `[data-commit="${overview().commit}"]`)
      : overview()?.base ? shell.querySelector(".revision-picker [type=submit]") : fromChange ? changeButton : overviewButton;
    props.controller.snapshotOverview(props.document.id, null);
    onSettled(() => { if (props.active && !overview()) origin?.focus(); });
  }
  function showChange(commit) {
    compare("change", commit);
    onSettled(() => { if (props.active && mode() === "change") historyBack?.focus(); });
  }
  function showHistory() {
    const commit = mode() === "change" && props.document.compareCommit;
    props.controller.snapshotHistory(props.document.id);
    if (commit) onSettled(() => {
      if (props.active && mode() === "history") viewer?.querySelector(`[data-change="${commit}"]`)?.focus();
    });
  }
  function focusRows() {
    onSettled(() => {
      if (props.active) (rows?.querySelector(".active, button:enabled") || rows)?.focus();
    });
  }
  async function findFiles(query, page = 0) {
    const result = await props.controller.snapshotFileSearch(props.document.id, query, page);
    if (result && result === matches() && props.active && document.activeElement === document.body) focusRows();
  }
  async function read(kind, path) {
    const result = await props.controller.readSnapshot(props.document.id, kind, path);
    if (!result || !props.active) return;
    if (kind === "tree") focusRows();
    else {
      setListing(false);
      if (props.compact) onSettled(() => { if (props.active) back?.focus(); });
    }
  }
  function choose(event) {
    const commit = event.currentTarget.value;
    event.currentTarget.value = data().commit;
    setCustom(commit === "other");
    if (commit !== "other" && commit !== data().commit) props.open(props.document.id, commit);
  }
  return <section ref={shell} class="surface git-snapshot" aria-label="Committed files" hidden={!props.active}>
    <Show when={props.document?.error}><div class="navigator-empty" role="status">{props.document.error}</div></Show>
    <Show when={data()}>{snapshot => <>
      <header class="surface-bar">
        <Icon name="branch" size={14} />
        <strong class="surface-path" title={snapshot().root}>{snapshot().root}</strong>
        <span class="surface-badge">Read only</span>
      </header>
      <div class="snapshot-controls" hidden={!browsing() || revisions()}>
        <bdi title={snapshot().reference}>{snapshot().reference.replace(/^refs\/heads\//, "")}</bdi>
        <select aria-label="Browse commit in new tab" title={snapshot().commit} onChange={choose} disabled={pending()}>
          <For each={snapshot().recent || [[snapshot().commit, "History unavailable"]]}>{row =>
            <option value={row[0]} selected={row[0] === snapshot().commit}>{row[0].slice(0, 9)} · {row[1]}</option>
          }</For>
          <option value="other">Other commit…</option>
        </select>
        <button ref={branchButton} type="button" class="snapshot-action" disabled={pending()}
          onClick={() => { setCustom(false); props.controller.snapshotCommits(props.document.id); }}>Branch history</button>
        <button ref={overviewButton} type="button" class="snapshot-action" disabled={pending()}
          onClick={() => openOverview(snapshot().commit)}>Commit overview</button>
        <button ref={revisionsButton} type="button" class="snapshot-action" disabled={pending()}
          onClick={() => { setCustom(false); setRevisions(true); }}>Compare revisions</button>
        <button class="snapshot-action" disabled={pending()} onClick={() => read("tree", tree()?.path || "")}>Refresh</button>
        <Show when={tree()?.moved || snapshot().commit !== snapshot().tip}>
          <button class="snapshot-action" disabled={pending() || tree()?.moved === null}
            onClick={() => props.open(props.document.id, "latest")}>View latest</button>
        </Show>
      </div>
      <Show when={revisions()}>
        <RevisionPicker document={props.document} controller={props.controller} hidden={!!overview()}
          cancel={() => {
            setRevisions(false);
            onSettled(() => { if (props.active) revisionsButton?.focus(); });
          }} />
      </Show>
      <Show when={custom() && browsing()}>
        <CommitInput current={snapshot().commit} pending={pending()} submit={commit => props.open(props.document.id, commit)}
          cancel={() => setCustom(false)} />
      </Show>
      <div class="snapshot-state" role="status" hidden={!browsing()}>
        <code>{snapshot().commit}</code>
        <Show when={pending()}> Loading…</Show>
        <Show when={tree()?.moved}> Ref moved. This tab stays at the displayed commit.</Show>
        <Show when={tree()?.moved === null}> Ref unavailable. Showing the pinned commit.</Show>
      </div>
      <Show when={branch()}>
        <BranchHistory document={props.document} controller={props.controller} active={props.active} hidden={!!overview()} close={closeBranch} />
      </Show>
      <Show keyed when={overview()}>{target => <CommitOverview target={target} fromChange={fromChange} fromBranch={branch()} close={closeOverview} open={props.open}
        document={props.document} controller={props.controller} compact={props.compact} active={props.active} diff={props.diff} />}</Show>
      <div class="snapshot-body" hidden={!browsing()}>
        <nav aria-label="Snapshot files" hidden={props.compact && preview()}>
          <SnapshotSearch label="Find files at this commit" prompt="Find files by name or path" placeholder="Filename or path"
            title="Search all file paths in this commit" action="Find files"
            applied={fileQuery()} busy={searching()} submit={findFiles} />
          <Show when={fileQuery()}>
            <div class="snapshot-results">
              <div role="status" title={fileQuery()}>
                {searching() ? "Finding files…" : !matches() ? "File search unavailable."
                  : <>{entries().length ? "Matches" : "No matching files"} for <bdi>“{fileQuery()}”</bdi></>}
              </div>
              <Show when={matches()?.incomplete}>Unsupported paths omitted.</Show>
              <SnapshotPages result={matches()} busy={searching()} load={page => findFiles(fileQuery(), page)}
                previous="Previous" next="Next" />
            </div>
          </Show>
          <ol class="snapshot-path" hidden={!!fileQuery()}>
            <For each={crumbs()}>{part => <li>
              <button class="snapshot-action" aria-current={part.path === tree()?.path ? "location" : undefined}
                onClick={() => read("tree", part.path)}><bdi>{part.name}</bdi></button>
            </li>}</For>
          </ol>
          <div class="tree-list" ref={rows} tabindex="-1" onKeyDown={navigateRows}>
            <Show when={!fileQuery() && tree()?.incomplete}><div class="navigator-empty">Partial listing · some entries are too large or unsupported.</div></Show>
            <Show when={!fileQuery() && tree() && !entries().length && !tree().incomplete}><div class="navigator-empty">Empty directory</div></Show>
            <For each={entries()}>{item => {
              const folder = item.kind === "directory", unsupported = !folder && item.kind !== "file";
              const selected = () => item.path === blob()?.path;
              return <button class={"nav-row" + (selected() ? " active" : "")} title={item.path} disabled={unsupported}
                aria-current={selected() ? "true" : undefined} onClick={() => read(folder ? "tree" : "blob", item.path)}>
                <Icon name={folder ? "folder" : "file"} size={14} />
                <Show when={fileQuery()} fallback={<bdi class="nav-row-name">{item.name}</bdi>}>
                  <bdi class="snapshot-match">{item.path.slice(0, -item.name.length)}<strong>{item.name}</strong></bdi>
                </Show>
                <Show when={unsupported}><span class="nav-row-detail">{item.kind}</span></Show>
              </button>;
            }}</For>
          </div>
        </nav>
        <section ref={viewer} class="surface" aria-label="Committed file" hidden={!preview()}>
          <Show when={blob()} fallback={<div class="navigator-empty">Choose a file to read its committed version.</div>}>
            <div class="surface-bar">
              <Show when={props.compact}>
                <button ref={back} class="snapshot-action" onClick={() => { setListing(true); focusRows(); }}>Back to files</button>
              </Show>
              <bdi class="surface-path" title={blob()?.path}>{blob()?.path}</bdi>
            </div>
            <div class="file-perspectives">
              <div role="tablist" aria-label="Committed file view" onKeyDown={navigateTabs}>
                <button type="button" role="tab" aria-selected={String(mode() === "source")} tabindex={mode() === "source" ? 0 : -1}
                  onClick={() => { if (mode() !== "source") compare("source"); }}>Source</button>
                <button type="button" role="tab" aria-label="File history" aria-selected={String(inHistory())} tabindex={inHistory() ? 0 : -1}
                  onClick={() => { if (mode() !== "history") showHistory(); }}>History</button>
                <button type="button" role="tab" ref={compareTab} aria-selected={String(mode() === "commit")} tabindex={mode() === "commit" ? 0 : -1}
                  onClick={() => { if (mode() !== "commit") compare("commit"); }}>Compare commits</button>
                <Show when={props.document?.canCompareWorking}>
                  <button type="button" role="tab" aria-label="Compare with working copy" aria-selected={String(mode() === "working")}
                    tabindex={mode() === "working" ? 0 : -1} onClick={() => { if (mode() !== "working") compare("working"); }}>Working copy</button>
                </Show>
              </div>
              <Show when={mode() === "working"}>
                <button type="button" class="mini-icon" title="Refresh working copy" aria-label="Refresh working copy"
                  onClick={() => compare("working")}><Icon name="refresh" size={13} /></button>
              </Show>
            </div>
            <div class="file-source" hidden={mode() !== "source"} role="tabpanel" aria-label="Source">
              <Show when={!props.document?.canCompareWorking}>
                <div class="snapshot-comparison">Git only · No Files access to this checkout.</div>
              </Show>
              <Editor path={blob()?.path} text={blob()?.text} active={props.active && browsing() && preview() && mode() === "source"}
                onCheckAccess={() => Boolean(props.controller.getDocument(props.document?.id)?.blob)} />
            </div>
            <Show when={mode() === "history" || props.document?.history}>
              <FileHistory document={props.document} controller={props.controller} visible={mode() === "history"} showChange={showChange}
                compare={commit => {
                  compare("commit", commit);
                  onSettled(() => { if (props.active && mode() === "commit") compareTab?.focus(); });
                }} />
            </Show>
            <Show when={mode() === "commit" || mode() === "working" || mode() === "change"}>
              <div class="file-source" role="tabpanel" aria-label={mode() === "change" ? "File history" : mode() === "commit" ? "Compare commits" : "Compare with working copy"}>
                <Show when={mode() === "change"}>
                  <div class="snapshot-comparison history-detail">
                    <button type="button" class="snapshot-action" ref={historyBack} onClick={showHistory}>Back to history</button>
                    <button type="button" class="snapshot-action" ref={changeButton} disabled={pending()}
                      onClick={() => openOverview(props.document.compareCommit, true)}>All changed files</button>
                    <Show when={selectedChange()}>{row =>
                      <bdi class="nav-row-name" title={row().commit + " · " + row().subject}>
                        {changeLabels[row().status]} · {row().subject || "Untitled commit"}
                      </bdi>
                    }</Show>
                  </div>
                </Show>
                <Show when={mode() === "commit"}>
                  <ComparisonPicker document={props.document} controller={props.controller} compare={compare} />
                </Show>
                <Show keyed when={props.document?.compared} fallback={
                  <div class="navigator-empty" role="status">{comparisonStatus()}</div>
                }>
                  {other => <SnapshotComparison document={props.document} other={other} controller={props.controller}
                    active={props.active && browsing() && preview()} diff={props.diff} />}
                </Show>
              </div>
            </Show>
          </Show>
        </section>
      </div>
    </>}</Show>
  </section>;
}
