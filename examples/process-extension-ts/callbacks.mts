// ABI 3 callbacks with bounded results. Not an Event reader, receipt store or ACK port.
import { Buffer } from "node:buffer";
import {
  answerDescribe,
  decimalU64,
  type Definition,
  type DefinitionOffer,
  type DefinitionPin,
  hostId,
  type InertDefinition,
  MAX_U64,
  prepareOffer,
  readPin,
  token,
} from "./discovery.mts";
import {
  check,
  checkValue,
  fields,
  frames,
  object,
  type ObjectValue,
  parsedSync,
  resultBody,
  writeFrame,
} from "./stdio.mts";

import { eventRead, type EventReadPort } from "./event-read.mts";

type Scalar = boolean | number | string | null;
export type CallbackReadPort = "settings_get" | "models_read" | "events_read" | "tools_inspect";
export function supportedReadPort(port: unknown): port is CallbackReadPort {
  return port === "settings_get" || port === "models_read" || port === "events_read" ||
    port === "tools_inspect";
}
const actionPorts = [
  "ui",
  "events_publish",
  "tools_set_visible",
  "tools_call",
  "models_select",
  "process_control",
  "state_read",
  "state_append",
] as const;
export type CallbackPort = CallbackReadPort | typeof actionPorts[number];
function supports(role: string, ports: readonly unknown[]): boolean {
  if (role === "tool" || role === "view" || role === "ui") return ports.length === 0;
  if (gate(role)) {
    return ports.length === 0 ||
      (ports.includes("tools_inspect") &&
        ports.every((p) => p === "tools_inspect" || (role === "prompt_hook" && p === "tools_set_visible")));
  }
  return (role === "action" || role === "event_handler") &&
    ports.every((port) =>
      supportedReadPort(port) || (role === "action" && actionPorts.some((p) => p === port))
    );
}
function uiText(value: string): string {
  check(
    typeof value === "string" && value.length > 0 && Buffer.byteLength(value) <= 4096 &&
      !/[\p{Cc}\u202a-\u202e\u2066-\u2069]/u.test(value),
  );
  return value;
}
export type ModelChoices = { models: readonly string[]; selected: string | null };
type ToolView = "registered" | "callable" | "visible";
type ToolPins = readonly DefinitionPin<"tool">[];
function toolPins(value: unknown): ToolPins {
  check(Array.isArray(value) && value.length <= 32);
  const pins = Array.from(value, (p) => readPin(p, "tool"));
  check(new Set(pins.map((p) => `${p.owner}/${p.id}`)).size === pins.length);
  return pins;
}
function toolList(value: unknown, view: ToolView): ToolPins {
  const r = fields(value, "invocation", "view", "tools");
  check(r.view === view);
  return toolPins(r.tools);
}
function samePin(pin: DefinitionPin<"tool" | "event">, echoed: DefinitionPin<"tool" | "event">) {
  return Object.entries(pin).every(([key, value]) => object(echoed)[key] === value);
}
/** Local time estimate only. The host enforces its original absolute deadline. */
export type CallbackClock = { remainingMs(): number };
export type CallbackContext = CallbackClock & {
  tools: Record<ToolView, () => Promise<ToolPins>> & {
    setVisible(tools: ToolPins): Promise<void>;
    call(pin: DefinitionPin<"tool">, args: ObjectValue): Promise<{
      receipt: string;
      output: { content: string; is_error: boolean; truncated: boolean };
    }>;
  };
  process: { stop(alias: string): Promise<string> };
  settings: { get(key: string): Promise<Scalar> };
  state: {
    get(key: string): Promise<{ seq: bigint; value: unknown }>;
    append(key: string, expectedSeq: bigint, value: unknown): Promise<bigint>;
  };
  models: { read(): Promise<ModelChoices>; select(model: string): Promise<void> };
  events: EventReadPort & {
    publish(pin: DefinitionPin<"event">, data: ObjectValue): Promise<string>;
  };
  ui: {
    notify(text: string): Promise<string>;
    confirm(prompt: string): Promise<boolean>;
    select(prompt: string, choices: readonly string[]): Promise<string | null>;
  };
};
function text(value: unknown, max: number): string {
  check(
    typeof value === "string" && Buffer.byteLength(value) <= max &&
      Buffer.byteLength(JSON.stringify(value)) <= max,
  );
  return value;
}
function scalar(value: unknown): Scalar {
  if (typeof value === "string") {
    check(Buffer.byteLength(value) <= 2048 && !/\p{Cc}/u.test(value));
    return value;
  }
  check(
    value === null || typeof value === "boolean" ||
      (typeof value === "number" && Number.isSafeInteger(value)),
  );
  return value;
}

