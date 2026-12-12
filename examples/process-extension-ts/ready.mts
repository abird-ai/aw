import { argv } from "node:process";
import { type EventHandler, serveActionHandler, serveEventHandler } from "./handlers.mts";
import { check, fields } from "./stdio.mts";

// The host releases only count. No Event subject, receipt, settings or ACK capability.
const handler: EventHandler<number> = {
  id: "report",
  revision: "v1",
  contract_version: 1,
  requested_ports: [],
  input_schema: {
    type: "object",
    additionalProperties: false,
    required: ["count"],
    properties: { count: { type: "integer", minimum: 0, maximum: Number.MAX_SAFE_INTEGER } },
  },
  parse(released) {
    const { count } = fields(released, "count");
    check(typeof count === "number" && Number.isSafeInteger(count) && count >= 0);
    return count;
  },
  run(count) {
    return `Ready: ${count}`;
  },
};
const args = argv.slice(2);
if (!args.length) {
  await serveEventHandler({ name: "ready", revision: "demo.1", handler });
} else {
  check(args.length === 1 && args[0] === "--with-action");
  await serveActionHandler({
    name: "ready",
    revision: "demo.2",
    handler,
    actions: [{
      id: "report",
      revision: "v1",
      contract_version: 1,
      requested_ports: ["settings_get"],
      async run(note, ctx) {
        const prefix = await ctx.settings.get("prefix");
        return `${typeof prefix === "string" ? prefix : "Note"}: ${note}`;
      },
    }],
  });
}
