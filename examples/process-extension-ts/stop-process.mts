// A host-selected live Process, not a PID or a choice of Job.
import { serveTextActions } from "./actions.mts";

await serveTextActions({
  name: "cleanup",
  revision: "demo.1",
  actions: [{
    id: "request",
    revision: "v1",
    contract_version: 1,
    requested_ports: ["process_control"],
    async run(alias, ctx) {
      return await ctx.process.stop(alias);
    },
  }],
});
