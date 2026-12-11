// ABI 3 author surface for declarative Views. No callback or host-port dispatch.
import { Buffer } from "node:buffer";
import { check, fields, frames, MANIFEST, object, type ObjectValue, writeFrame } from "./stdio.mts";

const readPorts = ["tools_inspect", "state_read", "events_read", "settings_get", "models_read"] as const;
type ReadPort = typeof readPorts[number];
type Schema = ObjectValue | boolean;
export type ViewOffer = {
  name: string;
  revision: string;
  views: readonly {
    id: string;
    revision: string;
    contract_version: number;
    input_schema: Schema;
    result_schema: Schema;
    requested_ports: readonly ReadPort[];
  }[];
};

function token(value: unknown): string {
  check(typeof value === "string" && value.length > 0 && value.length <= 128 && !/[^\w.:-]/u.test(value));
  return value;
}
function schema(value: Schema): Schema {
  // Capture the JSON value once. The host still compiles it offline before accepting the offer.
  const encoded = JSON.stringify(value);
  check(typeof encoded === "string" && Buffer.byteLength(encoded) <= 16 * 1024);
  const data: unknown = JSON.parse(encoded);
  return typeof data === "boolean" ? data : object(data);
}
function prepare(offer: ViewOffer) {
  fields(offer, "name", "revision", "views");
  const name = token(offer.name), revision = token(offer.revision);
  check(Array.isArray(offer.views) && offer.views.length <= 16);
  const ids = new Set<string>();
  const definitions = Array.from(offer.views, (view: ViewOffer["views"][number]) => {
    fields(view, "id", "revision", "contract_version", "input_schema", "result_schema", "requested_ports");
    const id = token(view.id), contract = view.contract_version;
    check(!ids.has(id) && Number.isInteger(contract) && contract >= 1 && contract <= 0xffff_ffff);
    ids.add(id);
    check(Array.isArray(view.requested_ports) && view.requested_ports.length <= readPorts.length);
    const ports = [...view.requested_ports];
    check(ports.every((p) => readPorts.includes(p)) && new Set(ports).size === ports.length);
    return {
      definition: {
        owner: name,
        role: "view",
        id,
        revision: token(view.revision),
        contract_version: contract,
      },
      input_schema: schema(view.input_schema),
      result_schema: schema(view.result_schema),
      requested_ports: ports,
    };
  });
  const manifest = { name, revision, definitions };
  check(Buffer.byteLength(JSON.stringify(manifest)) <= MANIFEST);
  return manifest;
}

/** Answer one host describe. A queued invoke is never serviced, even after a successful offer. */
export async function serveViewOffer(offer: ViewOffer): Promise<void> {
  const manifest = prepare(offer);
  for await (const frame of frames({ allowCR: false })) {
    const req = fields(frame, "v", "id", "method", "params");
    const id = req.id;
    check(
      req.v === 3 && req.method === "describe" && typeof id === "string" &&
        /^h:[1-9][0-9]{0,19}$/u.test(id) && BigInt(id.slice(2)) <= 0xffff_ffff_ffff_ffffn,
    );
    const selected = token(fields(req.params, "extension").extension);
    await writeFrame(
      selected === manifest.name
        ? { v: 3, id, ok: true, result: manifest }
        : { v: 3, id, ok: false, error: "permission_denied" },
    );
    return;
  }
}
