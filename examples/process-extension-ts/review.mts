import { serveViewOffer } from "./discovery.mts";

await serveViewOffer({
  name: "review",
  revision: "demo.1",
  views: [{
    id: "brief",
    revision: "v1",
    contract_version: 1,
    input_schema: { type: "object", properties: {}, additionalProperties: false },
    result_schema: { type: "string", maxLength: 256 },
    requested_ports: ["state_read"],
  }],
});
