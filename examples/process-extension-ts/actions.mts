// Typed Action authoring; the shared callback dispatcher owns stdio and invocation scopes.
import {
  type CallbackContext,
  type CallbackPort,
  collectCallbacks,
  defineCallback,
  type ResultAction,
  serveCallbacks,
  type TypedCallback,
} from "./callbacks.mts";
import { check, fields } from "./stdio.mts";
export type ActionContext = CallbackContext;

type TextAction = {
  id: string;
  revision: string;
  contract_version: number;
  requested_ports: readonly CallbackPort[];
  run: (input: string, ctx: ActionContext) => string | Promise<string>;
};
export type TextActions = { name: string; revision: string; actions: readonly TextAction[] };
export type ActionMember = TextAction | ReturnType<typeof defineAction>;

type PreparedAction = ReturnType<typeof defineCallback<"action", unknown>>;
export function defineAction<T, Output>(action: ResultAction<T, Output>): PreparedAction;
export function defineAction<T>(
  action: TypedCallback<T> & { result_schema?: never; parseResult?: never },
): PreparedAction;
export function defineAction<T, Output>(action: TypedCallback<T> | ResultAction<T, Output>) {
  return defineCallback("action", action);
}

/** Each Action keeps its own parsers. Without a result contract it returns text. */
export async function serveActions(
  offer: { name: string; revision: string; actions: readonly ReturnType<typeof defineAction>[] },
) {
  fields(offer, "name", "revision", "actions");
  const { definitions, prepare } = collectCallbacks("action", offer.actions);
  await serveCallbacks({ name: offer.name, revision: offer.revision, definitions }, prepare);
}

/** No ambient ports. The host must independently authorize each invocation’s disclosures. */
export async function serveTextActions(offer: TextActions) {
  fields(offer, "name", "revision", "actions");
  const { definitions, prepare } = prepareTextActions(offer.actions);
  await serveCallbacks({ name: offer.name, revision: offer.revision, definitions }, prepare);
}

export function defineTextAction(action: TextAction) {
  fields(action, "id", "revision", "contract_version", "requested_ports", "run");
  return defineAction({
    ...action,
    input_schema: { type: "string" },
    parse(value) {
      check(typeof value === "string");
      return value;
    },
  });
}

export function prepareTextActions(actions: readonly TextAction[]) {
  check(Array.isArray(actions) && actions.length > 0 && actions.length <= 64);
  return collectCallbacks("action", Array.from(actions, defineTextAction));
}
