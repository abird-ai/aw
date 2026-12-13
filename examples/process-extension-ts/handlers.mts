// Typed ABI 3 EventHandlers. The selecting host owns the selector, receipt and ACK.
import {
  type CallbackReadPort,
  collectCallbacks,
  defineCallback,
  serveCallbacks,
  type TypedCallback,
} from "./callbacks.mts";
import { type ActionMember, defineTextAction } from "./actions.mts";
import { check, fields } from "./stdio.mts";

export type EventHandler<T> = Omit<TypedCallback<T>, "requested_ports"> & {
  requested_ports: readonly CallbackReadPort[];
};
type MixedOffer = { name: string; revision: string; actions: readonly ActionMember[] };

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
export async function serveActionHandler<T>(offer: MixedOffer & { handler: EventHandler<T> }) {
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
  offer: MixedOffer & { handlers: readonly ReturnType<typeof defineEventHandler>[] },
) {
  fields(offer, "name", "revision", "actions", "handlers");
  check(
    Array.isArray(offer.actions) && Array.isArray(offer.handlers) && offer.handlers.length > 0 &&
      offer.actions.length + offer.handlers.length <= 64,
  );
  const { definitions: handlers, prepare: dispatch } = collectCallbacks("event_handler", offer.handlers);
  const identity = { name: offer.name, revision: offer.revision };
  if (!offer.actions.length) return await serveCallbacks({ ...identity, definitions: handlers }, dispatch);
  const actions = collectCallbacks(
    "action",
    Array.from(
      offer.actions,
      (member: ActionMember) => "definition" in member ? member : defineTextAction(member),
    ),
  );
  await serveCallbacks(
    { ...identity, definitions: [...actions.definitions, ...handlers] },
    actions.prepare,
    dispatch,
  );
}

export function defineEventHandler<T>(handler: EventHandler<T>) {
  return defineCallback("event_handler", handler);
}