type Run = ((ctx: CallbackContext) => unknown) & { parseResult?: (output: unknown) => unknown };
export type Prepare = (id: string, input: unknown) => Run;

/** A pure synchronous parser checks the released input before run can use any ports. */
export type TypedCallback<T, Output = string> = {
  id: string;
  revision: string;
  contract_version: number;
  requested_ports: readonly CallbackPort[];
  input_schema: ObjectValue | boolean;
  parse: (released: unknown) => T;
  run: (input: T, ctx: CallbackContext) => Output | Promise<Output>;
};

/** Only Actions can opt out of the fixed result contract for their role. */
export type ResultAction<T, Output> = TypedCallback<T, NoInfer<Output>> & {
  result_schema: ObjectValue | boolean;
  parseResult: (output: unknown) => Output;
};

type Gate = "prompt_hook" | "tool_call_hook" | "tool_result_hook";
type CallbackRole = "action" | "event_handler" | "tool" | "view" | "ui" | Gate;

function gate(role: string): role is Gate {
  return role === "prompt_hook" || role === "tool_call_hook" || role === "tool_result_hook";
}

export function defineCallback<R extends CallbackRole, T, Output = string>(
  role: R,
  callback: TypedCallback<T> | ResultAction<T, Output>,
) {
  const typed = "result_schema" in callback;
  fields(
    callback,
    "id",
    "revision",
    "contract_version",
    "requested_ports",
    "input_schema",
    "parse",
    "run",
    ...typed ? ["result_schema", "parseResult"] : [],
  );
  const parseResult = typed ? callback.parseResult : undefined;
  if (typed) check(role === "action" && typeof parseResult === "function");
  const { id, revision, contract_version, requested_ports, input_schema, parse, run } = callback;
  check(
    typeof parse === "function" && typeof run === "function" && Array.isArray(requested_ports) &&
      supports(role, requested_ports),
  );
  const definition = {
    role,
    id,
    revision,
    contract_version,
    requested_ports,
    input_schema,
    result_schema: typed
      ? callback.result_schema
      : gate(role)
      ? { enum: ["allow", "veto"] }
      : { type: "string" },
  };
  const prepare: Prepare = (_id, released) => {
    const value = parsedSync(parse(released));
    const invoke: Run = (ctx) => run(value, ctx);
    if (parseResult) invoke.parseResult = parseResult;
    return invoke;
  };
  return { definition, prepare };
}

export function collectCallbacks<D extends Definition>(
  role: D["role"],
  entries: readonly { definition: D; prepare: Prepare }[],
) {
  check(Array.isArray(entries) && entries.length > 0 && entries.length <= 64);
  const byId = new Map<string, Prepare>();
  const definitions = Array.from(entries, (entry) => {
    fields(entry, "definition", "prepare");
    check(
      entry.definition.role === role && typeof entry.prepare === "function" && !byId.has(entry.definition.id),
    );
    byId.set(entry.definition.id, entry.prepare);
    return entry.definition;
  });
  const prepare: Prepare = (id, input) => byId.get(id)!(id, input);
  return { definitions, prepare };
}

// Mixed offers use separate Action and Handler dispatchers, even for same-named definitions.
export async function serveCallbacks(offer: DefinitionOffer, prepare: Prepare, prepareHandler?: Prepare) {
  const manifest = prepareOffer(offer);
  const handlers = manifest.definitions.filter((d) => d.definition.role === "event_handler").length;
  check(
    manifest.definitions.length > 0 &&
      manifest.definitions.every((d) =>
        (d.definition.role === "action" || d.definition.role === "event_handler") &&
        supports(d.definition.role, d.requested_ports)
      ),
  );
  check(
    prepareHandler
      ? handlers > 0 && handlers < manifest.definitions.length
      : handlers === 0 || handlers === manifest.definitions.length,
  );
  await drive(manifest, (role) => role === "event_handler" && prepareHandler ? prepareHandler : prepare);
}

type PortlessMember<T, R> = Omit<TypedCallback<T>, "requested_ports" | "run"> & {
  run: (value: T, clock: CallbackClock) => R | Promise<R>;
};

function portless<T>(role: Gate | "tool" | "view" | "ui", member: PortlessMember<T, string>) {
  fields(member, "id", "revision", "contract_version", "input_schema", "parse", "run");
  const { run } = member;
  check(typeof run === "function");
  return defineCallback(role, {
    ...member,
    requested_ports: [],
    run: (value, { remainingMs }) => run(value, { remainingMs }),
  });
}

