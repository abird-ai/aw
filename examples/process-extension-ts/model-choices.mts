// Inspection only. This peer receives neither an account descriptor nor a selection capability.
import { serveTextActions } from "./actions.mts";

await serveTextActions({
  name: "choices",
  revision: "demo.1",
  actions: [{
    id: "list",
    revision: "r1",
    contract_version: 1,
    requested_ports: ["models_read"],
    async run(_input, ctx) {
      const { models, selected } = await ctx.models.read();
      return JSON.stringify({ models, selected });
    },
  }],
});
