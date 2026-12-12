// ABI 3 callbacks with bounded text results. Not an Event reader, receipt store or ACK port.
import { Buffer } from "node:buffer";
import {
  answerDescribe,
  type Definition,
  type DefinitionOffer,
  type DefinitionPin,
  hostId,
  prepareOffer,
  readPin,
  token,
} from "./discovery.mts";
import { check, checkValue, fields, frames, object, type ObjectValue, writeFrame } from "./stdio.mts";

import { type EventPage, type EventPin, eventRead } from "./event-read.mts";

type Scalar = boolean | number | string | null;
export type CallbackReadPort = "settings_get" | "models_read" | "events_read" | "tools_inspect";
export function supportedReadPort(port: unknown): port is CallbackReadPort {
  return port === "settings_get" || port === "models_read" || port === "events_read" ||
    port === "tools_inspect";
}
export type ModelChoices = { models: readonly string[]; selected: string | null };
export type CallbackContext = {
  tools: { registered(): Promise<readonly DefinitionPin<"tool">[]> };
  settings: { get(key: string): Promise<Scalar> };
  models: { read(): Promise<ModelChoices> };
  events: { read(event: EventPin, after: string, limit: number): Promise<EventPage> };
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

type Run = (ctx: CallbackContext) => string | Promise<string>;
export type Prepare = (id: string, input: unknown) => Run;

/** A pure synchronous parser checks the released input before run can use any ports. */
export type TypedCallback<T> = {
  id: string;
  revision: string;
  contract_version: number;
  requested_ports: readonly CallbackReadPort[];
  input_schema: ObjectValue | boolean;
  parse: (released: unknown) => T;
  run: (input: T, ctx: CallbackContext) => string | Promise<string>;
};

export function defineCallback<R extends "action" | "event_handler", T>(role: R, callback: TypedCallback<T>) {
  fields(callback, "id", "revision", "contract_version", "requested_ports", "input_schema", "parse", "run");
  const { id, revision, contract_version, requested_ports, input_schema, parse, run } = callback;
  check(
    typeof parse === "function" && typeof run === "function" && Array.isArray(requested_ports) &&
      requested_ports.every(supportedReadPort),
  );
  const definition = {
    role,
    id,
    revision,
    contract_version,
    requested_ports,
    input_schema,
    result_schema: { type: "string" },
  };
  const prepare: Prepare = (_id, released) => {
    const value = parse(released);
    // A pending parse is not validated input. Do not enter run with a Promise.
    if (value instanceof Promise) {
      void value.catch(() => {});
      throw new Error("asynchronous input parser");
    }
    check(typeof (value as { then?: unknown } | null)?.then !== "function");
    return (ctx) => run(value, ctx);
  };
  return { definition, prepare };
}

export function collectCallbacks<D extends Definition>(
  role: D["role"],
  entries: readonly { definition: D; prepare: Prepare }[],
) {
  check(Array.isArray(entries) && entries.length > 0 && entries.length <= 64);
  const byId = new Map<string, Prepare>();
  const definitions = Array.from(entries, (entry) => {
    fields(entry, "definition", "prepare");
    check(
      entry.definition.role === role && typeof entry.prepare === "function" && !byId.has(entry.definition.id),
    );
    byId.set(entry.definition.id, entry.prepare);
    return entry.definition;
  });
  const prepare: Prepare = (id, input) => byId.get(id)!(id, input);
  return { definitions, prepare };
}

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
      checkValue(p.input, 64 * 1024, 32);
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
          check(
            r.error === "permission_denied" || r.error === "unavailable" ||
              (port === "events_read" && r.error === "limit_exceeded"),
          );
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
      tools: {
        registered() {
          return request("tools_inspect", "ctx.tools.registered", {}, (value) => {
            const r = fields(value, "invocation", "view", "tools");
            check(r.view === "registered" && Array.isArray(r.tools) && r.tools.length <= 32);
            const pins = r.tools.map((p) => readPin(p, "tool"));
            check(new Set(pins.map((p) => `${p.owner}/${p.id}`)).size === pins.length);
            return pins;
          });
        },
      },
      events: {
        read(pin, after, limit) {
          const page = eventRead(pin, after, limit);
          return request("events_read", "ctx.events.read", page.params, page.decode);
        },
      },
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
  readonly code: "permission_denied" | "unavailable" | "limit_exceeded";
  constructor(code: "permission_denied" | "unavailable" | "limit_exceeded") {
    super(code);
    this.code = code;
  }
}
