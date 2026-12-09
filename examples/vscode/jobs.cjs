// Read-only projections of original typed Control facts. No tool dispatch,
// local JobManager, output acknowledgement, or implicit mutation retry.
const { StringDecoder } = require("node:string_decoder");

const MAX_DISPLAY_BYTES = 1024 * 1024;
const PAGE_BYTES = 16384;
const WATCH_CALLS = 64;
const WAIT_MS = 1000;

class Jobs {
  constructor(owner, instance, origin) {
    this.owner = owner;
    this.instance = instance;
    this.origin = origin;
  }

  static async current(owner) {
    const view = await owner.snapshot();
    const { origin } = await owner.command(view.instance, { op: "control_origin" });
    return new Jobs(owner, view.instance, origin);
  }

  call(method, params, options) {
    return this.owner.control(this.origin, this.instance, method, params, options);
  }

  get(ref, after, signal) {
    return this.call("jobs.get", { ref, ...(after ? { after, wait_ms: WAIT_MS } : {}) }, { signal });
  }

  list(ref, scope, cursor) {
    return this.call("jobs.list", { ref, ...(scope === "turns" ? { scope } : {}),
      limit: 32, ...(cursor == null ? {} : { cursor }) });
  }

  read(ref, view, offset, signal) {
    return this.call("jobs.read", { ref, view, offset: String(offset),
      limit: PAGE_BYTES, encoding: "base64" }, { signal });
  }

  async recover(key) {
    const view = await this.owner.snapshot();
    return this.owner.control(this.origin, view.instance, "operations.get", { operation_key: key });
  }
}

// Snapshot is already validated for the exact requested reference by Rust.
function jobSnapshot(value, ref) {
  if (value?.status !== "snapshot") throw new Error("The original Job snapshot is unavailable.");
  const job = value.value?.job;
  if (!job || (job.ref ?? job.execution_ref) !== ref)
    throw new Error("Job snapshot differs from the original reference.");
  return job;
}

function safeText(text) {
  return text.replace(/[\x00-\x08\x0b-\x1f\x7f-\x9f\u202a-\u202e\u2066-\u2069]/g,
    c => "\\u" + c.charCodeAt(0).toString(16).padStart(4, "0"));
}

function isSettled(snapshot) {
  if (snapshot.value.kind === "finite") return snapshot.value.job.settled;
  const turn = snapshot.value.job.observation;
  return !turn || turn.status !== "running";
}

// Each read addresses an absolute raw byte range. A null next_offset means
// current retained end, not EOF. The decoder carries split UTF-8 sequences
// across pages; the preview is explicitly lossy for non-UTF-8 bytes.
async function observeJob(jobs, ref, initial, stream, signal, render) {
  let snapshot = initial;
  jobSnapshot(snapshot, ref);
  let offset = 0n, text = "", page, note = "", streamFailure;
  const decoder = new StringDecoder("utf8");
  let calls = 0;
  const display = () => render({ snapshot, stream, offset: String(offset), text,
    note, page, streamFailure });
  while (!signal.aborted && calls < WATCH_CALLS) {
    if (stream && !streamFailure) {
      do {
        try {
          page = await jobs.read(stream.ref, stream.view, offset, signal);
        } catch (error) {
          if (signal.aborted) throw error;
          // Root metadata and node output have separate authority. Stop the
          // stream, discard its cached bytes, and recheck root observation.
          streamFailure = "Stream unavailable; cached output discarded. No read retried.";
          text = ""; page = undefined; offset = 0n;
          const next = await jobs.get(ref, snapshot.version, signal);
          if (next.status === "snapshot") { jobSnapshot(next, ref); snapshot = next; }
          else if (next.status !== "unchanged") throw new Error("Original Job observation changed or is unavailable.");
          display();
          break;
        }
        const bytes = Buffer.from(page.base64, "base64");
        const end = offset + BigInt(bytes.length);
        // Rust validates the response range; preserve decimal counters as-is.
        if (end > BigInt(MAX_DISPLAY_BYTES)) {
          note = "Local output preview limit reached. Retained output was not acknowledged.";
          display();
          return;
        }
        text += safeText(decoder.write(bytes));
        offset = end;
        if (page.writer_finished && page.next_offset == null) text += safeText(decoder.end());
        display();
      } while (page.next_offset != null && !signal.aborted);
    } else display();
    if (isSettled(snapshot) && (!stream || streamFailure || page.writer_finished && page.next_offset == null)) {
      note = snapshot.value.kind === "turn" && !snapshot.value.job.observation ?
        "Original Turn observation unavailable." : "Observation finished.";
      display();
      return;
    }
    if (signal.aborted) break;
    const next = await jobs.get(ref, snapshot.version, signal);
    calls++;
    if (next.status === "stale") throw new Error("Original Job observation version is stale; inspect again explicitly.");
    if (next.status === "snapshot") {
      jobSnapshot(next, ref);
      snapshot = next;
    } else if (next.status !== "unchanged") throw new Error("Unexpected Job comparison.");
  }
  note = "Observation window ended. Reopen the original Job to inspect again.";
  display();
}

function jobText(ref, value) {
  const { snapshot, stream, offset, text, note, page, streamFailure } = value;
  const lines = ["AW · Original Job", ref, JSON.stringify(snapshot, null, 2)];
  if (stream) {
    lines.push("", "Stream: " + stream.ref + " · " + stream.view,
      "Preview: UTF-8; invalid bytes replaced, controls escaped. Read " + offset + " raw bytes.",
      "Retained: " + (page?.retained_bytes ?? "unknown") + " · Total: " + (page?.total_bytes ?? "unknown") +
      (page?.truncated ? " · truncated" : "") + (page?.writer_finished ? " · writer finished" : ""),
      "", streamFailure ?? text);
  }
  if (note) lines.push("", note);
  return lines.join("\n") + "\n";
}

module.exports = { Jobs, jobSnapshot, observeJob, jobText };
