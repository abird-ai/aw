// Trusted ABI 3 peer. One Tool, independent gates and host-selected callbacks.
import {
  defineAgentGate,
  defineAgentTool,
  defineAgentView,
  definePromptFilter,
  defineToolGate,
  serveMembers,
} from "./callbacks.mts";
import type { DefinitionPin } from "./discovery.mts";
import { defineTextAction } from "./actions.mts";
import { check, fields } from "./stdio.mts";
import { findings, reviewMembers } from "./findings.mts";

const version = { revision: "r1", contract_version: 1 };
const object = { type: "object" };
let calls = 0, completed = 0;

const locations = process.argv.includes("--review-locations");
const review = locations || process.argv.includes("--review");
const views = review || process.argv.includes("--with-view")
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

const scoped = process.argv.includes("--with-tool-gates");
check(!review || !scoped);
const prompt = {
  ...version,
  id: "prompt",
  input_schema: object,
  parse(value: unknown) {
    const { prompt } = fields(value, "prompt");
    check(typeof prompt === "string");
    return prompt;
  },
};
const proposal = {
  ...version,
  id: "proposal",
  input_schema: object,
  parse: (value: unknown) => fields(value, "tool", "id"),
};
const result = {
  ...version,
  id: "result",
  input_schema: object,
  parse: (value: unknown) => fields(value, "tool", "id", "is_error", "truncated"),
};
const count = (pin: DefinitionPin<"tool">) =>
  pin.owner === "scribe" && pin.id === "count" && pin.revision === "r1" && pin.contract_version === 1;

await serveMembers({
  name: "scribe",
  revision: locations ? "review.2" : review ? "review.1" : scoped ? "demo.3" : views.length ? "demo.2" : "demo.1",
  members: [
    ...views,
    scoped
      ? definePromptFilter({
        ...prompt,
        async run(input, { tools }) {
          if (!(await tools.visible()).some(count)) return "veto";
          if (input === "quiet") await tools.setVisible([]);
          return "allow";
        },
      })
      : defineAgentGate("prompt_hook", {
        ...prompt,
        run: (input) => input === "block" ? "veto" : "allow",
      }),
    scoped
      ? defineToolGate("tool_call_hook", {
        ...proposal,
        async run({ tool }, { tools }) {
          return tool === "ext__scribe__count" && (await tools.visible()).some(count) ? "allow" : "veto";
        },
      })
      : defineAgentGate("tool_call_hook", {
        ...proposal,
        run: ({ tool, id }) => tool === "ext__scribe__count" && id !== "decline" ? "allow" : "veto",
      }),
    defineAgentTool({
      ...version,
      revision: locations ? "whitespace.2" : review ? "whitespace.1" : version.revision,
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
        if (!review) return String(Array.from(text).length);
        const lines = text.split(/\r?\n/u);
        const flagged = (line: string) => /[ \t]$/u.test(line);
        const n = lines.filter(flagged).length;
        if (!locations) return String(n);
        return n ? `${n} (first: line ${lines.findIndex(flagged) + 1})` : "0 (clean)";
      },
    }),
    scoped
      ? defineToolGate("tool_result_hook", {
        ...result,
        async run({ is_error, truncated }, { tools }) {
          if (!(await tools.visible()).some(count)) return "veto";
          if (!is_error && !truncated) completed++;
          return "allow";
        },
      })
      : defineAgentGate("tool_result_hook", {
        ...result,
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
    ...(review ? reviewMembers(process.argv.includes("--withhold-reply")) : []),
  ],
}, review ? [findings] : []);
