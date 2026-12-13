import { defineTextAction } from "./actions.mts";
import { defineStatus, serveMembers } from "./callbacks.mts";
import { check, fields } from "./stdio.mts";
import type { InertDefinition } from "./discovery.mts";

const version = { revision: "r1", contract_version: 1 };
const declarations: InertDefinition[] = process.argv.includes("--definitions")
  ? [
    { ...version, role: "resource", id: "welcome", input_schema: true, result_schema: true },
    { ...version, role: "event", id: "greeted", input_schema: { type: "object" }, result_schema: true },
    { ...version, role: "setting", id: "greeting", input_schema: { type: "string" }, result_schema: true },
    {
      ...version,
      role: "state",
      id: "count",
      input_schema: { type: "integer", minimum: 0 },
      result_schema: true,
      state: { namespace: "greeter", schema_version: 2, semantics: "total" },
    },
  ]
  : [];

const status = defineStatus({
  ...version,
  id: "hello",
  input_schema: { type: "object" },
  parse(value) {
    const input = fields(value, "slot", "status");
    check(input.slot === "left-status" && typeof input.status === "string");
    return input.status;
  },
  run: (status) => `Hello: ${status}`,
});

await serveMembers({
  name: "greeter",
  revision: declarations.length ? "demo.2" : "demo.1",
  members: [
    defineTextAction({
      id: "hello",
      ...version,
      requested_ports: ["settings_get"],
      async run(name, ctx) {
        const greeting = await ctx.settings.get("greeting");
        return `${typeof greeting === "string" ? greeting : "Hello"}, ${name}!`;
      },
    }),
    ...declarations.length ? [status] : [],
  ],
}, declarations);
