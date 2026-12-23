import { utf8Bytes } from "../model.js";

// Keep the question and excerpt together in one ordinary private text Input.
export const FILE_QUESTION_LIMIT = 64 * 1024;

export function isOwnerFile(doc, local) {
  const data = doc?.data;
  return doc?.kind === "file" && Boolean(data && local) && !doc.delegated && !doc.remoteTargetId
    && !doc.blocked && !doc.pending && !doc.unavailable && doc.target.source_id === local.source_id
    && doc.target.scope_id === local.view_root?.id && data.context === doc.target.scope_id
    && data.path === doc.target.path && /^[a-f0-9]{64}$/.test(data.file_sha256);
}

export function reviewFileSource(doc, local, selection) {
  if (!isOwnerFile(doc, local)) {
    throw new Error("Ask about… requires a readable file in the owner’s working folder. Remote and delegated views are browse-only.");
  }
  const data = doc.data;
  const text = data.text;
  const { from, to } = selection || {};
  if (!Number.isSafeInteger(from) || !Number.isSafeInteger(to) || from < 0 || to < from || to > text.length) {
    throw new Error("Select a single range in the current file and try again.");
  }
  const whole = from === to;
  // CodeMirror offsets count UTF-16 code units with one position per line
  // break. Keep the original CRLF bytes, including at selection boundaries.
  let left = whole ? 0 : from, right = whole ? text.length : to;
  if (!whole) {
    for (let i = text.indexOf("\r\n"); i !== -1 && i < right; i = text.indexOf("\r\n", i + 2)) {
      if (i < left) left++;
      right++;
    }
  }
  const excerpt = text.slice(left, right);
  if (right > text.length || !excerpt || excerpt.includes("\0") || /^[\uDC00-\uDFFF]|[\uD800-\uDBFF]$/.test(excerpt)) {
    throw new Error("Select a non-empty range of complete text characters.");
  }
  const start = utf8Bytes(text.slice(0, left)), bytes = utf8Bytes(excerpt);
  const lines = selection.first === selection.last ? "Line " + selection.first : "Lines " + selection.first + "–" + selection.last;
  const label = whole ? "Entire file" : lines;
  const attachment = "File: " + JSON.stringify(data.path) + " · " + label + "\n" + excerpt;
  if (utf8Bytes(attachment) + 3 > FILE_QUESTION_LIMIT) {
    throw new Error("The question and code must fit in 64 KiB. Select a smaller section.");
  }
  return {
    whole, bytes, label, attachment,
    file: { source_id: doc.target.source_id, scope_id: doc.target.scope_id, path: data.path,
      sha256: data.file_sha256, start, end: start + bytes },
  };
}
