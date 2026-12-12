import { serveEventHandler } from "./handlers.mts";
import { check, fields } from "./stdio.mts";

// The host releases only count. No Event subject, receipt, settings or ACK capability.
await serveEventHandler({
  name: "ready",
  revision: "demo.1",
  handler: {
    id: "report",
    revision: "v1",
    contract_version: 1,
    requested_ports: [],
    input_schema: {
      type: "object",
      additionalProperties: false,
      required: ["count"],
      properties: { count: { type: "integer", minimum: 0, maximum: Number.MAX_SAFE_INTEGER } },
    },
    parse(released) {
      const { count } = fields(released, "count");
      check(typeof count === "number" && Number.isSafeInteger(count) && count >= 0);
      return count;
    },
    run(count) {
      return `Ready: ${count}`;
    },
  },
});
