// The stock CLI owns same-user authentication, framing and request admission.
const { execFile } = require("node:child_process");
const { isAbsolute } = require("node:path");

class Owner {
  constructor(executable, socket) {
    for (const path of [executable, socket]) {
      if (typeof path !== "string" || !isAbsolute(path) || path.includes("\0"))
        throw new Error("Set absolute AW executable and owner socket paths in User Settings.");
    }
    this.executable = executable;
    this.socket = socket;
  }

  call(args, input, signal, timeout = 45000) {
    return new Promise((resolve, reject) => {
      const child = execFile(this.executable, ["attach", "--server-socket", this.socket, ...args],
        { encoding: "utf8", maxBuffer: 32 * 1024 * 1024, timeout, signal },
        (error, stdout, stderr) => {
          if (error) return reject(new Error(stderr.trim().slice(-800) || "Owner attachment did not return a result.", { cause: error }));
          try { resolve(JSON.parse(stdout)); }
          catch { reject(new Error("Invalid owner response.")); }
        });
      child.stdin.on("error", () => {}); // A refused/closed attachment may stop reading.
      child.stdin.end(input === undefined ? undefined : JSON.stringify(input));
    });
  }

  snapshot() { return this.call(["--attach-snapshot"]); }
  submit(request) { return this.call(["--attach-submit"], request); }
  receipt(key, { wait = false, signal } = {}) {
    return this.call(["--attach-receipt", key, ...(wait ? ["--attach-wait"] : [])],
      undefined, signal, wait ? 600000 : 45000);
  }
}

module.exports = { Owner };
