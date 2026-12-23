import { MAX_PROMPT_BYTES, utf8Bytes } from "../model.js";

// Plan against an immutable tab-local map. Install only after the owner
// confirms the exact branch switch and the composer is still unchanged.
export function exchangeDrafts(drafts, from, to, outgoing) {
  const incoming = drafts.get(to);
  if (outgoing && !from && incoming) {
    throw new Error("This branch already has a draft. Finish or clear your current draft before switching.");
  }
  if (outgoing && from && drafts.has(from)) {
    throw new Error("Restore or discard the other draft for this branch before switching.");
  }
  const next = new Map(drafts);
  next.delete(to);
  if (outgoing && from) {
    if (next.size >= 16) throw new Error("16 drafts in this tab. Return to a branch with a draft or clear the current draft first.");
    if (utf8Bytes(outgoing.text) > MAX_PROMPT_BYTES) throw new Error("Shorten this draft to 128 KiB before switching.");
    next.set(from, outgoing);
  }
  return { drafts: next, incoming };
}
