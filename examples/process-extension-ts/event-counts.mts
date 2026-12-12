// One explicitly released page. The returned cursor is not permission to fetch another.
import { argv } from "node:process";
import { type ActionContext, defineAction, serveActions, serveTextActions } from "./actions.mts";
import { token } from "./discovery.mts";
import { serveEventHandler } from "./handlers.mts";
import { check, fields } from "./stdio.mts";

async function readPage(after: string, limit: number, ctx: ActionContext) {
  const page = await ctx.events.read(
    { owner: "meter", role: "event", id: "count", revision: "native.1", contract_version: 1 },
    after,
    limit,
  );
  return JSON.stringify(page);
}
const single = {
  id: "read",
  revision: "v1",
  contract_version: 1,
  requested_ports: ["events_read"] as const,
  run: (after: string, ctx: ActionContext) => readPage(after, 1, ctx),
};
const checkpoint = {
  ...single,
  input_schema: { type: "string" },
  parse(input: unknown) {
    check(typeof input === "string");
    return input;
  },
};
const args = argv.slice(2);
if (!args.length) {
  await serveTextActions({ name: "counts", revision: "demo.1", actions: [single] });
} else if (args.length === 1 && args[0] === "--handler") {
  // The checkpoint is released delivery input; reading the page needs its own grant.
  await serveEventHandler({ name: "counts", revision: "demo.3", handler: checkpoint });
} else {
  check(args.length === 1 && args[0] === "--page-size");
  await serveActions({
    name: "counts",
    revision: "demo.2",
    actions: [
      defineAction(checkpoint),
      defineAction({
        ...single,
        id: "page",
        input_schema: {
          type: "object",
          additionalProperties: false,
          required: ["after", "limit"],
          properties: {
            after: { type: "string", minLength: 1, maxLength: 128, pattern: "^[A-Za-z0-9_.:-]+$" },
            limit: { type: "integer", minimum: 1, maximum: 256 },
          },
        },
        parse(input) {
          const { after, limit } = fields(input, "after", "limit");
          check(typeof limit === "number" && Number.isInteger(limit) && limit >= 1 && limit <= 256);
          return { after: token(after), limit };
        },
        run: ({ after, limit }, ctx) => readPage(after, limit, ctx),
      }),
    ],
  });
}
