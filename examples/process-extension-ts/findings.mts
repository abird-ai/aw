// Host-selected additions for agent.mts --review. No filesystem or model access.
import { setTimeout as delay } from "node:timers/promises";
import { defineAction } from "./actions.mts";
import { decimalU64, type InertDefinition } from "./discovery.mts";
import { defineEventHandler } from "./handlers.mts";
import { check, fields } from "./stdio.mts";

const version = { revision: "r1", contract_version: 1 };
const lines = { type: "integer", minimum: 0, maximum: 0xffff_ffff };
function count(value: unknown) {
  check(typeof value === "number" && Number.isInteger(value) && value >= 0 && value <= lines.maximum);
  return value;
}

export const findings: InertDefinition = {
  ...version,
  role: "state",
  id: "findings",
  input_schema: lines,
  result_schema: lines,
  state: {
    namespace: "durable-agent",
    schema_version: 1,
    // Negative reload fixture: same wire type, incompatible meaning.
    semantics: process.argv.includes("--incompatible-state") ? "bytes.v1" : "trailing-space-lines.v1",
  },
};

export function reviewMembers(withhold: boolean) {
  return [
    defineEventHandler({
      ...version,
      id: "reviewed",
      requested_ports: [],
      input_schema: lines,
      parse: count,
      run: (n) => `Trailing whitespace: ${n}`,
    }),
    defineAction({
      ...version,
      id: "record",
      requested_ports: ["state_append", "state_read"],
      input_schema: {
        type: "object",
        properties: { expected: { type: "string" }, lines },
        required: ["expected", "lines"],
        additionalProperties: false,
      },
      parse(input) {
        const data = fields(input, "expected", "lines");
        return { expected: decimalU64(data.expected), lines: count(data.lines) };
      },
      async run(input, ctx) {
        const seq = await ctx.state.append(findings.id, input.expected, input.lines);
        const saved = await ctx.state.get(findings.id);
        check(saved.seq === seq && count(saved.value) === input.lines);
        // Host-only fault injection after commit, never selected by Tool arguments.
        if (withhold) await delay(ctx.remainingMs() + 250);
        return seq.toString();
      },
    }),
  ];
}
