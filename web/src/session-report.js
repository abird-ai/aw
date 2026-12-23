// Extract one complete Markdown update from a public answer. Never infer task
// completion from a tool call, user text, another turn or a streaming fragment.
export function report(answer) {
  if (!answer.includes("## ")) return null;
  const summary = [], tasks = [];
  let fence, section;
  for (const raw of answer.split("\n")) {
    const line = raw.trimEnd();
    if (!line) continue;
    const marker = /^\s*(`{3,}|~{3,})(.*)$/u.exec(line);
    if (fence) {
      if (marker && !marker[2] && marker[1].startsWith(fence)) fence = null;
    } else if (marker) {
      fence = marker[1];
      section = null;
    } else if (/^## Summary$/i.test(line)) {
      summary.length = tasks.length = 0;
      section = "summary";
    } else if (section === "summary") {
      if (/^## To-?do$/i.test(line)) section = "tasks";
      else if (/^[#> \t]/.test(line)) section = null;
      else summary.push(line);
    } else if (section === "tasks") {
      const item = /^[-*+] \[([ xX])\] (.+)$/u.exec(line);
      if (!item || tasks.length >= 128) section = null;
      else tasks.push({ done: item[1] !== " ", label: item[2].trim() });
    }
  }
  if (section !== "tasks" || !summary.length || !tasks.length) return null;
  return { summary: summary.join(" "), tasks, done: tasks.filter(task => task.done).length };
}

export function sessionReport(turns = []) {
  let remaining = 256 * 1024;
  const encoder = new TextEncoder();
  for (let index = turns.length - 1; index >= Math.max(0, turns.length - 64); index--) {
    const turn = turns[index];
    if (turn.outcome !== "completed" || turn.needs_reconciliation || !turn.answer) continue;
    if (turn.answer.length > remaining) break;
    remaining -= encoder.encode(turn.answer).length;
    if (remaining < 0) break;
    const update = report(turn.answer);
    if (update) return { ...update, turn, index };
  }
  return null;
}
