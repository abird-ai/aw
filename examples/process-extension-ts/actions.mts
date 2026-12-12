// Text Action authoring; the shared callback dispatcher owns stdio and invocation scopes.
import {
  type CallbackContext,
  type CallbackReadPort,
  type Prepare,
  serveCallbacks,
  supportedReadPort,
} from "./callbacks.mts";
import { check, fields } from "./stdio.mts";
export type ActionContext = CallbackContext;

type TextAction = {
  id: string;
  revision: string;
  contract_version: number;
  requested_ports: readonly CallbackReadPort[];
  run: (input: string, ctx: ActionContext) => string | Promise<string>;
};
export type TextActions = { name: string; revision: string; actions: readonly TextAction[] };

/** No ambient ports. The host must independently authorize each invocation’s disclosures. */
export async function serveTextActions(offer: TextActions) {
  fields(offer, "name", "revision", "actions");
  const { definitions, prepare } = prepareTextActions(offer.actions);
  await serveCallbacks({ name: offer.name, revision: offer.revision, definitions }, prepare);
}

export function prepareTextActions(actions: readonly TextAction[]) {
  check(Array.isArray(actions) && actions.length > 0 && actions.length <= 64);
  const run = new Map<string, TextAction["run"]>();
  const definitions = Array.from(actions, (a: TextAction) => {
    fields(a, "id", "revision", "contract_version", "requested_ports", "run");
    check(
      typeof a.run === "function" && Array.isArray(a.requested_ports) &&
        a.requested_ports.every(supportedReadPort),
    );
    run.set(a.id, a.run);
    return {
      role: "action" as const,
      id: a.id,
      revision: a.revision,
      contract_version: a.contract_version,
      requested_ports: a.requested_ports,
      input_schema: { type: "string" },
      result_schema: { type: "string" },
    };
  });
  const prepare: Prepare = (id, input) => {
    check(typeof input === "string");
    const callback = run.get(id)!;
    return (ctx) => callback(input, ctx);
  };
  return { definitions, prepare };
}