export function defineAgentTool<T>(member: PortlessMember<T, string>) {
  check(object(member.input_schema).type === "object");
  return portless("tool", member);
}

export function defineAgentView<T>(member: PortlessMember<T, string>) {
  check(object(member.input_schema).type === "object");
  return portless("view", member);
}

export function defineStatus<T>(member: PortlessMember<T, string>) {
  check(object(member.input_schema).type === "object");
  return portless("ui", member);
}

export function defineAgentGate<T>(role: Gate, member: PortlessMember<T, "allow" | "veto">) {
  check(gate(role));
  return portless(role, member);
}

type GateWithTools<T, Methods extends keyof CallbackContext["tools"]> =
  & Omit<TypedCallback<T>, "requested_ports" | "run">
  & {
    run: (
      input: T,
      ctx: CallbackClock & { tools: Pick<CallbackContext["tools"], Methods> },
    ) => "allow" | "veto" | Promise<"allow" | "veto">;
  };

/** One host-selected inspection view, no Tool invocation or visibility change. */
export function defineToolGate<T>(role: Gate, member: GateWithTools<T, ToolView>) {
  fields(member, "id", "revision", "contract_version", "input_schema", "parse", "run");
  const { run } = member;
  check(gate(role) && typeof run === "function");
  return defineCallback(role, {
    ...member,
    requested_ports: ["tools_inspect"],
    run(value, { remainingMs, tools: { registered, callable, visible } }) {
      return run(value, { remainingMs, tools: { registered, callable, visible } });
    },
  });
}

/** One Prompt's visible pins and a separate, one-use narrowing request. */
export function definePromptFilter<T>(member: GateWithTools<T, "visible" | "setVisible">) {
  fields(member, "id", "revision", "contract_version", "input_schema", "parse", "run");
  const { run } = member;
  check(typeof run === "function");
  return defineCallback("prompt_hook", {
    ...member,
    requested_ports: ["tools_inspect", "tools_set_visible"],
    run(value, { remainingMs, tools: { visible, setVisible } }) {
      return run(value, { remainingMs, tools: { visible, setVisible } });
    },
  });
}

/** One Process, exact role-local routes. No ports on Agent Tools, Views or status. */
export async function serveMembers(offer: {
  name: string;
  revision: string;
  members: readonly ReturnType<typeof defineCallback>[];
}, inert: readonly InertDefinition[] = []) {
  fields(offer, "name", "revision", "members");
  check(
    Array.isArray(offer.members) && Array.isArray(inert) && offer.members.length > 0 &&
      offer.members.length + inert.length <= 64,
  );
  check(inert.every((d) => ["resource", "event", "setting", "state"].includes(d.role)));
  const routes = new Map<string, Prepare>();
  const definitions = Array.from(offer.members, (member) => {
    fields(member, "definition", "prepare");
    const { definition, prepare } = member;
    const { role, id, requested_ports } = definition;
    check(typeof prepare === "function" && Array.isArray(requested_ports));
    check(supports(role, requested_ports));
    routes.set(`${role}/${id}`, prepare);
    return definition;
  });
  const manifest = prepareOffer({
    name: offer.name,
    revision: offer.revision,
    definitions: [...definitions, ...inert],
  });
  await drive(manifest, (role, id) => {
    const prepare = routes.get(`${role}/${id}`);
    check(prepare);
    return prepare;
  });
}

