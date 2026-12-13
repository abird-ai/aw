import { argv } from "node:process";
import { serveTextActions } from "./actions.mts";
import { check } from "./stdio.mts";

// Pins only. The host chooses the registrations; this Action cannot call them.
const args = argv.slice(2);
const withModels = args.length === 1 && args[0] === "--with-models";
const live = args.length === 1 && args[0] === "--live";
const focus = args.length === 1 && args[0] === "--focus";
check(!args.length || withModels || live || focus);
if (focus) {
  await serveTextActions({
    name: "inventory",
    revision: "demo.4",
    actions: [{
      id: "focus",
      revision: "v1",
      contract_version: 1,
      requested_ports: ["tools_inspect", "tools_set_visible"],
      async run(owner, ctx) {
        const keep = (await ctx.tools.visible()).filter((p) => p.owner === owner);
        await ctx.tools.setVisible(keep);
        return JSON.stringify(keep);
      },
    }],
  });
} else {
  await serveTextActions({
    name: "inventory",
    revision: live ? "demo.3" : withModels ? "demo.2" : "demo.1",
    actions: [{
      id: "list",
      revision: live ? "v3" : withModels ? "v2" : "v1",
      contract_version: 1,
      requested_ports: withModels ? ["tools_inspect", "models_read"] : ["tools_inspect"],
      async run(input, ctx) {
        if (live) {
          check(input === "visible" || input === "callable" || input === "registered");
          return JSON.stringify(await ctx.tools[input]());
        }
        const tools = await ctx.tools.registered();
        return JSON.stringify(withModels ? { tools, models: await ctx.models.read() } : tools);
      },
    }],
  });
}
