// Trusted ABI 2 child SDK. The host validates schemas and owns every grant.
import { Buffer } from "node:buffer";
import {
  check,
  fields,
  FRAME,
  frames,
  MANIFEST,
  object,
  type ObjectValue,
  parsedSync,
  writeFrame,
} from "./stdio.mts";

const ARGUMENTS = 64 * 1024;
type Awaitable<T> = T | Promise<T>;
export type ToolResult = { content: string; is_error: boolean };
type Tool = {
  description: string;
  input_schema: ObjectValue;
  execute(args: ObjectValue, turn: number): Awaitable<ToolResult>;
};

/** Narrow the wire object once before the callback receives the author's type. */
export function defineTool<T>(tool: {
  description: string;
  input_schema: ObjectValue;
  parse(args: ObjectValue): T;
  run(input: T, turn: number): Awaitable<ToolResult>;
}): Tool {
  const { description, input_schema, parse, run } = tool;
  check(typeof parse === "function" && typeof run === "function");
  return { description, input_schema, execute: (args, turn) => run(parsedSync(parse(args)), turn) };
}

const effects = ["read", "write", "process", "control", "unknown"] as const;
type HookInputs = {
  prompt: { turn: number; prompt: string };
  "tool.call": {
    turn: number;
    tool: string;
    id: string;
    arguments: ObjectValue;
    effect: typeof effects[number];
  };
  "tool.result": { turn: number; tool: string; id: string; content: string; is_error: boolean };
};
type Prompt = {
  description: string;
  arguments: readonly string[];
  render(args: Readonly<Record<string, string>>): Awaitable<string>;
};
export type Extension = {
  name: string;
  revision: string;
  tools?: Record<string, Tool>;
  prompts?: Record<string, Prompt>;
  hooks?: { [K in keyof HookInputs]?: (params: HookInputs[K]) => Awaitable<boolean> };
};

function label(value: unknown, max: number): string {
  check(typeof value === "string" && value.length > 0 && value.length <= max && !/[^\w-]/u.test(value));
  return value;
}
function text(value: unknown, max: number): string {
  check(typeof value === "string" && Buffer.byteLength(value) <= max);
  return value;
}
function integer(value: unknown): number {
  check(typeof value === "number" && Number.isSafeInteger(value) && value >= 0);
  return value;
}
function argumentsObject(value: unknown): ObjectValue {
  const args = object(value);
  check(Buffer.byteLength(JSON.stringify(args)) <= ARGUMENTS);
  return args;
}
function entries<T>(defs: Record<string, T> | undefined, count: number) {
  if (defs !== undefined) object(defs);
  const pairs = Object.entries(defs ?? {});
  check(pairs.length <= count);
  return pairs;
}

function prepare(def: Extension) {
  check(Object.keys(object(def)).every((k) => ["name", "revision", "tools", "prompts", "hooks"].includes(k)));
  const tools = new Map(entries(def.tools, 32).map(([k, t]) => [k, { ...t }]));
  const prompts = new Map(
    entries(def.prompts, 32).map(([k, p]) => {
      check(Array.isArray(p.arguments));
      return [k, { ...p, arguments: [...p.arguments] }] as const;
    }),
  );
  if (def.hooks !== undefined) object(def.hooks);
  const hooks = { ...def.hooks };
  check(
    Object.keys(hooks).every((k) => ["prompt", "tool.call", "tool.result"].includes(k)) &&
      Object.values(hooks).every((hook) => typeof hook === "function"),
  );
  const offer = {
    protocol: 2,
    name: label(def.name, 64),
    revision: label(def.revision, 64),
    tools: Array.from(tools, ([name, tool]) => {
      check(typeof tool.execute === "function" && object(tool.input_schema).type === "object");
      const description = text(tool.description, 8192);
      check(!/\p{Cc}/u.test(description));
      return { name: label(name, 40), description, input_schema: tool.input_schema };
    }),
    hooks: Object.keys(hooks),
    prompts: Array.from(prompts, ([name, prompt]) => {
      const args = prompt.arguments;
      check(
        typeof prompt.render === "function" && args.length <= 16 &&
          new Set(args).size === args.length,
      );
      return {
        name: label(name, 48),
        description: text(prompt.description, 4096),
        arguments: args.map((k) => label(k, 64)),
      };
    }),
  };
  const encoded = JSON.stringify(offer);
  check(Buffer.byteLength(encoded) <= MANIFEST);
  const manifest = JSON.parse(encoded);

  return async (method: string, value: unknown) => {
    switch (method) {
      case "describe":
        fields(value);
        return manifest;
      case "tool.execute": {
        const p = fields(value, "name", "turn", "arguments");
        const tool = tools.get(label(p.name, 40));
        check(tool);
        const out = fields(
          await tool.execute(argumentsObject(p.arguments), integer(p.turn)),
          "content",
          "is_error",
        );
        check(typeof out.is_error === "boolean");
        return { content: text(out.content, 128 * 1024), is_error: out.is_error };
      }
      case "prompt.render": {
        const p = fields(value, "name", "arguments");
        const prompt = prompts.get(label(p.name, 48));
        check(prompt);
        const args = fields(p.arguments, ...prompt.arguments);
        const vars = Object.fromEntries(Object.entries(args).map(([k, v]) => [k, text(v, 2048)]));
        return { text: text(await prompt.render(vars), 128 * 1024) };
      }
      case "prompt": {
        const p = fields(value, "turn", "prompt");
        check(hooks.prompt);
        return decision(await hooks.prompt({ turn: integer(p.turn), prompt: text(p.prompt, FRAME) }));
      }
      case "tool.call": {
        const p = fields(value, "turn", "tool", "id", "arguments", "effect");
        const effect = effects.find((effect) => effect === p.effect);
        check(hooks["tool.call"] && effect);
        return decision(
          await hooks["tool.call"]({
            turn: integer(p.turn),
            tool: text(p.tool, 128),
            id: text(p.id, 128),
            arguments: argumentsObject(p.arguments),
            effect,
          }),
        );
      }
      case "tool.result": {
        const p = fields(value, "turn", "tool", "id", "is_error", "content");
        check(hooks["tool.result"] && typeof p.is_error === "boolean");
        return decision(
          await hooks["tool.result"]({
            turn: integer(p.turn),
            tool: text(p.tool, 128),
            id: text(p.id, 128),
            is_error: p.is_error,
            content: text(p.content, FRAME),
          }),
        );
      }
      default:
        throw new Error("unknown ABI 2 method");
    }
  };
}
function decision(allow: boolean) {
  check(typeof allow === "boolean");
  return { allow };
}

/** Serve one original stdio connection. No reconnect, nested host calls or retry. */
export async function serveExtension(def: Extension): Promise<void> {
  const dispatch = prepare(def);
  let last = 0;
  for await (const frame of frames()) {
    const req = fields(frame, "v", "id", "method", "params");
    const id = integer(req.id);
    check(req.v === 2 && id > last && typeof req.method === "string");
    check((last === 0) === (req.method === "describe"));
    last = id;
    let result;
    try {
      result = await dispatch(req.method, req.params);
    } catch {
      // Never disclose a callback exception or run a queued successor after failure.
      await writeFrame({ v: 2, id, ok: false, result: null });
      return;
    }
    await writeFrame({ v: 2, id, ok: true, result });
  }
}
