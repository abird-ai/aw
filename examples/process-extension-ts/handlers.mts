// One ABI 3 EventHandler. The selecting host owns the selector, receipt and ACK.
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
  const { definition, prepare } = prepareEventHandler(offer.handler);
  await serveCallbacks({ name: offer.name, revision: offer.revision, definitions: [definition] }, prepare);
}

/** One atomic offer. An Action and the Handler may have the same extension-local ID. */
export async function serveActionHandler<T>(offer: TextActions & { handler: EventHandler<T> }) {
  fields(offer, "name", "revision", "actions", "handler");
  const actions = prepareTextActions(offer.actions), handler = prepareEventHandler(offer.handler);
  await serveCallbacks(
    { name: offer.name, revision: offer.revision, definitions: [...actions.definitions, handler.definition] },
    actions.prepare,
    handler.prepare,
  );
}

function prepareEventHandler<T>(handler: EventHandler<T>) {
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
