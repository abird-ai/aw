// The Event pin and checkpoint select a released page, not a grant to the underlying Agent.
import { token } from "./discovery.mts";
import { check, checkValue, fields, object, type ObjectValue } from "./stdio.mts";

export type EventPin = {
  owner: string;
  role: "event";
  id: string;
  revision: string;
  contract_version: number;
};
export type EventPage = { cursor: string; events: { id: string; data: ObjectValue }[] };

export function eventRead(event: EventPin, position: string, limit: number) {
  const pin = fields(event, "owner", "role", "id", "revision", "contract_version");
  const version = pin.contract_version;
  check(
    pin.role === "event" && typeof version === "number" && Number.isInteger(version) && version >= 1 &&
      version <= 0xffff_ffff,
  );
  const selected = {
    owner: token(pin.owner),
    role: "event",
    id: token(pin.id),
    revision: token(pin.revision),
    contract_version: version,
  };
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
