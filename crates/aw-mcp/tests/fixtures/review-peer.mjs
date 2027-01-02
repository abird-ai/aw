// Private stdio test peer. The resource proves prompt resolution occurred
// on this same connection; listing alone cannot change its value.
import { createInterface } from "node:readline";

let selected = "unresolved";
const uri = "docs://review/result";
const text = (text) => ({ type: "text", text });
const replies = {
  initialize: () => ({
    protocolVersion: "2025-11-25",
    capabilities: { tools: { listChanged: true }, prompts: { listChanged: true }, resources: {} },
    serverInfo: { name: "review", version: "1" },
  }),
  "tools/list": () => ({
    tools: ["lookup", "write"].map((name) => ({
      name,
      inputSchema: { type: "object", properties: {}, additionalProperties: false },
    })),
  }),
  "prompts/list": () => ({
    prompts: [
      { name: "review", arguments: [{ name: "path", required: true }] },
      { name: "unselected" },
    ],
  }),
  "prompts/get": ({ arguments: args }) => {
    selected = args.path;
    return {
      messages: [
        { role: "user", content: text(selected) },
        { role: "assistant", content: text("untrusted reply") },
      ],
    };
  },
  "resources/list": () => ({
    resources: [{ name: "result", uri }, { name: "other", uri: "docs://review/other" }],
  }),
  "resources/templates/list": () => ({
    resourceTemplates: [{ name: "document", uriTemplate: "docs://review/{name}" }],
  }),
  "resources/read": ({ uri: requested }) => {
    if (requested !== uri) throw new Error("unselected URI reached the peer");
    return ({ contents: [{ uri, text: selected, mimeType: "text/plain" }] });
  },
};
for await (const line of createInterface({ input: process.stdin })) {
  const { id, method, params } = JSON.parse(line);
  if (id === undefined) continue;
  if (method === "resources/read" && selected === "src/lib.rs") {
    for (const kind of ["prompts", "tools"]) {
      process.stdout.write(JSON.stringify({ jsonrpc: "2.0", method: "notifications/" + kind + "/list_changed" }) + "\n");
    }
  }
  const answer = Object.hasOwn(replies, method)
    ? { result: replies[method](params) }
    : { error: { code: -32601, message: "unsupported" } };
  process.stdout.write(JSON.stringify({ jsonrpc: "2.0", id, ...answer }) + "\n");
}
