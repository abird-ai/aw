import { argv } from "node:process";
import { type ActionContext, defineAction } from "./actions.mts";
import {
  defineEventHandler,
  type EventHandler,
  serveActionHandler,
  serveEventHandler,
  serveHandlerSet,
} from "./handlers.mts";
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
} else if (args.length === 1 && args[0] === "--with-models") {
  await serveEventHandler({
    name: "ready",
    revision: "demo.4",
    handler: {
      ...handler,
      revision: "v2",
      requested_ports: ["models_read"],
      async run(count, ctx) {
        const { models, selected } = await ctx.models.read();
        return JSON.stringify({ count, models, selected });
      },
    },
  });
} else if (args.length === 1 && args[0] === "--two-handlers") {
  await serveHandlerSet({
    name: "ready",
    revision: "demo.3",
    actions: [],
    handlers: [
      defineEventHandler(handler),
      defineEventHandler({
        id: "title",
        revision: "v1",
        contract_version: 1,
        input_schema: { type: "string", minLength: 1, maxLength: 80 },
        requested_ports: [],
        parse(released) {
          check(typeof released === "string" && released.length > 0 && released.length <= 80);
          return released;
        },
        run(title) {
          return `Title: ${title}`;
        },
      }),
    ],
  });
} else {
  const typed = args[0] === "--typed-action";
  check(args.length === 1 && (typed || args[0] === "--with-action"));
  const action = {
    id: "report",
    revision: "v1",
    contract_version: 1,
    requested_ports: ["settings_get"] as const,
    async run(note: string, ctx: ActionContext) {
      const prefix = await ctx.settings.get("prefix");
      return `${typeof prefix === "string" ? prefix : "Note"}: ${note}`;
    },
  };
  await serveActionHandler({
    name: "ready",
    revision: typed ? "demo.5" : "demo.2",
    handler,
    actions: [
      typed
        ? defineAction({
          ...action,
          revision: "v2",
          input_schema: {
            type: "object",
            additionalProperties: false,
            required: ["title"],
            properties: { title: { type: "string", minLength: 1, maxLength: 80 } },
          },
          parse(input) {
            const { title } = fields(input, "title");
            check(typeof title === "string" && title.length > 0 && title.length <= 80);
            return title;
          },
        })
        : action,
    ],
  });
}
