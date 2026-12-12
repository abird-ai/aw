import { serveTextActions } from "./actions.mts";

// Pins only. The host chooses the registrations; this Action cannot call them.
await serveTextActions({
  name: "inventory",
  revision: "demo.1",
  actions: [{
    id: "list",
    revision: "v1",
    contract_version: 1,
    requested_ports: ["tools_inspect"],
    async run(_input, ctx) {
      return JSON.stringify(await ctx.tools.registered());
    },
  }],
});
