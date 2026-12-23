// JSON preserves exact line endings, trailing spaces and tabs. Escape invisible format controls too.
const hidden = /[\p{Cf}\p{Zl}\p{Zp}\u007f-\u009f]/u;
export function escapeHidden(text) {
  return text.replace(/[\p{Cf}\p{Zl}\p{Zp}\u007f-\u009f]/gu, char =>
    char.split("").map(unit => "\\u" + unit.charCodeAt(0).toString(16).padStart(4, "0")).join(""));
}

export function quoted(text) {
  return escapeHidden(JSON.stringify(text));
}

// Keep line endings visible while preserving the line structure of the comparison.
export function escapedLines(text) {
  return (text.match(/[^\n]*\n|[^\n]+$/gu) || []).map(quoted).join("\n");
}

export function needsEscapes(text, controls = /[\0-\x08\x0b-\x1f]/u) {
  return hidden.test(text) || controls.test(text);
}

// Retain the owner's two line-number spaces. An excerpt is not a whole file;
// separators and metadata have no source line. Never infer a range from text.
export function reviewToDocuments(review = {}) {
  const before = [], after = [], oldLines = [], newLines = [], hunks = [];
  let added = 0, removed = 0, file = "", hunk;
  for (const line of review.lines || []) {
    const kind = String(line.kind || "").toLowerCase();
    let text = String(line.text || "");
    if (kind === "header") {
      if (text.startsWith("diff --")) file = text;
      hunk = null;
      continue;
    }
    if (kind === "notice") continue;
    if (kind === "hunk") {
      if (hunks.length) {
        before.push("⋯"); after.push("⋯");
        oldLines.push(null); newLines.push(null);
      }
      hunk = { file, header: text, before: null, after: null };
      hunks.push(hunk);
      continue;
    }
    if (text.startsWith("+") || text.startsWith("-") || text.startsWith(" ")) text = text.slice(1);
    if (kind === "added") added++;
    else {
      before.push(text);
      oldLines.push(line.old);
      if (hunk) hunk.before ??= before.length;
    }
    if (kind === "removed") removed++;
    else {
      after.push(text);
      newLines.push(line.new);
      if (hunk) hunk.after ??= after.length;
    }
  }
  if (!before.length && !after.length) {
    const raw = (review.lines || []).map(line => String(line.text || "")).join("\n");
    before.push(raw); after.push(raw);
  }
  return {
    before: before.join("\n"), after: after.join("\n"), oldLines, newLines,
    summary: { hunks, added, removed, truncated: review.truncated, binary: review.binary },
  };
}
