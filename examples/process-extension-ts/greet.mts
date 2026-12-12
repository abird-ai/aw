import { serveTextActions } from "./actions.mts";

await serveTextActions({
  name: "greeter",
  revision: "demo.1",
  actions: [{
    id: "hello",
    revision: "r1",
    contract_version: 1,
    requested_ports: ["settings_get"],
    async run(name, ctx) {
      const greeting = await ctx.settings.get("greeting");
      return `${typeof greeting === "string" ? greeting : "Hello"}, ${name}!`;
    },
  }],
});
