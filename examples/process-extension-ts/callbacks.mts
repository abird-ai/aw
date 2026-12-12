// ABI 3 callbacks with bounded text results. Not an Event reader, receipt store or ACK port.
import { Buffer } from "node:buffer";
import { answerDescribe, type DefinitionOffer, hostId, prepareOffer, token } from "./discovery.mts";
import { check, fields, frames, object, writeFrame } from "./stdio.mts";

type Scalar = boolean | number | string | null;
export type CallbackContext = { settings: { get(key: string): Promise<Scalar> } };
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

// The role-specific author APIs capture pure parsers and callbacks before describe.
export async function serveCallbacks(offer: DefinitionOffer, prepare: (id: string, input: unknown) => Run) {
  const manifest = prepareOffer(offer);
  check(
    manifest.definitions.length > 0 && (manifest.definitions.every((d) => d.definition.role === "action") ||
      (manifest.definitions.length === 1 && manifest.definitions[0].definition.role === "event_handler")) &&
      manifest.definitions.every((d) => d.requested_ports.every((p) => p === "settings_get")),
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
    const decl = manifest.definitions.find((d) => d.definition.id === pin.id);
    check(
      decl && pin.role === decl.definition.role && pin.owner === manifest.name &&
        pin.revision === decl.definition.revision &&
        pin.contract_version === decl.definition.contract_version,
    );
    const invocation = token(p.invocation),
      budget = fields(p.budget, "remaining_ms", "nested_calls", "depth");
    const calls = budget.nested_calls, time = budget.remaining_ms;
    check(
      typeof calls === "number" && Number.isInteger(calls) && calls >= 0 && calls <= 256 &&
        typeof time === "number" && Number.isInteger(time) && time > 0 && time <= 600_000 &&
        budget.depth === 0,
    );
    const end = performance.now() + time;
    let run: Run;
    try {
      checkInput(p.input);
      run = prepare(decl.definition.id, p.input);
    } catch {
      await writeFrame({ v: 3, id: req.id, ok: false, error: "invalid_argument" });
      return;
    }
    if (performance.now() >= end) {
      await writeFrame({ v: 3, id: req.id, ok: false, error: "limit_exceeded" });
      return;
    }
    let live = true, pending = false, broken = false, used = 0;
    const settings: CallbackContext["settings"] = {
      async get(name) {
        const key = token(name);
        check(
          live && !pending && !broken && used < calls && performance.now() < end &&
            decl.requested_ports.includes("settings_get"),
        );
        const id = `c:${++used}`;
        pending = true;
        try {
          await writeFrame({ v: 3, id, method: "ctx.settings.get", params: { invocation, key } });
          const next = await reader.next();
          check(!next.done && live && performance.now() < end);
          const r = object(next.value);
          check(r.v === 3 && r.id === id);
          if (r.ok === false) {
            fields(r, "v", "id", "ok", "error");
            check(r.error === "permission_denied");
            throw new PermissionDenied();
          }
          fields(r, "v", "id", "ok", "result");
          check(r.ok === true);
          const result = fields(r.result, "invocation", "key", "value");
          check(result.invocation === invocation && result.key === key);
          return scalar(result.value);
        } catch (error) {
          if (!(error instanceof PermissionDenied)) broken = true;
          throw error;
        } finally {
          pending = false;
        }
      },
    };
    let output: string;
    try {
      output = text(await run({ settings }), 128 * 1024);
      check(!pending && !broken && performance.now() < end);
    } catch (error) {
      live = false;
      const denied = !pending && !broken && error instanceof PermissionDenied;
      await writeFrame({
        v: 3,
        id: req.id,
        ok: false,
        error: denied ? "permission_denied" : "unknown_outcome",
      });
      if (!denied) return;
      continue;
    }
    live = false;
    await writeFrame({ v: 3, id: req.id, ok: true, result: output });
  }
}
class PermissionDenied extends Error {}
