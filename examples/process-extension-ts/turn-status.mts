// Summarize one exact Turn snapshot approved by the native parent Tool.
import { defineAction, serveActions } from "./actions.mts";
import { readPin } from "./discovery.mts";
import { check, fields, object } from "./stdio.mts";

await serveActions({
  name: "timeline",
  revision: "demo.1",
  actions: [defineAction({
    id: "status",
    revision: "v1",
    contract_version: 1,
    requested_ports: ["tools_call"],
    input_schema: {
      type: "object",
      required: ["tool", "arguments"],
      additionalProperties: false,
      properties: { tool: { type: "object" }, arguments: { type: "object" } },
    },
    parse(input) {
      const request = fields(input, "tool", "arguments");
      const tool = readPin(request.tool, "tool");
      check(
        tool.owner === "trusted-host" && tool.id === "jobs_get" &&
          tool.revision === "aw-jobs-v1" && tool.contract_version === 1,
      );
      const { ref } = fields(request.arguments, "ref");
      check(typeof ref === "string" && /\/t:[0-9]+$/.test(ref));
      return { tool, ref };
    },
    async run({ tool, ref }, ctx) {
      const { output } = await ctx.tools.call(tool, { ref });
      if (output.is_error || output.truncated) return "Status unavailable";
      const result = object(JSON.parse(output.content));
      const turn = object(result.value);
      check(result.status === "snapshot" && turn.kind === "turn" && object(turn.job).execution_ref === ref);
      const activity = object(turn.activity);
      return activity.state === "settled" ? `Settled: ${activity.outcome}` : "Active";
    },
  })],
});
