// Separate releases for reading a page and publishing one host-approved count.
import { argv } from "node:process";
import { type ActionContext, defineAction, serveActions, serveTextActions } from "./actions.mts";
import { token } from "./discovery.mts";
import { defineEventReader, type EventPin } from "./event-read.mts";
import { serveEventHandler } from "./handlers.mts";
import { check, fields } from "./stdio.mts";

const meter: EventPin = {
  owner: "meter",
  role: "event",
  id: "count",
  revision: "native.1",
  contract_version: 1,
};
async function readPage(after: string, limit: number, ctx: ActionContext) {
  const page = await ctx.events.read(meter, after, limit);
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
} else if (args.length === 1 && args[0] === "--publish") {
  await serveActions({
    name: "counts",
    revision: "demo.5",
    actions: [defineAction({
      id: "record",
      revision: "v1",
      contract_version: 1,
      requested_ports: ["events_publish"],
      input_schema: {
        type: "object",
        required: ["n"],
        additionalProperties: false,
        properties: { n: { type: "integer" } },
      },
      parse(input) {
        const { n } = fields(input, "n");
        check(typeof n === "number" && Number.isSafeInteger(n));
        return n;
      },
      run: (n, ctx) => ctx.events.publish(meter, { n }),
    })],
  });
} else if (args.length === 1 && (args[0] === "--total" || args[0] === "--typed-total")) {
  const counts = defineEventReader(meter, ({ n }) => {
    check(typeof n === "number" && Number.isSafeInteger(n));
    return n;
  });
  const summarize = async (after: string, ctx: ActionContext) => {
    const { cursor, events } = await counts(ctx.events, after, 2);
    const total = events.reduce((sum, row) => sum + row.data, 0);
    check(Number.isSafeInteger(total));
    return { cursor, ids: events.map((e) => e.id), total };
  };
  if (args[0] === "--total") {
    await serveTextActions({
      name: "counts",
      revision: "demo.4",
      actions: [{
        ...single,
        id: "total",
        run: async (after, ctx) => JSON.stringify(await summarize(after, ctx)),
      }],
    });
  } else {
    await serveActions({
      name: "counts",
      revision: "demo.6",
      actions: [defineAction({
        ...checkpoint,
        id: "summary",
        result_schema: {
          type: "object",
          additionalProperties: false,
          required: ["cursor", "ids", "total"],
          properties: {
            cursor: { type: "string" },
            ids: { type: "array", items: { type: "string" }, maxItems: 2 },
            total: { type: "integer" },
          },
        },
        parseResult(value) {
          const { cursor, ids, total } = fields(value, "cursor", "ids", "total");
          check(
            Array.isArray(ids) && ids.length <= 2 && typeof total === "number" && Number.isSafeInteger(total),
          );
          return { cursor: token(cursor), ids: ids.map(token), total };
        },
        run: summarize,
      })],
    });
  }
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
