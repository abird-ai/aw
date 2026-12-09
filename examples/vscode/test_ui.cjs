// Shared optional workbench interaction fixture.
const assert = require("node:assert/strict");
const vscode = require("vscode");
const delay = ms => new Promise(resolve => setTimeout(resolve, ms));

async function until(read, label) {
  const deadline = Date.now() + 15000;
  do {
    const value = await read();
    if (value) return value;
    await delay(50);
  } while (Date.now() < deadline);
  throw new Error("Timed out waiting for " + label);
}

// Drive only the actual editor's user-facing input and approval controls.
async function renderer() {
  const targets = await (await fetch("http://127.0.0.1:" + process.env.AW_IDE_CDP + "/json/list")).json();
  const target = targets.find(t => t.type === "page" && t.url.includes("workbench"));
  assert(target, "Workbench renderer unavailable");
  const ws = new WebSocket(target.webSocketDebuggerUrl);
  await new Promise((resolve, reject) => {
    ws.onopen = resolve;
    ws.onerror = () => reject(new Error("Workbench connection failed"));
  });
  let id = 0;
  async function call(method, params) {
    const next = ++id;
    return new Promise((resolve, reject) => {
      const timer = setTimeout(() => finish(reject, new Error("Workbench response timeout: " + method)), 5000);
      function finish(fn, value) {
        clearTimeout(timer);
        ws.removeEventListener("message", receive);
        fn(value);
      }
      function receive(event) {
        const reply = JSON.parse(event.data);
        if (reply.id !== next) return;
        if (reply.error) finish(reject, new Error(reply.error.message));
        else finish(resolve, reply.result);
      }
      ws.addEventListener("message", receive);
      ws.send(JSON.stringify({ id: next, method, params }));
    });
  }
  async function evaluate(expression) {
    const response = await call("Runtime.evaluate", { expression, returnByValue: true });
    if (response.exceptionDetails) throw new Error(response.exceptionDetails.text);
    return response.result.value;
  }
  return {
    close: () => ws.close(),
    text: () => evaluate("document.body.innerText"),
    async instruction(text, placeholder) {
      await until(() => evaluate(`(() => {
        const input = document.querySelector(".quick-input-widget input");
        if (!input || !input.getClientRects().length) return false;
        const expected = ${JSON.stringify(placeholder ?? null)};
        if (expected && input.placeholder !== expected && input.getAttribute("aria-label") !== expected) return false;
        input.focus(); input.select(); return true;
      })()`), placeholder || "quick input");
      await call("Input.insertText", { text });
      await until(() => evaluate(`document.querySelector(".quick-input-widget input")?.value === ${JSON.stringify(text)}`), "typed instruction");
      // Use the editor's ordinary quick-input acceptance command.
      await vscode.commands.executeCommand("workbench.action.acceptSelectedQuickOpenItem");
    },
    async click(label) {
      try {
        await until(() => evaluate(`(() => {
          const button = [...document.querySelectorAll("button, [role=button], .monaco-button")].find(
            b => b.getClientRects().length && !b.disabled && b.getAttribute("aria-disabled") !== "true" &&
              (b.innerText?.trim() === ${JSON.stringify(label)} || b.getAttribute("aria-label") === ${JSON.stringify(label)}));
          if (!button) return false;
          button.click(); return true;
        })()`), label);
      } catch (error) {
        throw new Error(error.message + "\nWorkbench state:\n" + (await evaluate("document.body.innerText")).slice(-2000), { cause: error });
      }
    },
    async contains(text) {
      await until(() => evaluate(`document.body.innerText.includes(${JSON.stringify(text)})`), text);
    },
  };
}

module.exports = { until, renderer };
