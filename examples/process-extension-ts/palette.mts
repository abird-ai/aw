// Host-selected presentation only. An answer is not authority for another action.
import { serveTextActions } from "./actions.mts";

const version = { revision: "r1", contract_version: 1, requested_ports: ["ui"] } as const;
await serveTextActions({
  name: "palette",
  revision: "demo.1",
  actions: [
    { id: "notice", ...version, run: (text, ctx) => ctx.ui.notify(text) },
    {
      id: "preview",
      ...version,
      async run(prompt, ctx) {
        return await ctx.ui.confirm(prompt) ? "show" : "hide";
      },
    },
    {
      id: "layout",
      ...version,
      async run(prompt, ctx) {
        return await ctx.ui.select(prompt, ["compact", "wide"]) ?? "dismissed";
      },
    },
  ],
});
