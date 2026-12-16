// Shared framing and input checks. Each ABI owns its envelope and methods.
import { Buffer } from "node:buffer";
import { stdin, stdout } from "node:process";

export const FRAME = 256 * 1024, MANIFEST = 128 * 1024;
export type ObjectValue = Record<string, unknown>;

export function check(condition: unknown): asserts condition {
  if (!condition) throw new Error("invalid extension data");
}
/** A pending parse isn't validated data. Never await an author-supplied thenable. */
export function parsedSync<T>(value: T): T {
  if (value instanceof Promise) {
    void value.catch(() => {});
    throw new Error("asynchronous input parser");
  }
  check(typeof (value as { then?: unknown } | null)?.then !== "function");
  return value;
}

export function object(value: unknown): ObjectValue {
  check(typeof value === "object" && value !== null && !Array.isArray(value));
  return value as ObjectValue;
}
export function fields(value: unknown, ...keys: string[]): ObjectValue {
  const obj = object(value);
  check(Object.keys(obj).length === keys.length && keys.every((k) => Object.hasOwn(obj, k)));
  return obj;
}

function valueBudget(maxDepth: number) {
  let nodes = 0;
  return (depth: number) => check(depth <= maxDepth && ++nodes <= 4096);
}

function checkNumber(v: number) {
  check(Number.isFinite(v) && (!Number.isInteger(v) || Number.isSafeInteger(v)));
}

export function checkValue(value: unknown, bytes: number, maxDepth: number) {
  const charge = valueBudget(maxDepth);
  function visit(v: unknown, depth: number) {
    charge(depth);
    if (v && typeof v === "object") { for (const child of Object.values(v)) visit(child, depth + 1); }
  }
  visit(value, 0);
  check(Buffer.byteLength(JSON.stringify(value)) <= bytes);
}

/** Capture plain JSON once. Don't silently omit values, round IDs or emit a different toJSON result. */
export function resultBody(value: unknown) {
  const charge = valueBudget(32);
  const limit = 128 * 1024;
  let remaining = limit;
  function string(s: string) {
    remaining -= Buffer.byteLength(s);
    check(remaining >= 0 && s.isWellFormed());
    return s;
  }
  function capture(v: unknown, depth: number): unknown {
    charge(depth);
    if (v === null || typeof v === "boolean") return v;
    if (typeof v === "string") return string(v);
    if (typeof v === "number") {
      checkNumber(v);
      return v;
    }
    if (Array.isArray(v)) {
      check(v.length <= 4096);
      return Array.from(v, (item) => capture(item, depth + 1));
    }
    const data = object(v);
    const proto = Object.getPrototypeOf(data);
    check(proto === null || proto === Object.prototype);
    const result: ObjectValue = Object.create(null);
    for (const key of Object.keys(data)) result[string(key)] = capture(data[key], depth + 1);
    return result;
  }
  const result = capture(value, 0);
  check(Buffer.byteLength(JSON.stringify(result)) <= limit);
  return result;
}

// One bounded buffer even for arbitrary byte splits and unterminated lines.
export async function* frames({ allowCR = true } = {}) {
  const line = Buffer.allocUnsafe(FRAME);
  const utf8 = new TextDecoder("utf-8", { fatal: true, ignoreBOM: true });
  let used = 0;
  for await (const chunk of stdin) {
    check(Buffer.isBuffer(chunk));
    for (let start = 0; start < chunk.length;) {
      const nl = chunk.indexOf(10, start);
      const end = nl < 0 ? chunk.length : nl;
      check(used + end - start < FRAME);
      used += chunk.copy(line, used, start, end);
      if (nl < 0) break;
      let value: unknown;
      try {
        const bytes = line.subarray(0, used);
        check(allowCR || !bytes.includes(13));
        value = JSON.parse(utf8.decode(bytes), (_key, v: unknown) => {
          // No rounded integer identifiers in callback arguments either.
          if (typeof v === "number") checkNumber(v);
          return v;
        });
      } catch {
        throw new Error("invalid extension JSON frame");
      }
      yield value;
      used = 0;
      start = nl + 1;
    }
  }
  check(used === 0);
}
export async function writeFrame(value: unknown) {
  const frame = JSON.stringify(value) + "\n";
  check(Buffer.byteLength(frame) <= FRAME);
  await new Promise<void>((resolve, reject) => stdout.write(frame, (err) => err ? reject(err) : resolve()));
}
