// Narrow ABI 3 author path: text Actions with optional public ctx.settings.get.
import { Buffer } from "node:buffer";
import { answerDescribe, hostId, prepareOffer, token } from "./discovery.mts";
import { check, fields, frames, object, writeFrame } from "./stdio.mts";

type Scalar = boolean | number | string | null;
export type ActionContext = { settings: { get(key: string): Promise<Scalar> } };
type TextAction = {
  id: string;
  revision: string;
  contract_version: number;
  requested_ports: readonly "settings_get"[];
  run: (input: string, ctx: ActionContext) => string | Promise<string>;
};
export type TextActions = { name: string; revision: string; actions: readonly TextAction[] };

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

/** No ambient ports. The host must independently release the requested key on each invocation. */
export async function serveTextActions(offer: TextActions) {
  fields(offer, "name", "revision", "actions");
  check(Array.isArray(offer.actions) && offer.actions.length > 0 && offer.actions.length <= 64);
  const run = new Map<string, TextAction["run"]>();
  const manifest = prepareOffer({
    name: offer.name,
    revision: offer.revision,
    definitions: Array.from(offer.actions, (a: TextAction) => {
      fields(a, "id", "revision", "contract_version", "requested_ports", "run");
      check(
        typeof a.run === "function" && Array.isArray(a.requested_ports) &&
          a.requested_ports.every((p) => p === "settings_get"),
      );
      run.set(a.id, a.run);
      return {
        role: "action",
        id: a.id,
        revision: a.revision,
        contract_version: a.contract_version,
        requested_ports: a.requested_ports,
        input_schema: { type: "string" },
        result_schema: { type: "string" },
      };
    }),
  });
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
      decl && pin.role === "action" && pin.owner === manifest.name &&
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
    const end = performance.now() + time, input = text(p.input, 64 * 1024);
    let live = true, pending = false, broken = false, used = 0;
    const settings: ActionContext["settings"] = {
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
      output = text(await run.get(decl.definition.id)!(input, { settings }), 128 * 1024);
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