async function drive(
  manifest: ReturnType<typeof prepareOffer>,
  resolve: (role: string, id: string) => Prepare,
) {
  const reader = frames({ allowCR: false });
  const first = await reader.next();
  check(!first.done);
  let last = await answerDescribe(first.value, manifest);
  if (last === undefined) return;
  // Fault replies carry only the request ID, not the invocation.
  let childId = 0n;
  for (;;) {
    const next = await reader.next();
    if (next.done) return;
    const req = fields(next.value, "v", "id", "method", "params");
    const n = hostId(req.id);
    check(n > last && req.v === 3 && req.method === "invoke");
    last = n;
    const p = fields(req.params, "definition", "invocation", "budget", "input");
    const pin = fields(p.definition, "owner", "role", "id", "revision", "contract_version");
    const decl = manifest.definitions.find((d) =>
      d.definition.role === pin.role && d.definition.id === pin.id
    );
    check(
      decl && pin.owner === manifest.name &&
        pin.revision === decl.definition.revision &&
        pin.contract_version === decl.definition.contract_version,
    );
    const ports = decl.requested_ports;
    const invocation = token(p.invocation),
      budget = fields(p.budget, "remaining_ms", "nested_calls", "depth");
    const calls = budget.nested_calls, time = budget.remaining_ms;
    check(
      typeof calls === "number" && Number.isInteger(calls) && calls >= 0 && calls <= 256 &&
        typeof time === "number" && Number.isInteger(time) && time > 0 && time <= 600_000 &&
        typeof budget.depth === "number" && Number.isInteger(budget.depth) && budget.depth >= 0 &&
        budget.depth <= 8,
    );
    const end = performance.now() + time;
    let run: Run;
    try {
      checkValue(p.input, 64 * 1024, 32);
      const parse = resolve(decl.definition.role, decl.definition.id);
      run = parse(decl.definition.id, p.input);
    } catch {
      await writeFrame({ v: 3, id: req.id, ok: false, error: "invalid_argument" });
      return;
    }
    if (performance.now() >= end) {
      await writeFrame({ v: 3, id: req.id, ok: false, error: "limit_exceeded" });
      return;
    }
    let live = true, pending = false, broken = false, credit = calls;
    // A cached rejection is not evidence about a later request or callback.
    let refusal: PortRefusal | undefined;
    const request = async <T,>(
      port: CallbackPort,
      method: string,
      params: Record<string, unknown>,
      decode: (value: unknown) => T,
    ): Promise<T> => {
      check(
        live && !pending && !broken && credit > 0 && performance.now() < end && ports.includes(port),
      );
      check(childId < MAX_U64);
      credit--;
      const id = `c:${++childId}`;
      refusal = undefined;
      pending = true;
      try {
        await writeFrame({ v: 3, id, method, params: { invocation, ...params } });
        const next = await reader.next();
        check(!next.done && live && performance.now() < end);
        const r = object(next.value);
        check(r.v === 3 && r.id === id);
        if (r.ok === false) {
          fields(r, "v", "id", "ok", "error");
          check(
            r.error === "permission_denied" || r.error === "unavailable" ||
              ((port === "events_read" || port === "tools_call" || port === "state_read" ||
                port === "state_append") && r.error === "limit_exceeded") ||
              ((port === "state_read" || port === "state_append") && r.error === "conflict") ||
              (port === "state_append" && r.error === "invalid_argument"),
          );
          refusal = Object.freeze(new PortRefusal(r.error));
          throw refusal;
        }
        fields(r, "v", "id", "ok", "result");
        check(r.ok === true && object(r.result).invocation === invocation);
        return decode(r.result);
      } catch (error) {
        if (!refusal || error !== refusal) broken = true;
        throw error;
      } finally {
        pending = false;
      }
    };
    const inspect = (view: ToolView) =>
      request("tools_inspect", `ctx.tools.${view}`, {}, (value) => toolList(value, view));
    const ctx: CallbackContext = {
      remainingMs: () => live ? Math.max(0, Math.floor(end - performance.now())) : 0,
      tools: {
        registered: () => inspect("registered"),
        callable: () => inspect("callable"),
        visible: () => inspect("visible"),
        call(pin, args) {
          const tool = readPin(pin, "tool");
          checkValue(object(args), 64 * 1024, 32);
          return request("tools_call", "ctx.tools.call", { tool, arguments: args }, (value) => {
            checkValue(value, 128 * 1024, 32);
            const result = fields(value, "invocation", "tool", "receipt", "output");
            check(samePin(tool, readPin(result.tool, "tool")));
            const { content, is_error, truncated } = fields(
              result.output,
              "content",
              "is_error",
              "truncated",
            );
            check(
              typeof content === "string" && typeof is_error === "boolean" && typeof truncated === "boolean",
            );
            return { receipt: token(result.receipt), output: { content, is_error, truncated } };
          });
        },
        setVisible(selected) {
          const tools = toolPins(selected);
          return request("tools_set_visible", "ctx.tools.set_visible", { tools }, (value) => {
            const echoed = toolList(value, "visible");
            check(echoed.length === tools.length && tools.every((p) => echoed.some((e) => samePin(p, e))));
          });
        },
      },
      process: {
        stop(alias) {
          const process = token(alias);
          return request("process_control", "ctx.process.control", { process, action: "stop" }, (v) => {
            const r = fields(v, "invocation", "process", "action", "receipt");
            check(r.process === process && r.action === "stop");
            return token(r.receipt);
          });
        },
      },
      ui: {
        notify(value) {
          return request(
            "ui",
            "ctx.ui.notify",
            { text: uiText(value) },
            (v) => token(fields(v, "invocation", "receipt").receipt),
          );
        },
        confirm(prompt) {
          return request("ui", "ctx.ui.confirm", { prompt: uiText(prompt) }, (v) => {
            const { confirmed } = fields(v, "invocation", "confirmed");
            check(typeof confirmed === "boolean");
            return confirmed;
          });
        },
        select(prompt, choices) {
          check(Array.isArray(choices) && choices.length > 0 && choices.length <= 32);
          const labels = Array.from(choices, token);
          check(new Set(labels).size === labels.length);
          return request("ui", "ctx.ui.select", { prompt: uiText(prompt), choices: labels }, (v) => {
            const { selected } = fields(v, "invocation", "selected");
            if (selected === null) return null;
            const label = token(selected);
            check(labels.includes(label));
            return label;
          });
        },
      },
      events: {
        publish(pin, data) {
          const event = readPin(pin, "event");
          checkValue(object(data), 4096, 8);
          return request("events_publish", "ctx.events.publish", { event, data }, (v) => {
            const result = fields(v, "invocation", "event", "id");
            const echoed = readPin(result.event, "event");
            check(samePin(event, echoed));
            return token(result.id);
          });
        },
        read(pin, after, limit) {
          const page = eventRead(pin, after, limit);
          return request("events_read", "ctx.events.read", page.params, page.decode);
        },
      },
      settings: {
        get(name) {
          const key = token(name);
          return request("settings_get", "ctx.settings.get", { key }, (v) => {
            const result = fields(v, "invocation", "key", "value");
            check(result.key === key);
            return scalar(result.value);
          });
        },
      },
      state: {
        get(name) {
          const key = token(name);
          return request("state_read", "ctx.state.get", { key }, (v) => {
            const r = fields(v, "invocation", "key", "seq", "value");
            const seq = decimalU64(r.seq);
            check(r.key === key && (seq !== 0n || r.value === null));
            checkValue(r.value, 64 * 1024, 32);
            return { seq, value: r.value };
          });
        },
        append(name, expectedSeq, value) {
          const key = token(name);
          check(typeof expectedSeq === "bigint" && expectedSeq >= 0n && expectedSeq < MAX_U64);
          const params = { key, expected_seq: expectedSeq.toString(), value: resultBody(value, 64 * 1024) };
          return request("state_append", "ctx.state.append", params, (v) => {
            const r = fields(v, "invocation", "key", "seq");
            const seq = decimalU64(r.seq);
            check(r.key === key && seq === expectedSeq + 1n);
            return seq;
          });
        },
      },
      models: {
        select(name) {
          const model = token(name);
          return request("models_select", "ctx.models.select", { model }, (v) => {
            check(fields(v, "invocation", "model").model === model);
          });
        },
        read() {
          return request("models_read", "ctx.models.read", {}, (v) => {
            const result = fields(v, "invocation", "models", "selected");
            check(Array.isArray(result.models) && result.models.length <= 32);
            const models = result.models.map(token);
            check(new Set(models).size === models.length);
            const selected = result.selected === null ? null : token(result.selected);
            check(selected === null || models.includes(selected));
            return { models, selected };
          });
        },
      },
    };
    let output: unknown;
    try {
      // Close before output parsing or a synchronous callback's queued microtasks.
      const result = run(ctx);
      const value = result instanceof Promise ? await result : result;
      live = false;
      if (run.parseResult) {
        check(decl.definition.role === "action");
        const parseResult = run.parseResult;
        output = resultBody(parsedSync(parseResult(value)));
      } else {
        output = text(value, (decl.definition.role === "view" ? 32 : 128) * 1024);
      }
      if (gate(decl.definition.role)) check(output === "allow" || output === "veto");
      check(!pending && !broken && performance.now() < end);
    } catch (error) {
      const fault = live && !pending && !broken && refusal && error === refusal
        ? refusal.code
        : "unknown_outcome";
      live = false;
      await writeFrame({
        v: 3,
        id: req.id,
        ok: false,
        error: fault,
      });
      if (fault === "unknown_outcome") return;
      continue;
    }
    await writeFrame({ v: 3, id: req.id, ok: true, result: output });
  }
}
type PortFault = "permission_denied" | "unavailable" | "limit_exceeded" | "conflict" | "invalid_argument";
class PortRefusal extends Error {
  readonly code: PortFault;
  constructor(code: PortFault) {
    super(code);
    this.code = code;
  }
}
