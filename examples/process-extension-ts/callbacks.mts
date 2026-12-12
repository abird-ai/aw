// ABI 3 callbacks with bounded text results. Not an Event reader, receipt store or ACK port.
import { Buffer } from "node:buffer";
import { answerDescribe, type DefinitionOffer, hostId, prepareOffer, token } from "./discovery.mts";
import { check, fields, frames, object, writeFrame } from "./stdio.mts";

type Scalar = boolean | number | string | null;
export type CallbackReadPort = "settings_get" | "models_read";
export function supportedReadPort(port: unknown): port is CallbackReadPort {
  return port === "settings_get" || port === "models_read";
}
export type ModelChoices = { models: readonly string[]; selected: string | null };
export type CallbackContext = {
  settings: { get(key: string): Promise<Scalar> };
  models: { read(): Promise<ModelChoices> };
};
function text(value: unknown, max: number): string {
  check(
    typeof value === "string" && Buffer.byteLength(value) <= max &&
      Buffer.byteLength(JSON.stringify(value)) <= max,
  );
  return value;
}
function scalar(value: unknown): Scalar {
  if (typeof value === "string") {
    check(Buffer.byteLength(value) <= 2048 && !/\p{Cc}/u.test(value));
    return value;
  }
  check(
    value === null || typeof value === "boolean" ||
      (typeof value === "number" && Number.isSafeInteger(value)),
  );
  return value;
}

function checkInput(value: unknown) {
  let nodes = 0;
  function visit(v: unknown, depth: number) {
    check(depth <= 32 && ++nodes <= 4096);
    if (v && typeof v === "object") { for (const child of Object.values(v)) visit(child, depth + 1); }
  }
  visit(value, 0);
  check(Buffer.byteLength(JSON.stringify(value)) <= 64 * 1024);
}

type Run = (ctx: CallbackContext) => string | Promise<string>;
export type Prepare = (id: string, input: unknown) => Run;

// Mixed offers use separate Action and Handler dispatchers, even for same-named definitions.
export async function serveCallbacks(offer: DefinitionOffer, prepare: Prepare, prepareHandler?: Prepare) {
  const manifest = prepareOffer(offer);
  const handlers = manifest.definitions.filter((d) => d.definition.role === "event_handler").length;
  check(
    manifest.definitions.length > 0 &&
      manifest.definitions.every((d) =>
        (d.definition.role === "action" || d.definition.role === "event_handler") &&
        d.requested_ports.every(supportedReadPort)
      ),
  );
  check(
    prepareHandler
      ? handlers > 0 && handlers < manifest.definitions.length
      : handlers === 0 || handlers === manifest.definitions.length,
  );
  const reader = frames({ allowCR: false });
  const first = await reader.next();
  check(!first.done);
  let last = await answerDescribe(first.value, manifest);
  if (last === undefined) return;
  for (;;) {
    const next = await reader.next();
    if (next.done) return;
    const req = fields(next.value, "v", "id", "method", "params");
    const n = hostId(req.id);
    check(n > last && req.v === 3 && req.method === "invoke");
    last = n;
    const p = fields(req.params, "definition", "invocation", "budget", "input");
    const pin = fields(p.definition, "owner", "role", "id", "revision", "contract_version");
    const decl = manifest.definitions.find((d) =>
      d.definition.role === pin.role && d.definition.id === pin.id
    );
    check(
      decl && pin.owner === manifest.name &&
        pin.revision === decl.definition.revision &&
        pin.contract_version === decl.definition.contract_version,
    );
    const ports = decl.requested_ports;
    const invocation = token(p.invocation),
      budget = fields(p.budget, "remaining_ms", "nested_calls", "depth");
    const calls = budget.nested_calls, time = budget.remaining_ms;
    check(
      typeof calls === "number" && Number.isInteger(calls) && calls >= 0 && calls <= 256 &&
        typeof time === "number" && Number.isInteger(time) && time > 0 && time <= 600_000 &&
        budget.depth === 0,
    );
    const end = performance.now() + time, credit = calls;
    let run: Run;
    try {
      checkInput(p.input);
      const parse = decl.definition.role === "event_handler" && prepareHandler ? prepareHandler : prepare;
      run = parse(decl.definition.id, p.input);
    } catch {
      await writeFrame({ v: 3, id: req.id, ok: false, error: "invalid_argument" });
      return;
    }
    if (performance.now() >= end) {
      await writeFrame({ v: 3, id: req.id, ok: false, error: "limit_exceeded" });
      return;
    }
    let live = true, pending = false, broken = false, used = 0;
    const request = async <T,>(
      port: CallbackReadPort,
      method: string,
      params: Record<string, unknown>,
      decode: (value: unknown) => T,
    ): Promise<T> => {
      check(
        live && !pending && !broken && used < credit && performance.now() < end && ports.includes(port),
      );
      const id = `c:${++used}`;
      pending = true;
      try {
        await writeFrame({ v: 3, id, method, params: { invocation, ...params } });
        const next = await reader.next();
        check(!next.done && live && performance.now() < end);
        const r = object(next.value);
        check(r.v === 3 && r.id === id);
        if (r.ok === false) {
          fields(r, "v", "id", "ok", "error");
          check(r.error === "permission_denied" || r.error === "unavailable");
          throw new PortRefusal(r.error);
        }
        fields(r, "v", "id", "ok", "result");
        check(r.ok === true && object(r.result).invocation === invocation);
        return decode(r.result);
      } catch (error) {
        if (!(error instanceof PortRefusal)) broken = true;
        throw error;
      } finally {
        pending = false;
      }
    };
    const ctx: CallbackContext = {
      settings: {
        get(name) {
          const key = token(name);
          return request("settings_get", "ctx.settings.get", { key }, (v) => {
            const result = fields(v, "invocation", "key", "value");
            check(result.key === key);
            return scalar(result.value);
          });
        },
      },
      models: {
        read() {
          return request("models_read", "ctx.models.read", {}, (v) => {
            const result = fields(v, "invocation", "models", "selected");
            check(Array.isArray(result.models) && result.models.length <= 32);
            const models = result.models.map(token);
            check(new Set(models).size === models.length);
            const selected = result.selected === null ? null : token(result.selected);
            check(selected === null || models.includes(selected));
            return { models, selected };
          });
        },
      },
    };
    let output: string;
    try {
      output = text(await run(ctx), 128 * 1024);
      check(!pending && !broken && performance.now() < end);
    } catch (error) {
      live = false;
      const fault = !pending && !broken && error instanceof PortRefusal ? error.code : "unknown_outcome";
      await writeFrame({
        v: 3,
        id: req.id,
        ok: false,
        error: fault,
      });
      if (fault === "unknown_outcome") return;
      continue;
    }
    live = false;
    await writeFrame({ v: 3, id: req.id, ok: true, result: output });
  }
}
class PortRefusal extends Error {
  readonly code: "permission_denied" | "unavailable";
  constructor(code: "permission_denied" | "unavailable") {
    super(code);
    this.code = code;
  }
}
