// Typed ABI 3 EventHandlers. The selecting host owns the selector, receipt and ACK.
import { type CallbackContext, type CallbackReadPort, type Prepare, serveCallbacks } from "./callbacks.mts";
import { prepareTextActions, type TextActions } from "./actions.mts";
import { check, fields, type ObjectValue } from "./stdio.mts";

export type EventHandler<T> = {
  id: string;
  revision: string;
  contract_version: number;
  requested_ports: readonly CallbackReadPort[];
  input_schema: ObjectValue | boolean;
  parse: (released: unknown) => T;
  run: (input: T, ctx: CallbackContext) => string | Promise<string>;
};

/** Parse the released input before entering run. Neither callback result nor return is a durable ACK. */
export async function serveEventHandler<T>(
  offer: { name: string; revision: string; handler: EventHandler<T> },
) {
  fields(offer, "name", "revision", "handler");
  return await serveHandlerSet({
    name: offer.name,
    revision: offer.revision,
    actions: [],
    handlers: [defineEventHandler(offer.handler)],
  });
}

/** One atomic offer. An Action and the Handler may have the same extension-local ID. */
export async function serveActionHandler<T>(offer: TextActions & { handler: EventHandler<T> }) {
  fields(offer, "name", "revision", "actions", "handler");
  check(Array.isArray(offer.actions) && offer.actions.length > 0);
  return await serveHandlerSet({
    name: offer.name,
    revision: offer.revision,
    actions: offer.actions,
    handlers: [defineEventHandler(offer.handler)],
  });
}

/** Each prepared Handler keeps its typed parse/run pair, independent of its siblings' input types. */
export async function serveHandlerSet(
  offer: TextActions & { handlers: readonly ReturnType<typeof defineEventHandler>[] },
) {
  fields(offer, "name", "revision", "actions", "handlers");
  check(
    Array.isArray(offer.actions) && Array.isArray(offer.handlers) && offer.handlers.length > 0 &&
      offer.actions.length + offer.handlers.length <= 64,
  );
  const byId = new Map<string, Prepare>();
  const handlers = Array.from(offer.handlers, (h) => {
    fields(h, "definition", "prepare");
    check(h.definition.role === "event_handler" && typeof h.prepare === "function");
    byId.set(h.definition.id, h.prepare);
    return h.definition;
  });
  const dispatch: Prepare = (id, input) => byId.get(id)!(id, input);
  const identity = { name: offer.name, revision: offer.revision };
  if (!offer.actions.length) return await serveCallbacks({ ...identity, definitions: handlers }, dispatch);
  const actions = prepareTextActions(offer.actions);
  await serveCallbacks(
    { ...identity, definitions: [...actions.definitions, ...handlers] },
    actions.prepare,
    dispatch,
  );
}

export function defineEventHandler<T>(handler: EventHandler<T>) {
  const h = fields(
    handler,
    "id",
    "revision",
    "contract_version",
    "requested_ports",
    "input_schema",
    "parse",
    "run",
  );
  check(typeof h.parse === "function" && typeof h.run === "function");
  const { id, revision, contract_version, requested_ports, input_schema, parse, run } = handler;
  const definition = {
    role: "event_handler" as const,
    id,
    revision,
    contract_version,
    requested_ports,
    input_schema,
    result_schema: { type: "string" },
  };
  const prepare: Prepare = (_id, released) => {
    const input = parse(released);
    return (ctx) => run(input, ctx);
  };
  return { definition, prepare };
}
