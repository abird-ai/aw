// A read and a host-approved change are separate offers, not an inference port.
import { argv } from "node:process";
import { serveTextActions } from "./actions.mts";
import { check } from "./stdio.mts";

const select = argv.length === 3 && argv[2] === "--select";
check(select || argv.length === 2);
if (select) {
  await serveTextActions({
    name: "choices",
    revision: "demo.2",
    actions: [{
      id: "choose",
      revision: "r1",
      contract_version: 1,
      requested_ports: ["models_select"],
      async run(model, ctx) {
        await ctx.models.select(model);
        return model;
      },
    }],
  });
} else {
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
}
