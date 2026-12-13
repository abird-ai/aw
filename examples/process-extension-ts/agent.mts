// Trusted ABI 3 peer. One Tool, three independent gate selections and a host-only Action.
import { defineAgentGate, defineAgentTool, defineAgentView, serveMembers } from "./callbacks.mts";
import { defineTextAction } from "./actions.mts";
import { check, fields } from "./stdio.mts";

const version = { revision: "r1", contract_version: 1 };
const object = { type: "object" };
let calls = 0, completed = 0;

const views = process.argv.includes("--with-view")
  ? [defineAgentView({
    ...version,
    id: "count",
    input_schema: object,
    parse(value) {
      const { title, lifecycle, admission } = fields(value, "title", "lifecycle", "admission");
      check(typeof title === "string" && typeof lifecycle === "string" && typeof admission === "string");
      return { title, lifecycle, admission };
    },
    run: ({ title, lifecycle, admission }) => `${title} (${lifecycle}/${admission})`,
  })]
  : [];

await serveMembers({
  name: "scribe",
  revision: views.length ? "demo.2" : "demo.1",
  members: [
    ...views,
    defineAgentGate("prompt_hook", {
      ...version,
      id: "prompt",
      input_schema: object,
      parse(value) {
        const { prompt } = fields(value, "prompt");
        check(typeof prompt === "string");
        return prompt;
      },
      run: (prompt) => prompt === "block" ? "veto" : "allow",
    }),
    defineAgentGate("tool_call_hook", {
      ...version,
      id: "proposal",
      input_schema: object,
      parse: (value) => fields(value, "tool", "id"),
      run: ({ tool, id }) => tool === "ext__scribe__count" && id !== "decline" ? "allow" : "veto",
    }),
    defineAgentTool({
      ...version,
      id: "count",
      input_schema: {
        type: "object",
        properties: { text: { type: "string" } },
        required: ["text"],
        additionalProperties: false,
      },
      parse(value) {
        const { text } = fields(value, "text");
        check(typeof text === "string");
        return text;
      },
      run(text) {
        calls++;
        return String(Array.from(text).length);
      },
    }),
    defineAgentGate("tool_result_hook", {
      ...version,
      id: "result",
      input_schema: object,
      parse: (value) => fields(value, "tool", "id", "is_error", "truncated"),
      run({ is_error, truncated }) {
        if (!is_error && !truncated) completed++;
        return "allow";
      },
    }),
    defineTextAction({
      ...version,
      id: "count",
      requested_ports: [],
      run: () => `${calls}/${completed}`,
    }),
  ],
});
