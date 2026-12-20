// One standalone Action using a native host's explicitly released State key.
import { defineAction, serveActions } from "./actions.mts";
import { decimalU64 } from "./discovery.mts";
import { check, fields, object } from "./stdio.mts";

function count(value: unknown): number {
  check(typeof value === "number" && Number.isSafeInteger(value) && value >= 0);
  return value;
}

await serveActions({
  name: "counter",
  revision: "demo.1",
  actions: [defineAction({
    id: "count",
    revision: "v1",
    contract_version: 1,
    requested_ports: ["state_read", "state_append"],
    input_schema: { oneOf: [
      { type: "object", maxProperties: 0 },
      {
        type: "object",
        required: ["seq", "count"],
        additionalProperties: false,
        properties: { seq: { type: "string" }, count: { type: "integer", minimum: 0 } },
      },
    ] },
    parse(input) {
      if (Object.keys(object(input)).length === 0) return null;
      const value = fields(input, "seq", "count");
      return { seq: decimalU64(value.seq), count: count(value.count) };
    },
    async run(update, { state }) {
      if (update) return (await state.append("count", update.seq, update.count)).toString();
      const current = await state.get("count");
      return current.seq === 0n ? "absent" : `${current.seq}:${count(current.value)}`;
    },
  })],
});
