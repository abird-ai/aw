// The Event pin and checkpoint select a released page, not a grant to the underlying Agent.
import { type DefinitionPin, readPin, token } from "./discovery.mts";
import { check, checkValue, fields, object, type ObjectValue, parsedSync } from "./stdio.mts";

export type EventPin = DefinitionPin<"event">;
export type EventPage<T = ObjectValue> = { cursor: string; events: { id: string; data: T }[] };
export type EventReadPort = { read(pin: EventPin, after: string, limit: number): Promise<EventPage> };

/** Parse one complete released page locally. No cursor persistence or follow-up read. */
export function defineEventReader<T>(pin: EventPin, parse: (data: ObjectValue) => T) {
  const selected = Object.freeze(readPin(pin, "event"));
  check(typeof parse === "function");
  return async (port: EventReadPort, after: string, limit: number): Promise<EventPage<T>> => {
    const page = await port.read(selected, after, limit);
    return {
      cursor: page.cursor,
      events: page.events.map(({ id, data }) => ({ id, data: parsedSync(parse(data)) })),
    };
  };
}

export function eventRead(event: EventPin, position: string, limit: number) {
  const selected = readPin(event, "event");
  const after = token(position);
  check(Number.isInteger(limit) && limit > 0 && limit <= 256);
  return {
    params: { event: selected, after, limit },
    decode(value: unknown): EventPage {
      checkValue(value, 128 * 1024, 32);
      const r = fields(value, "invocation", "event", "after", "cursor", "events");
      const echoed = fields(r.event, ...Object.keys(selected));
      check(Object.entries(selected).every(([k, v]) => echoed[k] === v) && r.after === after);
      const cursor = token(r.cursor);
      check(cursor !== "now" && Array.isArray(r.events) && r.events.length <= limit);
      const ids = new Set<string>();
      const events = r.events.map((row: unknown) => {
        const item = fields(row, "id", "data"), id = token(item.id), data = object(item.data);
        check(!ids.has(id));
        ids.add(id);
        checkValue(data, 4096, 8);
        return { id, data };
      });
      return { cursor, events };
    },
  };
}
