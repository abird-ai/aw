// The stock CLI owns same-user authentication, framing and request admission.
const { execFile, spawn } = require("node:child_process");
const { isAbsolute } = require("node:path");

function requireAbsolutePaths(paths, message) {
  for (const path of paths)
    if (typeof path !== "string" || !isAbsolute(path) || path.includes("\0"))
      throw new Error(message);
}

// One bounded JSON subprocess transport for attached and offline CLI calls.
function callJson(executable, args, { input, signal, timeout = 45000 } = {}) {
  return new Promise((resolve, reject) => {
    const child = execFile(executable, args,
      { encoding: "utf8", maxBuffer: 32 * 1024 * 1024, timeout, signal },
      (error, stdout, stderr) => {
        if (error) return reject(new Error(stderr.trim().slice(-800) || "AW did not return a result.", { cause: error }));
        try { resolve(JSON.parse(stdout)); }
        catch { reject(new Error("Invalid AW response.")); }
      });
    child.stdin.on("error", () => {}); // Refused/closed requests may stop reading.
    child.stdin.end(input === undefined ? undefined : JSON.stringify(input));
  });
}

// Bounded JSON-line observation; consume with backpressure instead of
// buffering the full stream in execFile. One terminal native Result.
async function streamJson(executable, args, { input, signal, onPacket }) {
  const limit = 32 * 1024 * 1024;
  const child = spawn(executable, args, { signal, timeout: 600000 });
  let failure, stderr = "", result, finished = false;
  child.on("error", error => { failure = error; });
  const closed = new Promise(resolve => child.once("close", resolve));
  child.stderr.setEncoding("utf8");
  child.stderr.on("data", text => { stderr = (stderr + text).slice(-800); });
  child.stdin.on("error", () => {});
  child.stdin.end(JSON.stringify(input));
  let parts = [], bytes = 0;
  try {
    for await (const chunk of child.stdout) {
      let start = 0;
      while (start < chunk.length) {
        const newline = chunk.indexOf(10, start);
        const end = newline < 0 ? chunk.length : newline;
        const part = chunk.subarray(start, end);
        bytes += part.length;
        if (bytes > limit) throw new Error("AW observation frame exceeds limit.");
        parts.push(part);
        if (newline < 0) break;
        if (finished) throw new Error("Unexpected packet after AW observation result.");
        const packet = JSON.parse((parts.length === 1 ? parts[0] : Buffer.concat(parts, bytes)).toString("utf8"));
        parts = []; bytes = 0;
        if (packet.kind === "result") {
          result = packet.value;
          finished = true;
        } else if (packet.kind === "event" || packet.kind === "end") {
          onPacket(packet);
        } else throw new Error("Unexpected AW observation packet.");
        start = end + 1;
      }
    }
    const code = await closed;
    if (failure || code !== 0 || signal?.aborted || !finished || bytes)
      throw new Error(stderr.trim() || "AW observation detached or incomplete.", { cause: failure });
    return result;
  } finally {
    if (child.exitCode === null && child.signalCode === null) child.kill();
    await closed;
  }
}

class Owner {
  constructor(executable, socket) {
    requireAbsolutePaths([executable, socket], "Set absolute AW executable and owner socket paths in User Settings.");
    this.executable = executable;
    this.socket = socket;
  }

  call(args, input, signal, timeout) {
    return callJson(this.executable, ["attach", "--server-socket", this.socket, ...args],
      { input, signal, timeout });
  }

  snapshot() { return this.call(["--attach-snapshot"]); }
  command(expected_instance, command) {
    return this.call(["--attach-command"], { expected_instance, command });
  }
  async control(origin, expected_instance, method, params, { key, signal } = {}) {
    const request = { v: 2, id: "editor", method, params,
      ...(key === undefined ? {} : { operation_key: key }) };
    const result = await this.call(["--attach-control-command", origin],
      { expected_instance, request }, signal, 65000);
    if (result?.method !== method) throw new Error("AW Control result differs from the requested method.");
    return result.value;
  }
  submit(request) { return this.call(["--attach-submit"], request); }
  observe(request, { signal, onPacket = () => {} } = {}) {
    return streamJson(this.executable, ["attach", "--server-socket", this.socket, "--attach-observe"],
      { input: request, signal, onPacket });
  }
  receipt(key, { wait = false, signal } = {}) {
    return this.call(["--attach-receipt", key, ...(wait ? ["--attach-wait"] : [])],
      undefined, signal, wait ? 600000 : 45000);
  }
}

module.exports = { Owner, callJson, requireAbsolutePaths };
