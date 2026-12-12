// Text Action authoring; the shared callback dispatcher owns stdio and invocation scopes.
import { type CallbackContext, serveCallbacks } from "./callbacks.mts";
import { check, fields } from "./stdio.mts";
export type ActionContext = CallbackContext;

type TextAction = {
  id: string;
  revision: string;
  contract_version: number;
  requested_ports: readonly "settings_get"[];
  run: (input: string, ctx: ActionContext) => string | Promise<string>;
};
export type TextActions = { name: string; revision: string; actions: readonly TextAction[] };

/** No ambient ports. The host must independently release the requested key on each invocation. */
export async function serveTextActions(offer: TextActions) {
  fields(offer, "name", "revision", "actions");
  check(Array.isArray(offer.actions) && offer.actions.length > 0 && offer.actions.length <= 64);
  const run = new Map<string, TextAction["run"]>();
  await serveCallbacks({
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
  }, (id, input) => {
    check(typeof input === "string");
    const callback = run.get(id)!;
    return (ctx) => callback(input, ctx);
  });
}
