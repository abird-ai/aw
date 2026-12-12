// One explicitly released page. The returned cursor is not permission to fetch another.
import { serveTextActions } from "./actions.mts";

await serveTextActions({
  name: "counts",
  revision: "demo.1",
  actions: [{
    id: "read",
    revision: "v1",
    contract_version: 1,
    requested_ports: ["events_read"],
    async run(after, ctx) {
      const page = await ctx.events.read(
        { owner: "meter", role: "event", id: "count", revision: "native.1", contract_version: 1 },
        after,
        1,
      );
      return JSON.stringify(page);
    },
  }],
});
