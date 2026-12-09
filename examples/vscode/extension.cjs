const vscode = require("vscode");
const path = require("node:path");
const { Owner } = require("./owner.cjs");
const { Handoff, isRequestKey, reviewText } = require("./handoff.cjs");
const { randomUUID } = require("node:crypto");
const { Jobs, jobSnapshot, observeJob, jobText } = require("./jobs.cjs");
const { preparePrompt, Conversation, historyText } = require("./conversation.cjs");
const { runningTarget, prepareComposer, inspectComposer, sendComposer,
  composerStatus, composerSettled, questionInspect, questionDecision,
  approvalTarget, inspectApproval, approvalReview, approvalDecision } = require("./composer.cjs");
const { captureSelection, validateSelections, requireCurrent, prepareReview,
  acceptReceipt, reviewResult, applyReview } = require("./selection.cjs");

function activate(context) {
  let pending, pendingHandoff, lastQuestion, lastApproval, lastJob, lastJobOperation;
  let busy = false, sideBusy = false, jobBusy = false;
  const composer = new Map();
  let collected = [];
  const previews = new Map();
  const output = vscode.window.createOutputChannel("AW Selection");
  const scheme = "aw-selection-review";

  const previewChanged = new vscode.EventEmitter();
  context.subscriptions.push(output, previewChanged,
    vscode.workspace.registerTextDocumentContentProvider(scheme, {
      onDidChange: previewChanged.event,
      provideTextDocumentContent(uri) { return previews.get(uri.toString()) ?? ""; },
    }));

  async function observeProgress(title, action) {
    return vscode.window.withProgress({
      location: vscode.ProgressLocation.Notification, title, cancellable: true,
    }, async (_, token) => {
      const abort = new AbortController();
      const subscription = token.onCancellationRequested(() => abort.abort());
      if (token.isCancellationRequested) abort.abort();
      try { return await action(abort.signal); }
      finally { subscription.dispose(); }
    });
  }

  function settings() {
    if (!vscode.workspace.isTrusted) throw new Error("A trusted workspace is required.");
    const config = vscode.workspace.getConfiguration("awSelection");
    // Only user/machine configuration selects trusted local authorities.
    return name => config.inspect(name)?.globalValue;
  }

  function owner() {
    const get = settings();
    return new Owner(get("executable"), get("socket"));
  }

  function handoff() {
    const get = settings();
    return new Handoff(get("executable"), get("handoffStateDir"), get("handoffApproval"), get("handoffParent"));
  }

  function requireSavedBuffers() {
    if (vscode.workspace.textDocuments.some(doc => doc.isDirty))
      throw new Error("Save or close unsaved text buffers before disk-state handoff. AW does not save them.");
  }

  function reportHandoff(original, result, recovered = false) {
    output.appendLine(`Handoff request ${original.key} · ${result.ref}`);
    pendingHandoff = undefined;
    vscode.window.showInformationMessage(`AW: ${recovered ? "Recovered" : "Created"} original handoff Sandbox ${result.ref} (${result.lifecycle}). Workspace unchanged.`);
  }

  async function reviewHandoff() {
    requireNoPending();
    const client = handoff();
    requireSavedBuffers();
    const key = randomUUID();
    const review = await client.review(key);
    const uri = vscode.Uri.from({ scheme, path: `/${key}/handoff.txt` });
    previews.clear();
    previews.set(uri.toString(), reviewText(client, key, review));
    await vscode.window.showTextDocument(await vscode.workspace.openTextDocument(uri), { preview: false });
    const choice = await vscode.window.showInformationMessage(
      "Review all changes and destination. Create the isolated Sandbox from these exact disk changes?",
      "Create isolated Sandbox", "Discard");
    if (choice !== "Create isolated Sandbox") return;
    settings(); // Recheck trust; keep the originally selected client.
    requireSavedBuffers();
    // Retain the original key before the only effectful CLI call.
    pendingHandoff = { client, key };
    output.appendLine(`Handoff request ${key} · ${client.parent}`);
    reportHandoff(pendingHandoff, await client.confirm(key, review));
  }

  async function recoverHandoff() {
    if (pending) throw new Error("Check or discard the retained original request first.");
    if (!pendingHandoff) {
      const client = handoff();
      const key = await vscode.window.showInputBox({
        prompt: "Original handoff request UUID (same Store, parent and approval)",
        validateInput: value => isRequestKey(value) ? undefined : "Enter the original request UUID.",
      });
      if (!key) return;
      pendingHandoff = { client, key };
    }
    settings(); // Recheck workspace trust before inspection.
    const original = pendingHandoff;
    reportHandoff(original, await original.client.recover(original.key), true);
  }

  async function inspectConversation() {
    if (pending?.kind !== "conversation") throw new Error("No original conversation request is retained.");
    settings(); // Recheck trust without retargeting the original client.
    const original = pending, { conversation, request } = original;
    const uri = vscode.Uri.from({ scheme, path: `/${request.input.request_id}/conversation.txt` });
    const render = () => {
      previews.set(uri.toString(), conversation.text());
      previewChanged.fire(uri);
    };
    let timer;
    const scheduleRender = () => {
      if (timer === undefined) timer = setTimeout(() => { timer = undefined; render(); }, 75);
    };
    conversation.reset();
    previews.clear();
    render();
    await vscode.window.showTextDocument(await vscode.workspace.openTextDocument(uri), { preview: false });
    try {
      const status = await observeProgress("AW: observing original message (Cancel detaches)",
        signal => original.owner.observe(request, { signal, onPacket(packet) {
          conversation.packet(packet);
          scheduleRender();
        }}));
      if (conversation.finish(status)) pending = undefined;
    } catch (error) {
      // Do not retain derived output after an uncertain/revoked observation.
      conversation.reset("Observation interrupted. Check the original request; nothing was resubmitted or cancelled.");
      throw error;
    } finally {
      clearTimeout(timer);
      render();
    }
  }

  async function sendMessage() {
    requireNoPending();
    const client = owner();
    const prompt = await vscode.window.showInputBox({ prompt: "Message to the selected AW Session" });
    if (!prompt?.trim()) return;
    const view = await client.snapshot();
    const request = preparePrompt(view, prompt);
    const { input } = request;
    const consent = await vscode.window.showWarningMessage(
      `Send message to AW Session ${input.session_id}, model ${input.account_id}/${input.model}?`,
      { modal: true, detail: "Owner tools: " + (view.tools?.join(", ") || "none") }, "Send message");
    if (consent !== "Send message") return;
    settings();
    const conversation = new Conversation(request);
    pending = { kind: "conversation", owner: client, request, conversation };
    output.appendLine(`Message request ${input.request_id} · ${input.session_id}/${input.branch_id}`);
    conversation.accept(await client.submit(request));
    await inspectConversation();
  }

  async function showHistory() {
    const client = pending?.owner ?? owner();
    settings();
    const view = await client.snapshot();
    const catalog = await client.command(view.instance, { op: "sessions" });
    if (catalog.source_epoch !== view.instance || !Array.isArray(catalog.sessions))
      throw new Error("The owner history catalog changed.");
    const selected = await vscode.window.showQuickPick(catalog.sessions.map(session => ({
      label: session.title || session.id, description: session.id, session,
    })), { placeHolder: "Select saved AW Session (read only)" });
    if (!selected) return;
    const { session } = selected;
    const choice = await vscode.window.showQuickPick(session.branches.map(branch => ({
      label: branch.name, description: branch.id, branch,
    })), { placeHolder: "Select saved AW branch (read only)" });
    if (!choice) return;
    settings();
    const branch = choice.branch.id;
    const history = await client.command(view.instance, { op: "inspect", session_id: session.id, branch });
    const uri = vscode.Uri.from({ scheme, path: "/history.txt" });
    previews.set(uri.toString(), historyText(history, session.id, branch));
    previewChanged.fire(uri);
    await vscode.window.showTextDocument(await vscode.workspace.openTextDocument(uri), { preview: false });
  }

  async function runningComposer() {
    if (pendingHandoff || pending?.kind === "selection")
      throw new Error("Complete or discard the retained review first.");
    settings();
    const client = pending?.owner ?? owner();
    return { client, view: await client.snapshot() };
  }

  function reportComposer(original, result) {
    original.status = result;
    const { op, key, request_id } = original.target;
    const message = composerStatus(result);
    output.appendLine(`${op} ${key} · ${request_id} · ${message}`);
    vscode.window.showInformationMessage(`AW: ${message} · Original ${op}: ${key}`);
  }

  async function compose(op) {
    const prior = composer.get(op);
    if (prior && !composerSettled(op, prior.status))
      throw new Error("Check or discard the retained original " + op + " first.");
    const { client, view } = await runningComposer();
    const target = prepareComposer(op, view, pending?.request);
    const plan = await client.command(view.instance, inspectComposer(target));
    const followup = op === "followup";
    const text = await vscode.window.showInputBox({
      prompt: followup ? "Queue an Input after the original AW Turn" : "Steer the original running AW Turn",
    });
    if (!text?.trim()) return;
    const command = sendComposer(target, plan, text);
    const accept = followup ? "Queue follow-up" : "Send steer";
    const choice = await vscode.window.showWarningMessage(
      `${followup ? "Queue follow-up after" : "Send steering Input to"} AW Session ${view.saved.session_id}, Turn ${target.turn_id}?`,
      { modal: true }, accept);
    if (choice !== accept) return;
    settings();
    const original = { client, target };
    composer.set(op, original);
    output.appendLine(`${op} request ${target.key} · original message ${target.request_id}`);
    reportComposer(original, await client.command(view.instance, command));
  }

  function originalComposer(op) {
    settings();
    const original = composer.get(op);
    if (!original) throw new Error("No original " + op + " is retained.");
    return original;
  }

  async function checkComposer(op) {
    const original = originalComposer(op);
    const view = await original.client.snapshot();
    reportComposer(original, await original.client.command(view.instance, inspectComposer(original.target)));
  }

  async function resumeFollowup() {
    const original = originalComposer("followup");
    const { client, target } = original;
    const view = await client.snapshot();
    const inspect = inspectComposer(target);
    const result = await client.command(view.instance, inspect);
    reportComposer(original, result);
    if (result.queue?.state !== "pending" || result.queue.revision !== 1 ||
        view.busy || view.pending || view.needs_reconciliation ||
        view.saved?.session_id !== result.session_id || view.saved?.branch_id !== result.branch_id)
      throw new Error("The original follow-up is not pristine and pending on the selected idle Agent.");
    const choice = await vscode.window.showWarningMessage(
      `Resume original follow-up ${target.key} on Session ${result.session_id}?`,
      { modal: true, detail: "Only the already-published Input will be claimed." }, "Resume follow-up");
    if (choice !== "Resume follow-up") return;
    settings();
    reportComposer(original, await client.command(view.instance, {
      ...inspect, action: "resume", expected_instance: view.instance, expected_revision: view.revision,
    }));
  }

  function reportQuestion(original, result) {
    output.appendLine(`Question ${original.target.call_id} · ${original.target.request_id} · ${result.status}`);
    vscode.window.showInformationMessage(`AW: Question ${result.status} · Original call: ${original.target.call_id}`);
  }

  async function answerQuestion() {
    const { client, view } = await runningComposer();
    const target = runningTarget(view, pending?.request);
    const calls = (view.pending.tool_records ?? []).map(record => record.call)
      .filter(call => call?.name === "ask_user");
    if (!calls.length) throw new Error("No original question is available.");
    const call = calls.length === 1 ? calls[0] : (await vscode.window.showQuickPick(
      calls.map(call => ({ label: call.arguments?.question ?? call.id, description: call.id, call })),
      { placeHolder: "Select original question" }))?.call;
    if (!call) return;
    target.call_id = call.id;
    const plan = await client.command(view.instance, questionInspect(target));
    const question = plan.question;
    if (!["waiting", "pending", "staged"].includes(plan.status) || !question)
      throw new Error("The original question is " + plan.status + ". Check it again if it is still opening.");
    const choices = (question.options ?? []).map(text => ({ label: text, action: "answer", text }));
    choices.push({ label: "Enter another answer…", action: "answer" });
    if (plan.status === "waiting" && question.wait_for)
      choices.push({ label: "Skip and end Turn", action: "skip" });
    const choice = await vscode.window.showQuickPick(choices, {
      title: question.question, placeHolder: question.wait_for ? "Waiting before: " + question.wait_for : "Choose an answer",
    });
    if (!choice) return;
    const text = choice.action === "answer" && choice.text === undefined ?
      await vscode.window.showInputBox({ prompt: question.question }) : choice.text;
    if (choice.action === "answer" && !text?.trim()) return;
    const command = questionDecision(target, plan, choice.action, text);
    const accept = choice.action === "skip" ? "Skip and end Turn" : "Send answer";
    const consent = await vscode.window.showWarningMessage(
      `${accept} for original Turn ${target.turn_id}, question ${target.call_id}?`,
      { modal: true, detail: question.question + (choice.action === "answer" ? "\nAnswer: " + text : "\nThis ends the dependent Turn.") },
      accept);
    if (consent !== accept) return;
    settings();
    lastQuestion = { client, target };
    output.appendLine(`Question ${target.call_id} · original message ${target.request_id}`);
    reportQuestion(lastQuestion, await client.command(view.instance, command));
  }

  async function checkQuestion() {
    settings();
    if (!lastQuestion) throw new Error("No original question is retained.");
    const { client, target } = lastQuestion;
    const view = await client.snapshot();
    reportQuestion(lastQuestion, await client.command(view.instance, questionInspect(target)));
  }

  function reportApproval(original, result) {
    if (result?.call_id !== original.target.call_id || result.request_sha256 !== original.target.request_sha256)
      throw new Error("The approval receipt differs from the original reference.");
    output.appendLine(`Approval ${original.target.call_id} · ${original.target.request_id} · ${result.status}`);
    vscode.window.showInformationMessage(`AW: Approval ${result.status} · Original call: ${result.call_id}`);
  }

  async function reviewApproval() {
    const { client, view } = await runningComposer();
    const target = approvalTarget(view, pending?.request);
    const proposal = await client.command(view.instance, inspectApproval(target));
    const text = approvalReview(target, proposal);
    const uri = vscode.Uri.from({ scheme, path: `/${target.request_id}/approval-${target.request_sha256}.json` });
    previews.set(uri.toString(), text);
    await vscode.window.showTextDocument(await vscode.workspace.openTextDocument(uri), { preview: false });
    const description = proposal.tool === "write" ? "write to disk" :
      (proposal.sandboxed ? "sandboxed Bash command" : "trusted Bash command (not sandboxed)");
    lastApproval = { client, target, description, uri, reviewed: true };
    vscode.window.showInformationMessage("AW: Review the complete proposal, then run AW: Decide Reviewed Approval.");
  }

  async function decideApproval() {
    settings();
    const original = lastApproval;
    if (!original?.reviewed)
      throw new Error("Review the original tool proposal before deciding.");
    const { client, target, description, uri } = original;
    if (vscode.window.activeTextEditor?.document.uri.toString() !== uri.toString())
      throw new Error("Open the original reviewed proposal before deciding.");
    const choice = await vscode.window.showWarningMessage(
      `Decide the reviewed ${description} for Turn ${target.turn_id}, call ${target.call_id}?`,
      { modal: true, detail: "Only this original proposal. Digest: " + target.request_sha256 },
      "Approve once", "Decline");
    if (choice !== "Approve once" && choice !== "Decline") return;
    settings();
    original.reviewed = false; // A lost reply is inspected, never retried here.
    output.appendLine(`Approval ${target.call_id} · original message ${target.request_id} · digest ${target.request_sha256}`);
    reportApproval(original, await client.command(target.expected_instance,
      approvalDecision(target, choice === "Approve once" ? "approve" : "decline")));
  }

  async function checkApproval() {
    settings();
    if (!lastApproval) throw new Error("No original tool approval is retained.");
    const { client, target } = lastApproval;
    const view = await client.snapshot();
    const result = await client.command(view.instance, inspectApproval(target));
    reportApproval(lastApproval, result);
    const uri = vscode.Uri.from({ scheme, path: `/${target.request_id}/approval-receipt-${target.request_sha256}.json` });
    previews.set(uri.toString(), JSON.stringify(result, null, 2) + "\n");
    previewChanged.fire(uri);
    await vscode.window.showTextDocument(await vscode.workspace.openTextDocument(uri), { preview: false });
  }

  async function selectJobPage(jobs, ref, scope, items, placeholder) {
    let cursor;
    do {
      const page = await jobs.list(ref, scope, cursor);
      const choices = items(page).map(value => ({ label: value, value }));
      if (page.next_cursor != null) choices.push({ label: "Next page…", next: true });
      const choice = await vscode.window.showQuickPick(choices, { placeHolder: placeholder });
      if (!choice || !choice.next) return choice?.value;
      cursor = page.next_cursor;
    } while (true);
  }

  async function watchSelectedJob(jobs, ref, initial, stream) {
    jobSnapshot(initial, ref);
    const selected = { jobs, ref, stream, snapshot: initial };
    lastJob = selected;
    const uri = vscode.Uri.from({ scheme, path: `/job/${randomUUID()}.txt` });
    const render = value => {
      selected.snapshot = value.snapshot;
      previews.set(uri.toString(), jobText(ref, value));
      previewChanged.fire(uri);
    };
    render({ snapshot: initial, stream, offset: "0", text: "", note: "Observing original Job…" });
    await vscode.window.showTextDocument(await vscode.workspace.openTextDocument(uri), { preview: false });
    try {
      await observeProgress("AW: observing original Job (Cancel detaches)",
        signal => observeJob(jobs, ref, initial, stream, signal, render));
    } catch (error) {
      // A revoked or uncertain observation must not keep derived output.
      previews.set(uri.toString(), "Original Job observation interrupted. Reopen the original Job to inspect; nothing was resubmitted or cancelled.");
      previewChanged.fire(uri);
      throw error;
    }
  }

  async function browseJobs() {
    settings();
    const jobs = await Jobs.current(pending?.owner ?? owner());
    const turn = await selectJobPage(jobs, jobs.origin, "turns", page => page.turns, "Select admitted AW Turn");
    if (!turn) return;
    const choice = await vscode.window.showQuickPick(["Observe Turn", "Browse finite Jobs"], { placeHolder: turn });
    if (!choice) return;
    if (choice === "Observe Turn") {
      await watchSelectedJob(jobs, turn, await jobs.get(turn));
      return;
    }
    const ref = await selectJobPage(jobs, turn, "children", page => page.children, "Select original Process or Graph");
    if (!ref) return;
    const initial = await jobs.get(ref);
    const job = jobSnapshot(initial, ref);
    const view = await vscode.window.showQuickPick(["State only", "stdout", "stderr", "result"], { placeHolder: "Stream for " + ref });
    if (!view) return;
    let stream;
    if (view !== "State only") {
      let target = ref;
      if (job.kind === "graph") {
        const coordinate = await vscode.window.showInputBox({
          prompt: "Graph node coordinate (1–" + job.total + ")", placeHolder: "Graph node coordinate",
          validateInput: value => /^[1-9][0-9]*$/.test(value) && Number(value) <= job.total ? undefined : "Choose a node within this Graph.",
        });
        if (!coordinate) return;
        target += "/n:" + coordinate;
      }
      stream = { ref: target, view };
    }
    await watchSelectedJob(jobs, ref, initial, stream);
  }

  async function observeFollowupTurn() {
    const original = originalComposer("followup");
    const view = await original.client.snapshot();
    const receipt = await original.client.command(view.instance, inspectComposer(original.target));
    reportComposer(original, receipt);
    if (!receipt.send?.agent_ref || !Number.isSafeInteger(receipt.queue?.turn_id) ||
        receipt.queue.turn_id <= 0 || !["accepted", "settled"].includes(receipt.queue.state))
      throw new Error("The original follow-up has no admitted Turn yet.");
    const jobs = new Jobs(original.client, view.instance, receipt.send.agent_ref);
    const ref = jobs.origin + "/t:" + receipt.queue.turn_id;
    await watchSelectedJob(jobs, ref, await jobs.get(ref));
  }

  function requireJob() {
    settings();
    if (!lastJob) throw new Error("Select the original Job first.");
    return lastJob;
  }

  async function inspectSelectedJob() {
    const original = requireJob();
    const view = await original.jobs.owner.snapshot();
    // A deliberate fresh root read, including after an interrupted watch.
    // Keep the original canonical origin and ref, never a newly active Job.
    const jobs = new Jobs(original.jobs.owner, view.instance, original.jobs.origin);
    await watchSelectedJob(jobs, original.ref, await jobs.get(original.ref));
  }

  function reportJobOperation(original, value) {
    let receipt = value;
    if (Object.hasOwn(value, "operation")) {
      if (value.operation_key !== original.key ||
          (value.operation && value.operation.method !== original.method))
        throw new Error("The operation receipt differs from the original request.");
      receipt = value.operation?.value;
    }
    if (receipt && original.method === "jobs.cancel" && receipt.ref !== original.ref ||
        receipt?.value?.target && receipt.value.target !== original.ref)
      throw new Error("The operation receipt differs from the original target.");
    original.result = receipt;
    output.appendLine(`Job operation ${original.key} · ${original.jobs.origin} · ${original.method}`);
    const uri = vscode.Uri.from({ scheme, path: `/job-operation/${original.key}.json` });
    previews.set(uri.toString(), JSON.stringify({ original: original.ref, ...value }, null, 2) + "\n");
    previewChanged.fire(uri);
    return vscode.workspace.openTextDocument(uri).then(document =>
      vscode.window.showTextDocument(document, { preview: false }));
  }

  async function jobMutation(method) {
    if (lastJobOperation && !["applied", "rejected", "inspected", "failed", "cancelled"].includes(
      lastJobOperation.result?.state ?? lastJobOperation.result?.disposition))
      throw new Error("Check or explicitly discard the retained original Job operation first.");
    const selected = requireJob();
    const { jobs, ref } = selected;
    const current = await jobs.get(ref);
    const job = jobSnapshot(current, ref);
    let target = ref, params = { ref };
    if (method === "jobs.send") {
      if (current.value.kind !== "finite" || job.settled)
        throw new Error("Select a running interactive Process or Graph node.");
      if (job.kind === "graph") {
        if (!selected.stream?.ref.includes("/n:"))
          throw new Error("Select the exact Graph node through its output view first.");
        target = selected.stream.ref;
      }
      const choice = await vscode.window.showQuickPick(["Send text", "Close stdin (EOF)"], { placeHolder: "Input for " + target });
      if (!choice) return;
      let input = { kind: "eof" };
      if (choice === "Send text") {
        const text = await vscode.window.showInputBox({ prompt: "Text for the original Process stdin (no newline added)", placeHolder: "Process stdin" });
        if (!text) return;
        input = { kind: "text", text };
      }
      params = { mode: "process", ref: target, input };
    } else if (job.settled || current.value.kind === "turn" && job.observation?.status !== "running") {
      throw new Error("The selected Job is already settled or unavailable.");
    }
    const label = method === "jobs.send" ? "Send input" : "Request cancellation";
    const consent = await vscode.window.showWarningMessage(
      `${label} on exact Job ${target}?`, { modal: true, detail: "This does not start another Job or undo prior effects." }, label);
    if (consent !== label) return;
    settings();
    const key = randomUUID();
    const original = { jobs, ref: target, method, key };
    lastJobOperation = original;
    output.appendLine(`Original Job operation ${key} · ${jobs.origin} · ${target}`);
    await reportJobOperation(original, await jobs.call(method, params, { key }));
  }

  async function checkJobOperation() {
    settings();
    if (!lastJobOperation) throw new Error("No original Job operation is retained.");
    const original = lastJobOperation;
    await reportJobOperation(original, await original.jobs.recover(original.key));
  }

  async function inspect() {
    if (pending?.kind !== "selection") throw new Error("No selection request is retained in this editor.");
    const original = pending;
    const receipt = (await observeProgress("AW: observing original selection request (Cancel detaches)",
      signal => original.owner.receipt(original.request.input.request_id, { wait: true, signal }))).receipt;
    const result = reviewResult(original.request, original.run, receipt, original.captures);
    if (!result) {
      vscode.window.showInformationMessage("No settled result yet. Check the original request; nothing was resubmitted.");
      return;
    }
    const { changes, explanation } = result;
    const { request } = original;
    previews.clear();
    for (let i = 0; i < changes.length; i++) {
      const { capture, text } = changes[i];
      const name = path.basename(capture.path);
      const uri = side => vscode.Uri.from({ scheme, path: `/${request.input.request_id}/${i}/${side}/${name}` });
      const before = uri("before"), after = uri("after");
      previews.set(before.toString(), capture.text);
      previews.set(after.toString(), text);
      await vscode.commands.executeCommand("vscode.diff", before, after, `AW: ${capture.path} (selection review)`);
      const last = i + 1 === changes.length;
      const accept = last ? (changes.length === 1 ? "Apply to buffer" : "Apply to buffers") : "Review next";
      const choice = await vscode.window.showInformationMessage(
        `Review ${i + 1}/${changes.length}: ${capture.path}. ${explanation.slice(0, 600)}`, accept, "Discard");
      if (choice !== accept) {
        pending = undefined;
        return;
      }
    }
    await applyReview(result, changes => {
      const edit = new vscode.WorkspaceEdit();
      for (const { capture, text } of changes) edit.replace(capture.document.uri, capture.range, text);
      return vscode.workspace.applyEdit(edit);
    });
    // No explicit save; editor autosave policy remains independent.
    pending = undefined;
  }

  function command(name, action, side = false) {
    context.subscriptions.push(vscode.commands.registerCommand(name, async () => {
      if (side === "job" ? jobBusy || sideBusy : sideBusy || (!side && busy)) return;
      if (side === "job") jobBusy = true;
      else if (side) sideBusy = true;
      else busy = true;
      try { await action(); }
      catch (error) {
        const key = pending?.request.input.request_id ?? pendingHandoff?.key;
        vscode.window.showErrorMessage(`AW: ${error.message}${key ? " · Original request: " + key : ""}`);
      } finally {
        if (side === "job") jobBusy = false;
        else if (side) sideBusy = false;
        else busy = false;
      }
    }));
  }

  function currentSelection() {
    const editor = vscode.window.activeTextEditor;
    const folder = editor && vscode.workspace.getWorkspaceFolder(editor.document.uri);
    if (!folder || editor.document.uri.scheme !== "file")
      throw new Error("Select text in a local workspace file.");
    const relative = path.relative(folder.uri.fsPath, editor.document.uri.fsPath);
    return { ...captureSelection(editor, relative), folder: folder.uri.toString() };
  }

  function requireNoPending() {
    if (pending || pendingHandoff) throw new Error("Check or discard the retained original request first.");
  }

  async function submit(captures) {
    requireNoPending();
    validateSelections(captures);
    requireCurrent(captures);
    const client = owner();
    const instruction = await vscode.window.showInputBox({ prompt: "What should change in the selection?" });
    if (!instruction?.trim()) return;
    const request = prepareReview(await client.snapshot(), captures, instruction);
    const consent = await vscode.window.showWarningMessage(
      `Send selected unsaved text and relative paths from ${captures.length} file(s) to AW Session ${request.input.session_id}, model ${request.input.account_id}/${request.input.model}?`,
      { modal: true, detail: captures.map(c => c.path).join("\n") }, "Send selection");
    if (!consent) return;
    requireCurrent(captures);
    pending = { kind: "selection", owner: client, captures, request };
    if (captures === collected) collected = [];
    output.appendLine(`Selection request ${request.input.request_id} · ${request.input.session_id}/${request.input.branch_id}`);
    pending.run = acceptReceipt(request, await client.submit(request));
    await inspect();
  }

  command("awSelection.review", () => submit([currentSelection()]));
  command("awSelection.collect", async () => {
    requireNoPending();
    const next = [...collected, currentSelection()];
    validateSelections(next);
    requireCurrent(next);
    collected = next;
    vscode.window.showInformationMessage(`AW: ${collected.length} selected file(s) collected. Review collected selections to submit them together.`);
  });
  command("awSelection.reviewCollected", () => submit(collected));
  command("awSelection.recover", inspect);
  command("awSelection.sendMessage", sendMessage);
  command("awSelection.recoverConversation", inspectConversation);
  command("awSelection.history", showHistory, true);
  command("awSelection.steer", () => compose("steer"), true);
  command("awSelection.checkSteer", () => checkComposer("steer"), true);
  command("awSelection.followup", () => compose("followup"), true);
  command("awSelection.checkFollowup", () => checkComposer("followup"), true);
  command("awSelection.resumeFollowup", resumeFollowup, true);
  command("awSelection.answerQuestion", answerQuestion, true);
  command("awSelection.checkQuestion", checkQuestion, true);
  command("awSelection.reviewApproval", reviewApproval, true);
  command("awSelection.decideApproval", decideApproval, true);
  command("awSelection.checkApproval", checkApproval, true);
  command("awSelection.browseJobs", browseJobs, "job");
  command("awSelection.inspectJob", inspectSelectedJob, "job");
  command("awSelection.observeFollowupTurn", observeFollowupTurn, "job");
  command("awSelection.cancelJob", () => jobMutation("jobs.cancel"), true);
  command("awSelection.sendJobInput", () => jobMutation("jobs.send"), true);
  command("awSelection.checkJobOperation", checkJobOperation, true);
  command("awSelection.reviewHandoff", reviewHandoff);
  command("awSelection.recoverHandoff", recoverHandoff);
  command("awSelection.discard", async () => {
    if (jobBusy) throw new Error("Detach the Job observation before discarding its local state.");
    if (!pending && !pendingHandoff && !composer.size && !lastQuestion && !lastApproval && !lastJob && !lastJobOperation && !collected.length) return;
    const choice = await vscode.window.showWarningMessage(
      "Discard local review and retained request key? This does not cancel or undo the owner’s work.",
      { modal: true }, "Discard");
    if (choice) { pending = undefined; pendingHandoff = undefined; composer.clear(); lastQuestion = undefined; lastApproval = undefined; lastJob = undefined; lastJobOperation = undefined; collected = []; }
  });
}

module.exports = { activate };
