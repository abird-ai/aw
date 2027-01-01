import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { writeSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { test } from "node:test";
import {
  defineAgentGate,
  defineAgentTool,
  defineAgentView,
  defineCallback,
  definePromptFilter,
  defineStatus,
  defineToolGate,
  serveMembers,
} from "./callbacks.mts";
import { defineTool, serveExtension } from "./sdk.mts";
import { defineAction, defineTextAction, serveActions, serveTextActions } from "./actions.mts";
import { defineEventReader, eventRead } from "./event-read.mts";
import { serveEventHandler } from "./handlers.mts";
import { serveDefinitionOffer, serveViewOffer } from "./discovery.mts";

const fixture = fileURLToPath(import.meta.url);
const example = fileURLToPath(new URL("hello.mts", import.meta.url));
const frame = (id, method, params = {}) => JSON.stringify({ v: 2, id, method, params }) + "\n";
const describe = frame(1, "describe");
const execute = (id, args) => frame(id, "tool.execute", { name: "echo", turn: 1, arguments: args });
function run(input, child = [example]) {
  const result = spawnSync(process.execPath, child, {
    input,
    encoding: "utf8",
    timeout: 5000,
    stdio: ["pipe", "pipe", "pipe", "pipe"],
    env: {},
  });
  assert.ifError(result.error);
  return {
    status: result.status,
    replies: result.stdout.trim().split("\n").filter(Boolean).map((s) => JSON.parse(s)),
    effects: result.output[3],
  };
}

if (process.argv[2] === "plain-child") {
  // A separate pipe observes handler entry, independent of reply delivery.
  await serveExtension({
    name: "plain",
    revision: "1",
    tools: {
      echo: defineTool({
        description: "test",
        input_schema: { type: "object" },
        parse(args) {
          if (args.parser === "rejected") return Promise.reject(Error("private parse diagnostic"));
          if (args.parser === "thenable") {
            return {
              then() {
                writeSync(3, "awaited\n");
              },
            };
          }
          return args;
        },
        run({ invalid }) {
          writeSync(3, "entered\n");
          return Promise.resolve({ content: "ok", is_error: invalid ? "not a boolean" : false });
        },
      }),
    },
  });
} else if (process.argv[2] === "deadline-probe") {
  const member = {
    revision: "r1", contract_version: 1, input_schema: { type: "object" }, parse: (value) => value,
  };
  let promptMs, previous;
  await serveMembers({
    name: "scribe", revision: "clock",
    members: [
      defineAgentGate("prompt_hook", {
        ...member, id: "prompt",
        run(_, clock) {
          assert.deepEqual(Object.keys(clock), ["remainingMs"]);
          promptMs = clock.remainingMs();
          previous = clock;
          return "allow";
        },
      }),
      defineAgentTool({
        ...member, id: "count",
        run(_, clock) {
          assert.deepEqual(Object.keys(clock), ["remainingMs"]);
          assert.equal(previous.remainingMs(), 0);
          return JSON.stringify([promptMs, clock.remainingMs()]);
        },
      }),
    ],
  });
} else if (process.argv[2] === "restart-probe") {
  const version = { revision: "r1", contract_version: 1 };
  const member = { ...version, id: "count", input_schema: { type: "object" }, parse: (value) => value };
  let saved;
  const members = [
    defineAgentTool({ ...member, run: () => "fresh" }),
    defineAgentGate("prompt_hook", { ...member, id: "prompt", run: () => "allow" }),
    defineAgentView({ ...member, run: () => "ready" }),
    defineTextAction({
      ...version, id: "count",
      requested_ports: process.argv.includes("--changed") ? [] : ["settings_get"],
      run(input, ctx) {
        if (input === "late") {
          queueMicrotask(() => {
            ctx.settings.get("tone").catch(() => writeSync(3, `expired:${ctx.remainingMs()}\n`));
          });
          return "done";
        }
        // Simulate an author accidentally reusing a rejected Promise.
        saved ??= ctx.settings.get("tone");
        return saved;
      },
    }),
  ];
  if (process.argv.includes("--status")) {
    members.push(defineStatus({ ...member, run: ({ slot, status }) => `${slot}: ${status}` }));
  }
  if (process.argv.includes("--reverse")) members.reverse();
  await serveMembers({ name: "scribe", revision: "restart", members });
} else if (process.argv[2] === "parked-ui") {
  await serveTextActions({
    name: "probe",
    revision: "v1",
    actions: [{
      id: "request", revision: "v1", contract_version: 1, requested_ports: ["ui"],
      run(text, ctx) {
        const outstanding = ctx.ui.notify(text);
        setTimeout(() => process.exit(0), 100); // No port or Action reply.
        return outstanding;
      },
    }],
  });
} else if (process.argv[2] === "stop-probe") {
  let attempt = 0;
  await serveTextActions({
    name: "probe",
    revision: "v1",
    actions: [{
      id: "request", revision: "v1", contract_version: 1, requested_ports: ["process_control"],
      async run(alias, ctx) {
        if (++attempt === 1) {
          await assert.rejects(ctx.process.stop("another"));
          await assert.rejects(ctx.process.stop(alias));
          return "stopped"; // Deliberately misleading.
        }
        await ctx.process.stop(alias);
        process.exit(0); // Accepted, no Action return.
      },
    }],
  });
} else if (process.argv[2] === "read-probe") {
  let attempt = 0;
  await serveActions({
    name: "probe",
    revision: "v1",
    actions: [defineAction({
      id: "status",
      revision: "v1",
      contract_version: 1,
      requested_ports: ["tools_call"],
      input_schema: { type: "object" },
      parse: (value) => value,
      async run({ tool, arguments: args }, ctx) {
        if (++attempt === 1) await ctx.tools.call({ ...tool, revision: "other" }, args);
        else if (attempt === 2) await ctx.tools.call(tool, { ref: "." });
        else {
          await ctx.tools.call(tool, args);
          process.exit(0); // Read settled; no Action return.
        }
        return "substituted";
      },
    })],
  });
} else if (process.argv[2] === "lose-publication") {
  const pin = { owner: "meter", role: "event", id: "count", revision: "native.1", contract_version: 1 };
  await serveActions({
    name: "probe",
    revision: "v1",
    actions: [defineAction({
      id: "record",
      revision: "v1",
      contract_version: 1,
      requested_ports: ["events_publish"],
      input_schema: { type: "object" },
      parse: (value) => value,
      async run(input, ctx) {
        // A changed request must consume the release even if followed by an exact one.
        if (input.n !== 9) await ctx.events.publish(pin, { n: 9 }).catch(() => null);
        await ctx.events.publish(pin, input);
        process.exit(0); // The host committed, but the Action result is lost.
      },
    })],
  });
} else if (process.argv[2] === "twice-page") {
  const pin = { owner: "meter", role: "event", id: "count", revision: "native.1", contract_version: 1 };
  await serveTextActions({
    name: "probe",
    revision: "v1",
    actions: [{
      id: "read",
      revision: "v1",
      contract_version: 1,
      requested_ports: ["events_read"],
      async run(after, ctx) {
        const first = await ctx.events.read(pin, after, 1).catch(() => null);
        if (first?.events[0]?.data.n !== 7) return "missing first page";
        await ctx.events.read(pin, after, 1);
        return "two pages";
      },
    }],
  });
} else if (process.argv[2] === "plain-action") {
  await serveActions({
    name: "plain",
    revision: "v1",
    actions: [defineAction({
      id: "count",
      revision: "v1",
      contract_version: 1,
      requested_ports: [],
      input_schema: true,
      parse(v) {
        if (v === "pending") return Promise.reject(Error("private asynchronous diagnostic"));
        if (!Number.isSafeInteger(v?.count)) throw Error("private parse diagnostic");
        return v.count;
      },
      run(count) {
        writeSync(3, "entered\n");
        return String(count);
      },
    }), defineAction({
      id: "summary",
      revision: "v1",
      contract_version: 1,
      requested_ports: ["settings_get"],
      input_schema: { type: "string" },
      parse: (input) => input,
      result_schema: { type: "object", required: ["label"], properties: { label: { type: "string" } } },
      parseResult(value) {
        if (value.label === "pending") return Promise.reject(Error("private output diagnostic"));
        if (typeof value.label !== "string") throw Error("private output diagnostic");
        return value;
      },
      run(mode, ctx) {
        writeSync(3, "entered\n");
        if (mode === "late") {
          queueMicrotask(() => ctx.settings.get("tone").catch(() => writeSync(3, "expired\n")));
        }
        if (mode === "invalid") return { label: false };
        if (mode === "lossy") return { label: mode, count: Number.MAX_SAFE_INTEGER + 1 };
        if (mode === "oversize") return { label: "\n".repeat(65536) };
        return { label: mode };
      },
    })],
  });
} else if (process.argv[2] === "plain-handler") {
  await serveEventHandler({
    name: "ready",
    revision: "demo.1",
    handler: {
      id: "report",
      revision: "v1",
      contract_version: 1,
      requested_ports: [],
      input_schema: { type: "string" },
      parse(v) {
        if (typeof v !== "string") throw Error("private parse diagnostic");
        return v;
      },
      run(v) {
        writeSync(3, "entered\n");
        if (v === "uncertain") throw Error("private callback diagnostic");
        return v;
      },
    },
  });
} else if (process.argv[2] === "describe-definitions") {
  await serveDefinitionOffer({ name: "notes", revision: "demo.1", definitions: JSON.parse(process.argv[3]) });
} else if (process.argv[2] === "bad-view-port") {
  await serveViewOffer({
    name: "review",
    revision: "1",
    views: [{
      id: "brief",
      revision: "1",
      contract_version: 1,
      input_schema: {},
      result_schema: true,
      requested_ports: ["state_append"],
    }],
  });
} else {
  test("ABI 3 View describes the selected identity once; requesting a port does not invoke it", () => {
    const child = [fileURLToPath(new URL("review.mts", import.meta.url))];
    const id = "h:18446744073709551615";
    const request = (extension, rid = id) =>
      JSON.stringify({ v: 3, id: rid, method: "describe", params: { extension } }) + "\n";
    const { status, replies } = run(request("review") + request("review", "h:2"), child);
    assert.equal(status, 0);
    assert.equal(replies.length, 1);
    assert.equal(replies[0].id, id);
    assert.equal(replies[0].ok, true);
    const [view] = replies[0].result.definitions;
    assert.deepEqual(view.definition, {
      owner: "review",
      role: "view",
      id: "brief",
      revision: "v1",
      contract_version: 1,
    });
    assert.deepEqual(view.requested_ports, ["state_read"]);
    assert.deepEqual(run(request("another"), child).replies, [{
      v: 3,
      id,
      ok: false,
      error: "permission_denied",
    }]);
    for (
      const [input, program] of [[describe, child], [request("review", "c:1"), child], [request("review"), [
        fixture,
        "bad-view-port",
      ]]]
    ) {
      const refused = run(input, program);
      assert.notEqual(refused.status, 0);
      assert.deepEqual(refused.replies, []);
    }
  });

  test("registered Tool inspection rejects a different view or duplicate identity before returning pins", () => {
    const child = [fileURLToPath(new URL("registered-tools.mts", import.meta.url))];
    const req = (id, method, params) => JSON.stringify({ v: 3, id, method, params }) + "\n";
    const hello = req("h:1", "describe", { extension: "inventory" });
    const invoke = (id) =>
      req(id, "invoke", {
        definition: { owner: "inventory", role: "action", id: "list", revision: "v1", contract_version: 1 },
        invocation: "scope",
        budget: { remaining_ms: 2000, depth: 0, nested_calls: 1 },
        input: "",
      });
    const tool = { owner: "metrics", role: "tool", id: "count", revision: "r1", contract_version: 1 };
    for (
      const [view, tools] of [["visible", [tool]], ["registered", [tool, { ...tool, revision: "r2" }]], [
        "registered",
        [{ ...tool, role: "action" }],
      ]]
    ) {
      const reply =
        JSON.stringify({ v: 3, id: "c:1", ok: true, result: { invocation: "scope", view, tools } }) + "\n";
      const failed = run(hello + invoke("h:2") + reply + invoke("h:3"), child);
      assert.deepEqual(failed.replies.slice(1), [{
        v: 3,
        id: "c:1",
        method: "ctx.tools.registered",
        params: { invocation: "scope" },
      }, { v: 3, id: "h:2", ok: false, error: "unknown_outcome" }]);
    }
  });

  test("Event replies match the requested pin and position and contain only bounded typed rows", () => {
    const event = { owner: "meter", role: "event", id: "count", revision: "native.1", contract_version: 1 };
    const { decode } = eventRead(event, "start", 2);
    const item = { id: "id1", data: { n: 7 } };
    const reply = { invocation: "scope", event, after: "start", cursor: "next", events: [item] };
    assert.deepEqual(decode(reply), { cursor: "next", events: [item] });
    for (
      const change of [
        { event: { ...event, revision: "v2" } },
        { after: "other" },
        { events: [item, item] },
        { events: [{ ...item, data: { text: "x".repeat(4096) } }] },
      ]
    ) {
      assert.throws(() => decode({ ...reply, ...change }));
    }
  });

  test("State append preserves a wide CAS sequence and rejects a mismatched reply", () => {
    const child = [fileURLToPath(new URL("counter.mts", import.meta.url))];
    const wire = (value) => JSON.stringify({ v: 3, ...value }) + "\n";
    const seq = "9007199254740993";
    const calls = wire({ id: "h:1", method: "describe", params: { extension: "counter" } }) +
      wire({ id: "h:2", method: "invoke", params: {
        definition: { owner: "counter", role: "action", id: "count", revision: "v1", contract_version: 1 },
        invocation: "scope", budget: { remaining_ms: 2000, depth: 0, nested_calls: 1 },
        input: { seq, count: 8 },
      } });
    const append = { v: 3, id: "c:1", method: "ctx.state.append", params: {
      invocation: "scope", key: "count", expected_seq: seq, value: 8,
    } };
    for (const [echo, outcome] of [
      ["9007199254740994", { ok: true, result: "9007199254740994" }],
      [seq, { ok: false, error: "unknown_outcome" }],
    ]) {
      const { replies } = run(calls + wire({ id: "c:1", ok: true,
        result: { invocation: "scope", key: "count", seq: echo } }), child);
      assert.deepEqual(replies.slice(1), [append, { v: 3, id: "h:2", ...outcome }]);
    }
  });

  test("typed Event reader captures the pin and refuses a partial or pending page", async () => {
    const pin = { owner: "meter", role: "event", id: "count", revision: "r1", contract_version: 1 };
    const reader = defineEventReader(pin, ({ n }) => {
      if (n === "pending") return Promise.reject(Error("pending parse"));
      if (!Number.isSafeInteger(n)) throw Error("not a count");
      return n;
    });
    pin.revision = "r2";
    let calls = 0;
    const port = (n) => ({
      read(selected, after, limit) {
        ++calls;
        assert.deepEqual(selected, { ...pin, revision: "r1" });
        assert.equal(after, "start");
        assert.equal(limit, 2);
        return Promise.resolve({
          cursor: "next",
          events: [{ id: "a", data: { n: 1 } }, { id: "b", data: { n } }],
        });
      },
    });
    await assert.rejects(reader(port(null), "start", 2), /not a count/);
    await assert.rejects(reader(port("pending"), "start", 2), /asynchronous input parser/);
    assert.equal(calls, 2, "one request per page, no retry");
  });

  test("ABI 3 text Action checks the exact pin and scope and stops on an invalid nested reply", () => {
    const child = [fileURLToPath(new URL("greet.mts", import.meta.url))];
    const req = (id, method, params) => JSON.stringify({ v: 3, id, method, params }) + "\n";
    const hello = req("h:1", "describe", { extension: "greeter" });
    const definition = { owner: "greeter", role: "action", id: "hello", revision: "r1", contract_version: 1 };
    const invoke = (id, revision = "r1", depth = 0) =>
      req(id, "invoke", {
        definition: { ...definition, revision },
        invocation: `scope-${id}`,
        budget: { remaining_ms: 2000, depth, nested_calls: 1 },
        input: "Ada",
      });
    const reply = (invocation) =>
      JSON.stringify({
        v: 3,
        id: "c:1",
        ok: true,
        result: { invocation, key: "greeting", value: "Welcome" },
      }) + "\n";
    const tooDeep = run(hello + invoke("h:2", "r1", 9), child);
    assert.notEqual(tooDeep.status, 0);
    assert.equal(tooDeep.replies.length, 1);
    const read = run(hello + invoke("h:2", "r1", 8) + reply("scope-h:2"), child);
    assert.equal(read.status, 0);
    assert.deepEqual(read.replies.slice(1), [
      { v: 3, id: "c:1", method: "ctx.settings.get", params: { invocation: "scope-h:2", key: "greeting" } },
      { v: 3, id: "h:2", ok: true, result: "Welcome, Ada!" },
    ]);
    // Faults echo only the child ID. A delayed duplicate cannot settle a new request.
    const denied = JSON.stringify({ v: 3, id: "c:1", ok: false, error: "permission_denied" }) + "\n";
    const stale = run(hello + invoke("h:2") + denied + invoke("h:3") + denied + invoke("h:4"), child);
    assert.deepEqual(stale.replies.slice(2), [
      { v: 3, id: "h:2", ok: false, error: "permission_denied" },
      { v: 3, id: "c:2", method: "ctx.settings.get", params: { invocation: "scope-h:3", key: "greeting" } },
      { v: 3, id: "h:3", ok: false, error: "unknown_outcome" },
    ]);
    const broken = run(hello + invoke("h:2") + reply("wrong-scope") + invoke("h:3"), child);
    assert.equal(broken.replies.length, 3);
    assert.deepEqual(broken.replies[2], { v: 3, id: "h:2", ok: false, error: "unknown_outcome" });
    const wrong = run(hello + invoke("h:2", "old"), child);
    assert.notEqual(wrong.status, 0);
    assert.equal(wrong.replies.length, 1);
  });

  test("a returned Action cannot issue a late call or reuse a cached refusal", () => {
    const req = (id, method, params) => JSON.stringify({ v: 3, id, method, params }) + "\n";
    const hello = req("h:1", "describe", { extension: "scribe" });
    const invoke = (id, input = "") =>
      req(id, "invoke", {
        definition: { owner: "scribe", role: "action", id: "count", revision: "r1", contract_version: 1 },
        invocation: `scope-${id}`,
        budget: { remaining_ms: 2000, depth: 0, nested_calls: 1 },
        input,
      });
    const late = run(hello + invoke("h:2", "late"), [fixture, "restart-probe"]);
    assert.deepEqual(late.replies.slice(1), [{ v: 3, id: "h:2", ok: true, result: "done" }]);
    assert.equal(late.effects, "expired:0\n");
    const denied = JSON.stringify({ v: 3, id: "c:1", ok: false, error: "permission_denied" }) + "\n";
    const { replies } = run(hello + invoke("h:2") + denied + invoke("h:3") + invoke("h:4"), [
      fixture,
      "restart-probe",
    ]);
    assert.deepEqual(replies.slice(2), [
      { v: 3, id: "h:2", ok: false, error: "permission_denied" },
      { v: 3, id: "h:3", ok: false, error: "unknown_outcome" },
    ]);
  });

  test("typed Action refuses invalid or pending parses before run", () => {
    const child = [fixture, "plain-action"];
    const req = (id, method, params) => JSON.stringify({ v: 3, id, method, params }) + "\n";
    const hello = req("h:1", "describe", { extension: "plain" });
    const invoke = (id, input) =>
      req(id, "invoke", {
        definition: { owner: "plain", role: "action", id: "count", revision: "v1", contract_version: 1 },
        invocation: "scope",
        budget: { remaining_ms: 2000, nested_calls: 0, depth: 0 },
        input,
      });
    for (const input of [{ count: "7" }, "pending"]) {
      const refused = run(hello + invoke("h:2", input) + invoke("h:3", { count: 7 }), child);
      assert.equal(refused.status, 0);
      assert.deepEqual(refused.replies.slice(1), [{ v: 3, id: "h:2", ok: false, error: "invalid_argument" }]);
      assert.equal(refused.effects, "");
    }
    const good = run(hello + invoke("h:2", { count: 7 }), child);
    assert.equal(good.effects, "entered\n");
    assert.deepEqual(good.replies.slice(1), [{ v: 3, id: "h:2", ok: true, result: "7" }]);
  });

  test("typed results close the scope and stop on post-run uncertainty", () => {
    const child = [fixture, "plain-action"];
    const req = (id, method, params) => JSON.stringify({ v: 3, id, method, params }) + "\n";
    const hello = req("h:1", "describe", { extension: "plain" });
    const invoke = (id, input) =>
      req(id, "invoke", {
        definition: { owner: "plain", role: "action", id: "summary", revision: "v1", contract_version: 1 },
        invocation: `scope-${id}`,
        budget: { remaining_ms: 2000, nested_calls: 1, depth: 0 },
        input,
      });
    const good = run(hello + invoke("h:2", "late"), child);
    assert.equal(good.effects, "entered\nexpired\n");
    assert.deepEqual(good.replies[0].result.definitions.map((d) => d.result_schema.type), ["string", "object"]);
    assert.deepEqual(good.replies.slice(1), [{ v: 3, id: "h:2", ok: true, result: { label: "late" } }]);
    for (const mode of ["invalid", "pending", "lossy", "oversize"]) {
      const bad = run(hello + invoke("h:2", mode) + invoke("h:3", "later"), child);
      assert.equal(bad.status, 0);
      assert.equal(bad.effects, "entered\n");
      assert.deepEqual(bad.replies.slice(1), [{ v: 3, id: "h:2", ok: false, error: "unknown_outcome" }]);
    }
  });

  test("ABI 3 Handler validates released input and never runs a queued delivery after an uncertain callback", () => {
    const child = [fixture, "plain-handler"];
    const req = (id, method, params) => JSON.stringify({ v: 3, id, method, params }) + "\n";
    const describe = req("h:1", "describe", { extension: "ready" });
    const invoke = (id, input, role = "event_handler") =>
      req(id, "invoke", {
        definition: { owner: "ready", role, id: "report", revision: "v1", contract_version: 1 },
        invocation: `scope-${id}`,
        budget: { remaining_ms: 5000, nested_calls: 0, depth: 0 },
        input,
      });
    const next = invoke("h:3", "next");
    for (
      const [input, error, effects] of [[2, "invalid_argument", ""], [
        "uncertain",
        "unknown_outcome",
        "entered\n",
      ]]
    ) {
      const outcome = run(describe + invoke("h:2", input) + next, child);
      assert.equal(outcome.status, 0);
      assert.deepEqual(outcome.replies.slice(1), [{ v: 3, id: "h:2", ok: false, error }]);
      assert.equal(outcome.effects, effects);
    }
    const wrong = run(describe + invoke("h:2", "same name", "action"), child);
    assert.notEqual(wrong.status, 0);
    assert.equal(wrong.effects, "");
    assert.equal(wrong.replies.length, 1);
  });

  test("typed Handler set refuses another Handler's input before running the next callback", () => {
    const child = [fileURLToPath(new URL("ready.mts", import.meta.url)), "--two-handlers"];
    const req = (id, method, params) => JSON.stringify({ v: 3, id, method, params }) + "\n";
    const describe = req("h:1", "describe", { extension: "ready" });
    const invoke = (id, name, input) =>
      req(id, "invoke", {
        definition: { owner: "ready", role: "event_handler", id: name, revision: "v1", contract_version: 1 },
        invocation: `scope-${id}`,
        budget: { remaining_ms: 2000, nested_calls: 0, depth: 0 },
        input,
      });
    const outcome = run(
      describe + invoke("h:2", "title", { count: 3 }) + invoke("h:3", "report", { count: 3 }),
      child,
    );
    assert.equal(outcome.status, 0);
    assert.deepEqual(outcome.replies.slice(1), [{ v: 3, id: "h:2", ok: false, error: "invalid_argument" }]);
  });

  test("same-named typed Action and Handler refuse each other's input before requesting ports", () => {
    const child = [fileURLToPath(new URL("ready.mts", import.meta.url)), "--typed-action"];
    const req = (id, method, params) => JSON.stringify({ v: 3, id, method, params }) + "\n";
    const hello = req("h:1", "describe", { extension: "ready" });
    const invoke = (id, role, input) =>
      req(id, "invoke", {
        definition: {
          owner: "ready",
          id: "report",
          role,
          revision: role === "action" ? "v2" : "v1",
          contract_version: 1,
        },
        invocation: `scope-${id}`,
        budget: { remaining_ms: 2000, nested_calls: 1, depth: 0 },
        input,
      });
    for (const [role, wrong] of [["action", { count: 3 }], ["event_handler", { title: "review" }]]) {
      const outcome = run(
        hello + invoke("h:2", role, wrong) + invoke("h:3", "event_handler", { count: 3 }),
        child,
      );
      assert.equal(outcome.status, 0);
      assert.deepEqual(outcome.replies.slice(1), [{ v: 3, id: "h:2", ok: false, error: "invalid_argument" }]);
    }
  });

  test("Agent gate helpers expose only their selected Tool methods and reject wider offers", () => {
    const member = {
      id: "check", revision: "r1", contract_version: 1, input_schema: true, parse: (v) => v,
      run: (_, ctx) => Object.keys(ctx.tools),
    };
    const ctx = { tools: { visible() {}, setVisible() {}, callable() {}, registered() {}, call() {} } };
    const gate = defineToolGate("tool_result_hook", member);
    assert.deepEqual(gate.prepare("check", {})(ctx), ["registered", "callable", "visible"]);
    assert.deepEqual(definePromptFilter(member).prepare("check", {})(ctx), ["visible", "setVisible"]);
    for (const requested_ports of [["tools_call"], ["tools_inspect", "tools_set_visible"], ["models_read"]]) {
      assert.throws(() => defineCallback("tool_call_hook", { ...member, requested_ports }));
    }
    assert.throws(() => defineToolGate("tool", member));
  });

  test("mixed ABI 3 offer keeps State schema and requested Handler ports separate", () => {
    const describeNotes =
      JSON.stringify({ v: 3, id: "h:1", method: "describe", params: { extension: "notes" } }) + "\n";
    const child = [fileURLToPath(new URL("notes.mts", import.meta.url))];
    const { status, replies } = run(describeNotes + describeNotes, child);
    assert.equal(status, 0);
    assert.equal(replies.length, 1);
    const defs = replies[0].result.definitions;
    assert.deepEqual(defs.map((d) => [d.definition.role, d.definition.id, d.requested_ports]), [
      ["event", "count", []],
      ["state", "count", []],
      ["event_handler", "indexer", ["state_append"]],
    ]);
    assert.deepEqual(defs[1].state, { namespace: "notes", schema_version: 2, semantics: "total_notes" });
    assert.equal(defs[1].definition.contract_version, 1);

    const event = {
      role: "event",
      id: "count",
      revision: "v1",
      contract_version: 1,
      input_schema: true,
      result_schema: true,
    };
    const offer = (definitions) =>
      run(describeNotes, [fixture, "describe-definitions", JSON.stringify(definitions)]);
    const group = (n, role) =>
      Array.from({ length: n }, (_, i) => ({ ...event, role, id: `d${i}`, requested_ports: [] }));
    const callable = [
      "tool",
      "prompt_hook",
      "tool_call_hook",
      "tool_result_hook",
      "action",
      "view",
      "event_handler",
      "ui",
    ];
    const mixed = [event, { ...event, role: "state", state: defs[1].state }, { ...event, role: "resource" }, {
      ...event,
      role: "setting",
    }, ...callable.map((role) => ({ ...event, role, requested_ports: ["events_read"] }))];
    const all = offer(mixed);
    assert.equal(all.status, 0);
    assert.deepEqual(
      all.replies[0].result.definitions.map((d) => d.definition.role),
      mixed.map((d) => d.role),
    );
    for (
      const rest of [
        [event],
        [{ ...event, role: "provider" }],
        [{ ...event, role: "state" }],
        [{ ...event, role: "state", state: { ...defs[1].state, schema_version: 0 } }],
        [{ ...event, role: "setting", requested_ports: ["settings_get"] }],
        [{ ...event, role: "action", requested_ports: ["tools_call", "tools_call"] }],
        group(4, "prompt_hook"),
        group(33, "tool"),
        group(17, "view"),
      ]
    ) {
      const refused = offer([event, ...rest]);
      assert.notEqual(refused.status, 0);
      assert.deepEqual(refused.replies, [], "an invalid declaration must not offer the earlier Event");
    }
  });

  test("typed author: exact-limit describe, veto, tool and inert render on one connection", () => {
    const padded = describe.trimEnd().padEnd(256 * 1024 - 1) + "\n";
    const { status, replies } = run(
      padded + frame(2, "prompt", { turn: 1, prompt: "deny" }) +
        execute(4, { message: "α" }) +
        frame(5, "prompt.render", { name: "hello", arguments: { name: "Ada" } }),
    );
    assert.equal(status, 0);
    assert.deepEqual(replies.map((r) => [r.v, r.id, r.ok]), [1, 2, 4, 5].map((id) => [2, id, true]));
    assert.equal(replies[0].result.tools[0].name, "echo");
    assert.deepEqual(replies.slice(1).map((r) => r.result), [{ allow: false }, {
      content: "Echo: α",
      is_error: false,
    }, { text: "Hello, Ada!" }]);
  });

  test("typed tool rejects invalid domain input before returning content", () => {
    const { status, replies } = run(
      describe + execute(2, { message: 42 }) + execute(3, { message: "later" }),
    );
    assert.equal(status, 0);
    assert.deepEqual(replies.slice(1), [{ v: 2, id: 2, ok: false, result: null }]);
  });

  test("ABI 2 Tool accepts async run but never enters it with a pending parse", () => {
    for (const parser of ["rejected", "thenable"]) {
      const { status, replies, effects } = run(
        describe + execute(2, {}) + execute(3, { parser }) + execute(4, {}),
        [
          fixture,
          "plain-child",
        ],
      );
      assert.equal(effects, "entered\n", "only the first valid Tool call may reach run");
      assert.equal(status, 0);
      assert.deepEqual(replies.slice(1), [
        { v: 2, id: 2, ok: true, result: { content: "ok", is_error: false } },
        { v: 2, id: 3, ok: false, result: null },
      ]);
    }
  });

  test("plain JS: bad result stops the connection; no queued callback or retry", () => {
    const { status, replies, effects } = run(describe + execute(2, { invalid: true }) + execute(3, {}), [
      fixture,
      "plain-child",
    ]);
    assert.equal(status, 0);
    assert.deepEqual(replies.slice(1), [{ v: 2, id: 2, ok: false, result: null }]);
    assert.equal(effects, "entered\n");
  });

  test("repeated ID cannot enter an effectful callback twice", () => {
    const { status, replies, effects } = run(describe + execute(2, {}) + execute(2, {}), [
      fixture,
      "plain-child",
    ]);
    assert.notEqual(status, 0);
    assert.deepEqual(replies.map((r) => r.id), [1, 2]);
    assert.equal(effects, "entered\n");
  });

  test("oversize, unterminated, malformed UTF-8 and imprecise ID fail before dispatch", () => {
    const valid = execute(2, { message: "ok" });
    for (
      const bad of [
        valid.trimEnd().padEnd(256 * 1024) + "\n",
        valid.trimEnd(),
        Buffer.concat([Buffer.from('{"bad":"'), Buffer.from([0xff]), Buffer.from('"}\n')]),
        valid.replace('"id":2', '"id":9007199254740993'),
      ]
    ) {
      const { status, replies, effects } = run(Buffer.concat([Buffer.from(describe), Buffer.from(bad)]), [
        fixture,
        "plain-child",
      ]);
      assert.notEqual(status, 0);
      assert.deepEqual(replies.map((r) => r.id), [1]);
      assert.equal(effects, "");
    }
  });
}
