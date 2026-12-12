// One ABI 3 EventHandler. The selecting host owns the selector, receipt and ACK.
import { type CallbackContext, serveCallbacks } from "./callbacks.mts";
import { check, fields, type ObjectValue } from "./stdio.mts";

export type EventHandler<T> = {
  id: string;
  revision: string;
  contract_version: number;
  requested_ports: readonly "settings_get"[];
  input_schema: ObjectValue | boolean;
  parse: (released: unknown) => T;
  run: (input: T, ctx: CallbackContext) => string | Promise<string>;
};

/** Parse the released input before entering run. Neither callback result nor return is a durable ACK. */
export async function serveEventHandler<T>(
  offer: { name: string; revision: string; handler: EventHandler<T> },
) {
  fields(offer, "name", "revision", "handler");
  const h = fields(
    offer.handler,
    "id",
    "revision",
    "contract_version",
    "requested_ports",
    "input_schema",
    "parse",
    "run",
  );
  check(typeof h.parse === "function" && typeof h.run === "function");
  const { id, revision, contract_version, requested_ports, input_schema, parse, run } = offer.handler;
  await serveCallbacks({
    name: offer.name,
    revision: offer.revision,
    definitions: [{
      role: "event_handler",
      id,
      revision,
      contract_version,
      requested_ports,
      input_schema,
      result_schema: { type: "string" },
    }],
  }, (_id, released) => {
    const input = parse(released);
    return (ctx) => run(input, ctx);
  });
}
