// ABI 3 declaration authoring. No callback or host-port dispatch.
import { Buffer } from "node:buffer";
import { check, fields, frames, MANIFEST, object, type ObjectValue, writeFrame } from "./stdio.mts";

const readPorts = ["tools_inspect", "state_read", "events_read", "settings_get", "models_read"] as const;
const ports = [
  ...readPorts,
  "tools_call",
  "tools_set_visible",
  "state_append",
  "events_publish",
  "models_select",
  "process_launch",
  "process_control",
  "ui",
] as const;
type ReadPort = typeof readPorts[number];
type Port = typeof ports[number];
type Schema = ObjectValue | boolean;
type Identity = { name: string; revision: string };
type Base = {
  id: string;
  revision: string;
  contract_version: number;
  input_schema: Schema;
  result_schema: Schema;
};
type View = Base & { requested_ports: readonly ReadPort[] };
export type ViewOffer = Identity & { views: readonly View[] };
export type Definition =
  | (View & { role: "view" })
  | (Base & {
    role: "tool" | "prompt_hook" | "tool_call_hook" | "tool_result_hook" | "action" | "event_handler" | "ui";
    requested_ports: readonly Port[];
  })
  | (Base & { role: "resource" | "event" | "setting" })
  | (Base & { role: "state"; state: { namespace: string; schema_version: number; semantics: string } });
export type InertDefinition = Extract<Definition, { role: "resource" | "event" | "setting" | "state" }>;
export type DefinitionOffer = Identity & { definitions: readonly Definition[] };

export function token(value: unknown): string {
  check(typeof value === "string" && value.length > 0 && value.length <= 128 && !/[^\w.:-]/u.test(value));
  return value;
}
function positiveVersion(value: unknown): number {
  check(typeof value === "number" && Number.isInteger(value) && value >= 1 && value <= 0xffff_ffff);
  return value;
}
export type DefinitionPin<R extends Definition["role"]> = {
  owner: string;
  role: R;
  id: string;
  revision: string;
  contract_version: number;
};

export function readPin<R extends Definition["role"]>(value: unknown, role: R): DefinitionPin<R> {
  const p = fields(value, "owner", "role", "id", "revision", "contract_version");
  check(p.role === role);
  return {
    owner: token(p.owner),
    role,
    id: token(p.id),
    revision: token(p.revision),
    contract_version: positiveVersion(p.contract_version),
  };
}

function schema(value: Schema): Schema {
  // Capture the JSON value once. The host still compiles it offline before accepting the offer.
  const encoded = JSON.stringify(value);
  check(typeof encoded === "string" && Buffer.byteLength(encoded) <= 16 * 1024);
  const data: unknown = JSON.parse(encoded);
  return typeof data === "boolean" ? data : object(data);
}
function requested(values: readonly Port[], allowed: readonly Port[]): Port[] {
  check(Array.isArray(values) && values.length <= allowed.length);
  const copy = [...values];
  check(copy.every((p) => allowed.includes(p)) && new Set(copy).size === copy.length);
  return copy;
}
const baseFields = ["id", "revision", "contract_version", "input_schema", "result_schema"] as const;
export function prepareOffer(offer: DefinitionOffer) {
  fields(offer, "name", "revision", "definitions");
  const name = token(offer.name), revision = token(offer.revision);
  check(Array.isArray(offer.definitions) && offer.definitions.length <= 64);
  const ids = new Set<string>();
  let tools = 0, views = 0, hooks = 0;
  const definitions = Array.from(offer.definitions, (d: Definition) => {
    const role = d.role, id = token(d.id), key = `${role}/${id}`;
    check(!ids.has(key));
    ids.add(key);
    let requested_ports: Port[] = [];
    let state;
    switch (role) {
      case "state": {
        fields(d, "role", ...baseFields, "state");
        fields(d.state, "namespace", "schema_version", "semantics");
        state = {
          namespace: token(d.state.namespace),
          schema_version: positiveVersion(d.state.schema_version),
          semantics: token(d.state.semantics),
        };
        break;
      }
      case "resource":
      case "event":
      case "setting":
        fields(d, "role", ...baseFields);
        break;
      case "tool":
      case "prompt_hook":
      case "tool_call_hook":
      case "tool_result_hook":
      case "action":
      case "view":
      case "event_handler":
      case "ui":
        fields(d, "role", ...baseFields, "requested_ports");
        if (role === "tool") check(++tools <= 32);
        if (role === "view") check(++views <= 16);
        if (role === "prompt_hook" || role === "tool_call_hook" || role === "tool_result_hook") {
          check(++hooks <= 3);
        }
        requested_ports = requested(d.requested_ports, role === "view" ? readPorts : ports);
        break;
      default:
        throw new Error("invalid extension role");
    }
    return {
      definition: {
        owner: name,
        role,
        id,
        revision: token(d.revision),
        contract_version: positiveVersion(d.contract_version),
      },
      input_schema: schema(d.input_schema),
      result_schema: schema(d.result_schema),
      requested_ports,
      ...(state && { state }),
    };
  });
  const manifest = { name, revision, definitions };
  check(Buffer.byteLength(JSON.stringify(manifest)) <= MANIFEST);
  return manifest;
}

export const MAX_U64 = 0xffff_ffff_ffff_ffffn;

export function decimalU64(value: unknown): bigint {
  check(typeof value === "string" && value.length > 0 && value.length <= 20 &&
    !/[^0-9]/u.test(value) && (value.length === 1 || value[0] !== "0"));
  const n = BigInt(value);
  check(n <= MAX_U64);
  return n;
}

export function hostId(id: unknown): bigint {
  check(typeof id === "string" && id.startsWith("h:"));
  const n = decimalU64(id.slice(2));
  check(n !== 0n);
  return n;
}

export async function answerDescribe(value: unknown, manifest: ReturnType<typeof prepareOffer>) {
  const req = fields(value, "v", "id", "method", "params");
  const n = hostId(req.id);
  check(req.v === 3 && req.method === "describe");
  const selected = token(fields(req.params, "extension").extension) === manifest.name;
  await writeFrame(
    selected
      ? { v: 3, id: req.id, ok: true, result: manifest }
      : { v: 3, id: req.id, ok: false, error: "permission_denied" },
  );
  return selected ? n : undefined;
}

/** Answer one host describe. A queued invoke is never serviced, even after a successful offer. */
export async function serveDefinitionOffer(offer: DefinitionOffer): Promise<void> {
  const manifest = prepareOffer(offer);
  for await (const frame of frames({ allowCR: false })) {
    await answerDescribe(frame, manifest);
    return;
  }
}

/** Convenience for authors who only advertise Views. */
export async function serveViewOffer(offer: ViewOffer): Promise<void> {
  fields(offer, "name", "revision", "views");
  check(Array.isArray(offer.views) && offer.views.length <= 16);
  const definitions = Array.from(offer.views, (v: View) => {
    fields(v, ...baseFields, "requested_ports");
    return { ...v, role: "view" as const };
  });
  await serveDefinitionOffer({ name: offer.name, revision: offer.revision, definitions });
}
