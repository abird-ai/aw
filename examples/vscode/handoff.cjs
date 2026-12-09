// Explicit offline CLI client. Git content, authority and receipts stay in AW.
const { callJson, requireAbsolutePaths } = require("./owner.cjs");

const isRequestKey = key => typeof key === "string" && /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/.test(key);
const isDigest = value => typeof value === "string" && /^[0-9a-f]{64}$/.test(value);

class Handoff {
  constructor(executable, state, approval, parent) {
    requireAbsolutePaths([executable, state, approval],
      "Set absolute AW executable, handoff Store and private approval paths in User Settings.");
    if (typeof parent !== "string" || !/^\/d:[^/]+\/i:[^/]+\/p:[^/]+\/s:[^/]+$/.test(parent) || /[\x00-\x1f\x7f]/.test(parent))
      throw new Error("Set the exact canonical parent Sandbox ref in User Settings.");
    this.executable = executable;
    this.state = state;
    this.approval = approval;
    this.parent = parent;
  }

  call(key, flags) {
    if (!isRequestKey(key)) throw new Error("Enter the original handoff request UUID.");
    return callJson(this.executable, ["sandbox-derive", "--state-dir", this.state,
      this.approval, this.parent, key, ...flags], { timeout: 600000 });
  }

  async review(key) {
    const value = await this.call(key, ["--review"]);
    if (value.parent !== this.parent || !isDigest(value.review_digest) ||
        !Array.isArray(value.sources) || !value.sources.length)
      throw new Error("The handoff preview does not match the selected parent.");
    return value;
  }

  async confirm(key, review) {
    if (review.parent !== this.parent || !isDigest(review.review_digest))
      throw new Error("The handoff confirmation differs from the original preview.");
    return this.requireResult(await this.call(key, ["--review-digest", review.review_digest]));
  }

  async recover(key) {
    return this.requireResult(await this.call(key, ["--agent-recover"]));
  }

  requireResult(value) {
    if (value.parent !== this.parent || typeof value.ref !== "string" ||
        !value.ref.startsWith(this.parent.slice(0, this.parent.lastIndexOf("/s:")) + "/s:") ||
        value.ref === this.parent)
      throw new Error("The Sandbox receipt does not match the original parent.");
    return value;
  }
}

// Render AW's existing complete Review lines; never reconstruct or apply
// patches in the editor. Binary entries are shown as Git's binary patch.
function reviewText(client, key, review) {
  const lines = [
    "AW · Reviewed disk-state handoff",
    "Original request: " + key,
    "Parent: " + review.parent + " · revision " + review.parent_rev,
    "Store: " + JSON.stringify(client.state),
    "Review digest: " + review.review_digest,
    "",
    "Only the listed disk changes will be transferred. Unsaved buffers are not included.",
    "Creating a child does not change the current workspace or Agent.",
  ];
  for (const source of review.sources) {
    lines.push("", "Source: " + source.name, "Repository: " + JSON.stringify(source.repository),
      "Destination: " + JSON.stringify(source.target), "Base: " + source.base,
      "Selected untracked: " + JSON.stringify(source.selected_untracked),
      "Staged tree: " + source.staged, "Working tree: " + source.working);
    for (const change of source.changes) {
      lines.push("", "--- " + change.change.group + " · " + change.path + " (" + change.basis + ")" +
        (change.binary ? " [binary patch]" : ""));
      for (const line of change.lines) lines.push(line.text);
    }
  }
  return lines.join("\n") + "\n";
}

module.exports = { Handoff, isRequestKey, reviewText };
