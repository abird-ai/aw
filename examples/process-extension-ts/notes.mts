import { serveDefinitionOffer } from "./discovery.mts";

const count = { type: "integer", minimum: 0 };
const base = { revision: "v1", contract_version: 1 };
await serveDefinitionOffer({
  name: "notes",
  revision: "demo.1",
  definitions: [
    { ...base, role: "event", id: "count", input_schema: count, result_schema: true },
    {
      ...base,
      role: "state",
      id: "count",
      input_schema: count,
      result_schema: count,
      state: { namespace: "notes", schema_version: 2, semantics: "total_notes" },
    },
    {
      ...base,
      role: "event_handler",
      id: "indexer",
      input_schema: count,
      result_schema: { type: "null" },
      requested_ports: ["state_append"],
    },
  ],
});
