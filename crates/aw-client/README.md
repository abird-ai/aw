# aw-client

Independent pre-1.0 Rust SDK for an explicitly selected AW owner. The Unix socket client implements bounded length-prefixed JSON for the same-user Linux owner; both endpoints verify kernel peer credentials and the current owner instance. The stdio client exposes typed control v2 over the existing durable host's JSONL connection. Calls, observation and semantic operation receipts remain separate.

No HTTP client, model provider, agent loop, filesystem tool, SQLite or UI is a dependency. Local socket metadata is checked; it does not open an aw state database or load client provider configuration.

`Client::connect` opens an explicit socket; `snapshot` reads state; `call` submits typed commands; `start_follow`/`next_event` observe one run. Use another authenticated connection for cancellation while following. An ambiguous call is not automatically retried. Retain the exact `PromptInput` and use lookup-only `PromptStatus` on reconnect. Model credentials remain in the configured owner in this phase; the personal local inference bridge is future work.

On an owner offering `agent-history-inspect`, call
`Command::InspectAgentHistory { agent_ref }` for the exact local Agent's
retained history. It requires current disclosure authority and does not
switch the shared view. Older owners keep `Command::Inspect`.
With `agent-open`, `Command::OpenAgent { agent_ref, expected_revision }`
explicitly changes the shared idle view and returns a `Snapshot`. It uses the
owner's existing startup checks and does not submit or resume a prompt. Use
the current view revision; a stale one is not retried.

Retain the original owner instance and exact `PromptInput`.
`client.lookup_prompt(&original_instance, original_input)` only reads the
receipt. It prefers saved-locator status when supported and refuses
volatile receipts from a different instance.

For live observation of a saved prompt,
`client.observe_prompt(&original_instance, original_input,
|packet| { /* render matching live event */ Ok(()) })` checks the original
receipt, observes only the matching live run on the same instance, then
returns its exact `PromptStatus`. On a cold reopen it performs only
fingerprint lookup. Callback failure detaches; it never cancels, retries,
or submits anything. Use the final linked Turn, not a later snapshot's
last answer.

With `saved-prompt-submit-v2`, call `Command::SubmitSavedPrompt { locator }`
with a v2 locator for the already-selected idle Actor. Use a new request
ID, the current view revision and the bound account/model. Retain that
locator for status or observation; no Session coordinates, retry operation,
or view switch is needed. The command returns the ordinary `Receipt`.

If the private durable owner offers `saved-prompt-status-v2`, use
`client.lookup_saved_prompt(&original_instance, locator)` with
`SavedPromptLocator::V1 { original }` to recover the receipt's canonical
`agent_ref`. Later read that same receipt with
`SavedPromptLocator::V2 { agent_ref, original }`, omitting only `session_id`
and `branch_id` from the original Input. This is lookup only; it works
without a saved view on the same owner Store.
On an owner offering `saved-prompt-follow-v2`, pass the saved locator to
`client.observe_saved_prompt(&original_instance, locator, callback)` for
exact live observation and canonical status. On a different instance it
uses only durable status. Keep the v1 pair for older owners. See the
[locator contract](../../.agents/docs/LOCAL-PROTOCOL.md#migrate-a-saved-prompt-locator-for-lookup).

To handle interrupts between frames, use
`client.start_saved_prompt_follow(&original_instance, locator)`.
`protocol::SavedPromptFollow::Status` is a lookup result, not a stream.
Only `Following(run_id)` enters `next_event` mode. After End, read the
same locator for the authoritative result. On `context_revoked`, discard
derived content instead.

For a private Linux owner with `saved-prompt-resume-v2`, explicitly call
`Command::ResumeSavedPrompt { locator, expected_revision }` with a
verified saved locator and the current idle view revision. Older owners with
`prompt-resume` accept `Command::ResumePrompt { original, expected_revision }`
with the complete original saved plain-text Input. The exclusive Store
must prove acceptance before owner loss
without any dispatch. A fresh immutable admission retains the original
logical receipt and exact Turn anchor; the original rejected admission
is not revived. Only one recovery attempt is supported. Plain
`Prompt`/ `PromptStatus` never wake an interrupted receipt.
After acceptance, observe the same locator and current instance (or use
`observe_prompt` with the original v1 Input on an older owner). See the
[recovery contract](../../.agents/docs/LOCAL-PROTOCOL.md#explicit-recovery-of-an-unstarted-saved-text-input).

Same-Turn steering uses `Command::Steer(ComposerCommand)` on an owner
advertising `prompt-steer`. Inspect a fresh gesture key for the Input plan
revision, confirm the exact `pending.steer` target, then send the original
command using another connection if following a run. Inspect the same
gesture after reply loss; acceptance and delivery are distinct. See the
[ordinary command and steering contract](../../.agents/docs/LOCAL-PROTOCOL.md#ordinary-commands-and-same-turn-steering).
`Pending::steer` is optional for older owners.

The same contract serves `Command::Followup(ComposerCommand)` with
`prompt-followup`: inspect the original queue receipt, and explicitly
resume only its pristine pending Input. `Command::Question(QuestionCommand)`
uses `prompt-question`, the exact original tool call and Turn, and
the existing answer/skip gate. Inspect original keys/call IDs after
reconnect; do not replay a decision on a replacement owner. Neither
capability grants tools or removes inspection requirements.

For private Queue status, check `client.hello().extensions` for the exact
`queue-status` offer. Pass `Command::QueueStatus(protocol::QueueStatusQuery)`
to `client.call`: `op: "queue_status"`, `expected_instance` and
`expected_revision` from the displayed snapshot, `session_id` and `branch_id`
from its saved selection. The idle owner returns the browser Queue status
(`budget`, `retries`, optional `recovery` and `balances`) plus
`admission: {held, revision}`. This is Agent admission, not the view revision
or permission to dispatch. No claim, Queue text, action or view switch.
`budget.reset_at` and retry times are Unix milliseconds. `balances` contains
only authorized `kind: "balance"` rows and any final `kind: "blocked"` row;
`renews_at` there is Unix **microseconds**. Missing rows or null `remaining`
are not evidence of available funds.

For controls, require the separate `queue-control` offer. Use
`Command::QueueControl { target, change }` with the same exact view and a
`QueueChange`. Hold and Resume require the displayed Agent revision and
change only future admission. StopRetry takes the original Turn. For a
lost native follow-up delivery, inspect the original gesture first. Use
`Delivery` with its `request_id`, `key`, current Queue `revision` and:
- `copy`: obtain a proven unstarted draft as literal `text`. A lost reply
  leaves the original intact. Never treat the text as a command.
- `retire_after_copy`: only after the user confirms keeping the copy.
- `reconcile`: close a proven missed settlement; inspect the returned
  `turn` and `completed`. This never regenerates the answer.

These controls never submit a prompt. No implicit browser Queue editing,
replacement gesture or fallback to the current head after a conflict.

The v1 Hello keeps all legacy `capabilities` in place. `extensions` is a
separate optional list with the same bounds (32 names, 128 bytes each).
Older readers ignore it; absence never implies support. Rust `Hello` literals
must supply `extensions: vec![]` if there are no additional offers.

`Command::Approval(ApprovalCommand)` uses `prompt-approval` on the
same private owner. `Pending::approval` optionally identifies the
original call and digest. Inspect the complete proposal before an
explicit approve-once or decline decision. Inspect the same original
reference for recovery; an approved/consumed admission is not evidence
that the tool succeeded. The owner retains its existing grant,
expiry and single-consumption checks.

See [owner contract](../../.agents/docs/LOCAL-OWNER.md) and [protocol](../../.agents/docs/LOCAL-PROTOCOL.md) for the Unix socket v1 surface.

## Attach to a running Linux owner

Start the owner with `aw agent --server-control --server-socket "$SOCKET"` and the Session and tools it will use. A native Rust client can discover its Agent and use the existing typed Jobs methods directly.

```rust,no_run
# #[cfg(target_os = "linux")]
# async fn example(socket: &std::path::Path) -> aw_client::Result<()> {
let mut owner = aw_client::Client::connect(socket).await?;
let origin = owner.control_origin().await?;
let mut client = owner.into_control(&origin).await?;
let description = client.describe().await?;
assert_eq!(description.origin_agent_ref, origin);
# Ok(())
# }
```

Save the original `AgentRef` with a resumable operation. On reconnect, pass that saved ref to `into_control`. The client checks the private socket, peer UID and owner instance before upgrading, and verifies the agreed origin against Control discovery. On the stock owner, `--server-control-writes` selects writes independently of its tool grants. The default is `jobs.ack`. For stdin and cancellation, use `--server-control-writes jobs.send,jobs.cancel` and check `description.capabilities` on the attachment. `jobs_cancel` accepts a listed Process or Graph root when the issuing Agent can cancel it. `jobs_send` accepts text or EOF on a Process or interactive Graph node when the owner also grants `process.input`. Save a key for each write and use `client.operation(&key)` after a lost reply. Observe settlement on the root with `jobs_get` or `watch_job`. [Runnable output copy](../../examples/sdk-client/README.md#copy-a-finite-output-stream)

With `--server-control-writes agents.send`, `client.agent(&origin).send(text, key)` returns the original Input receipt on the running owner. Save the key and origin before submitting. For a bounded submission and outcome read, also select `--server-control-turns` and use `agent.run` with a `RunWait`. The v1 `Snapshot::is_busy()` also recognizes legacy owners that expose only a pending web prompt. Embeddings constructing `Snapshot` with a struct literal now supply `busy: Option<bool>`. For a `local::ControlWrites` literal, supply `agent_send` or use `..Default::default()`. [Stock client example](../../examples/sdk-client/README.md#submit-to-the-running-agent)

Enable `--server-control-turn-history` to list the bound Agent’s admitted Turns. Check `client.supports_turn_timeline()`, then call `client.jobs_list_turns(ListTurnsRequest::new(origin.clone(), 16))`. The returned `AgentTurns` carries canonical refs and an optional continuation. Reconnect to the same live registration and pass the saved continuation in `request.cursor`. Start fresh after an owner restart. The existing typed `jobs_list(ListChildrenRequest)` returns `TurnChildren`. Low-level Control implementations constructing `ResultValue::JobsList` wrap either page with `.into()` and match `JobListPage::Children` or `JobListPage::Turns` when consuming it. [Page through Turn history](../../examples/sdk-client/README.md#page-the-bound-agents-turn-history)

Enable `--server-control-agent` to discover the Agent’s running Turn. Check `client.supports_agent_observation()` and read `client.jobs_get(origin.clone())`. On the Agent snapshot, `agent.active_turn_ref()?` returns the exact readable Turn or `None`. Pin that ref to follow its outcome after the Agent starts other work. [Discover the active Turn](../../examples/sdk-client/README.md#discover-the-active-turn)

For a saved Turn, enable `--server-control --server-control-turns` on the owner and attach to the Agent in its canonical `TurnRef`. Check `client.supports_turn_observation()`, then call `client.jobs_get(turn)`. Reconnect with the same Turn and pass the previous snapshot version as `after` to compare or wait. The returned Turn snapshot includes its recorded harness selection and any retained public answer the caller can read. [Runnable observer](../../examples/sdk-client/README.md#observe-an-exact-turn-on-the-running-owner)

For foreground Turn cancellation, the owner also selects `jobs.cancel` in `--server-control-writes`. Check `client.supports_turn_cancel()` before calling `jobs_cancel` with the saved Turn ref and a fresh operation key. Save that key before sending. After a lost response, use `client.operation(&key)` on the original Agent. An applied receipt records delivery to that Turn. Read its execution status with `jobs_get` to observe the outcome.

For an alarm, enable `--server-control --server-control-register-alarm`, save the operation key and Agent ref, and call `client.alarm(key, AlarmRequest { turn, at, wake: false })`. Use an existing Turn of that Agent and UTC Unix milliseconds. Recover the registration with `client.operation_receipt(&reference)` after reconnecting. The owner independently selects `--server-control-alarms` for Job status. Check `client.supports_alarm_lifecycle()`, read the issued ref with `jobs_get`, and pass its version as `after` on a bounded wait. The original clock settles the alarm across client disconnects.

If the owner also selects `jobs.cancel` in `--server-control-writes`, check `client.supports_alarm_cancel()` before sending a fresh cancellation. Save a separate operation key and call `client.jobs_cancel` with the issued alarm ref. Recover that receipt through `client.operation(&cancel_key)`. The registration key still returns the original alarm. If the clock completed the Job before the cancellation, an unconditional request returns a `rejected` receipt. Observe the actual state with `jobs_get`. [Rust example](../../examples/sdk-client/README.md#resume-an-alarm-by-its-saved-key)

With `--server-control --server-control-register-watch` and the original native `read` grant, call `client.fs_watch(key, WatchFileRequest::new(turn, changes))`. Use a `FileChanges` filter and an existing `TurnRef` belonging to the bound Agent. Save the key before the call. The result contains the source Job, its Event subject and its starting checkpoint. If the connection drops, use `client.operation_receipt(&reference)` on a fresh attachment to the original Agent, with the `reference` created by `client.operation_ref(&key)` before submission. [Runnable registration](../../examples/sdk-client/README.md#drain-a-directory-watch-into-sqlite)

To replay an existing directory watch on the same socket, start the owner with `--server-control-watch-events` alongside `--server-control` and its original file read grant. Recover the registration using its saved operation key and use `events_read` with the exact `stream.subject`. On the first run use `stream.after`. On subsequent runs use the checkpoint committed with the application changes. [SQLite watch consumer](../../examples/sdk-client/README.md#drain-a-directory-watch-into-sqlite)

The SDK negotiates watch Job targets when the local owner offers them. For raw native v1, `Command::control_upgrade()` returns the origin and accepted profile of each Control upgrade. A server accepting a child upgrade must also verify the original operation keys and the authority for the selected method before acknowledging it. With `client.supports_watch_lifecycle()`, pass the registration's Source Job ref to `client.jobs_get` or `client.watch_job`. With `jobs.cancel` selected by the owner, `client.jobs_cancel` accepts the same watch ref. Keep the original registration key for its stream and a separate cancellation key for its receipt. Read the terminal status and drain retained Events under the original read grant. [Watch status and cancellation](../../examples/sdk-client/README.md#observe-and-retire-a-directory-watch)

For future delivery from that watch, the owner also selects `events.subscribe` in `--server-control-writes`. Pass the registration’s exact subject and the bound Agent to `client.events_subscribe` with `enabled: true` and a saved operation key. A fresh key with `enabled: false` withdraws the subscription. Each update has its own recoverable receipt. Use `events_read` from your saved checkpoint to process the files. [Enable, withdraw and recover](../../examples/sdk-client/README.md#deliver-future-changes-to-the-issuing-agent)

## Typed control over existing stdio pipes

`StdioClient` supports `describe`, Agent `list/get/edit/admission/access_list/access_set`, advertised `create`, direct `send`, advertised `jobs_list`, versioned `jobs_get` and keyed `jobs_cancel`, and read-only `operation` lookup. It consumes the existing v1 greeting, requires its `control_v2` capability, and uses the shared `aw-control` contracts re-exported as `aw_client::contracts`. The embedding application supplies trusted pipes; the SDK does not spawn a process or start another owner.

```rust
use aw_client::{
    contracts::{AgentRef, InputSubmission, OperationKey, SendTextRequest},
    StdioClient,
};
use tokio::io::{AsyncRead, AsyncWrite};

async fn submit<R: AsyncRead + Unpin, W: AsyncWrite + Unpin>(
    reader: R,
    writer: W,
    origin: &AgentRef,
    operation_key: OperationKey,
) -> aw_client::Result<InputSubmission> {
    let mut client = StdioClient::attach_to(reader, writer, origin).await?;
    client.send(operation_key, SendTextRequest {
        agent_ref: origin.clone(),
        text: "Review the current task.".into(),
        expected_revision: None,
    }).await
}
```

When `client.supports_finite_list()` is true, call `client.jobs_list(ListChildrenRequest { turn, cursor: None, limit: 32 }).await?` to read direct published finite Jobs under an exact Turn. The page contains canonical Job refs. Pass its `next_cursor` back with the same Turn to continue. An empty page can advance past retired entries. Finish when `next_cursor` is `None`. Pass a returned ref directly to `client.jobs_get(job_ref).await?` for its Process or Graph status. Use the snapshot’s opaque version with `after` and a bounded `wait_ms` to wait for visible progress.

When the host also advertises `jobs.read`, pass a Process Job ref or `graph.node(1)?` from its `FiniteJobView` to `client.jobs_read(ReadStreamRequest { target, view: Stream::Result, offset: 0_u64.into(), limit: 4096 }).await?`. Graph coordinates run from one through `total`. Use `Result` for any node. Shell nodes also expose `Stdout` and `Stderr`. A page contains exact UTF-8 text at an absolute byte offset. A range containing invalid UTF-8 or ending inside a character returns an error. Use `next_offset` when present. At the current retained end, `writer_finished` distinguishes a completed writer from one that can append. Resume an active writer at `offset + text.len()`. Truncation is reported separately in `truncated`, `retained_bytes` and `total_bytes`. Reads leave the output available until its owner releases it.

When `client.supports_binary_read()` is true, `client.jobs_read_binary(request).await?` returns a `BinaryStreamPage` with decoded `bytes: Vec<u8>`. Any raw byte offset is valid within the retained range. An explicit delivery uses `jobs_read_binary_for_ack` on an exact node. Advance by `page.bytes.len()` in either case. A host with a legacy stdio greeting keeps the text API and the connection usable. [Binary output example](../../.agents/docs/SDK.md#read-binary-output)

To acknowledge output, use `client.jobs_read_for_ack(request)` on an exact node when the host also advertises `jobs.ack`. Then use `client.jobs_ack(key, AckNodeRequest { node, boundary })` with `AckBoundary::Through` for processed bytes or `AckBoundary::Finish {}` to discard unread output from this consumer’s enrolled terminal streams. A Process has node 1. Resume a lost read at its original offset and recover a lost ACK through `client.operation(&key)`. [Consumer workflow](../../.agents/docs/SDK.md#acknowledge-output-after-processing-it)

The [finite-copy example](../../examples/sdk-client/README.md#copy-a-finite-output-stream) reaches the original live owner through a direct Linux socket, the stock `aw attach` bridge, or a trusted embedding’s stdio bridge. It copies bounded pages into SQLite, resumes after reconnect, and streams the completed bytes to stdout offline.

For a host advertising `jobs.send`, call `client.jobs_send(key, SendJobRequest::Process { target, input, rev: None }).await?`. Use the Process root or an interactive Graph node with `ProcessInput::Text { text }`, and use a separate key with `ProcessInput::Eof {}` to close stdin. The original writer confirms an `applied` result. If the response is lost, inspect the original key. An `unknown` write may have reached the child in part. [Interactive input workflow](../../.agents/docs/SDK.md#send-text-or-eof-to-a-live-process)

Retain the operation key and exact request when recovering an uncertain result. The client never reconnects or retries automatically. `attach_to` checks the server-bound origin; the embedding application must still authenticate the same host and stable principal. Matching an Agent reference alone does not establish caller authority or Store identity. Drain a spawned process's stderr independently.

For a listed Process or Graph under the bound Agent's own Turn, pass the root to
`jobs_cancel(key, CancelJobRequest { target: job_ref.into(), expected_revision: None })`.
The host needs a persistent Store and the original Agent's finite cancellation grant. An applied receipt
records the owner's acceptance. Use `jobs_get` to observe settlement.

After explicitly reattaching to the same authenticated owner and origin, use
`client.operation(&operation_key).await?` to observe original custody without
resubmitting its request. The result echoes the key. Its `operation` field holds the original typed result when available and `None` when the lookup finds no record. Supported results include finite ACK receipts, source registrations and Event writes. Creation has a published Agent
ref only after Applied. Agent submissions identify their Agent, confirmed Process input identifies its Job or node, and cancellations identify the exact Turn, source or finite Job. Construction, Queue and Control states remain distinct. Unresolved
construction or Control receipts can be inspected without repeating effects.
Authorization checks current origin and any published target visibility.

A missing operation means no retained locator existed at that owner's read
instant. It does not prove that a lost request had no effects, wait for an
in-flight request, or authorize an automatic retry. Corrupt or missing custody
behind an existing locator is an error. A lookup error's effect state describes
the read, not the original mutation. Lookup exposes no input text, journal
content, authority metadata, or hidden storage locator.

Acceptance records work in the original Queue. The current root Agent still needs its original host drive path to run queued work; existing child workers use their original wake and execution path. A pending submission does not imply a started Turn, and an applied cancellation receipt does not imply terminal completion.

### Register an alarm

When the owner advertises `alarm`, call `client.alarm(operation_key, request)`
with an `aw_client::contracts::sources::AlarmRequest`. Supply the issuing Turn,
`at` as a `DecimalU64` Unix timestamp in milliseconds, and `wake` to select
whether firing should wake the Agent. The returned `registration.reference()?`
can be passed directly to `jobs_get` or used as the target for `jobs_cancel`.
To read terminal history, build the `settled` subject with
`EventSubject::from_resource_ref(&registration.job_ref, "settled")` and pass
`EventPattern::parse_absolute(subject.as_str())?` in the `events_read` request.
Start from `ReadAfter::Earliest` or a saved checkpoint to include an alarm
that fired before the first read. Use the original operation
key to recover an uncertain registration.

### Index directory changes

Use `fs_watch` to establish a stream and `events_read` to consume it. This example uses the initial checkpoint from a recursive watch.

```rust
use aw_client::contracts::sources::{FileChangeKind, FileChanges, WatchFileRequest};

let mut changes = FileChanges::new("src", [
    FileChangeKind::Create, FileChangeKind::Modify,
    FileChangeKind::Remove, FileChangeKind::Rename,
]);
changes.recursive = true;
let receipt = client.fs_watch(key, WatchFileRequest::new(turn, changes)).await?;
let stream = receipt.stream.expect("a directory watch returns its stream");
let page = client.events_read(stream.into_read_request()).await?;
```

Register before scanning the initial directory contents. Apply each subsequent page and its next checkpoint atomically. A `rescan_required` occurrence asks the consumer to reconcile its index with the directory. An exact stream read requires the issuing caller and its live, matching filesystem grant. `jobs_get` and `jobs_cancel` use the Job ref from the receipt.

### Create an Agent through its original owner

On the running Linux owner, select `--server-control --server-control-writes agents.create`. Save `client.operation_ref(&create_key)` and call `client.agents().create(&create_key, AgentSpec::new("Reviewer"))` to create a private Agent with no initial task. After reconnecting to the saved parent origin, `client.agents().recover_create(&original)` reads the same publication receipt. Recovery also works with socket writes disabled. [Socket contract](../../.agents/docs/LOCAL-PROTOCOL.md#create-a-private-agent-and-recover-its-receipt)

For a child with an initial Input, also select `--server-control-create-task` and supply `spec.task`. To observe the Turn, enable `--server-control-child-turns`. Once the owner proves admission for that Input, open a fresh `Client`, call `into_control_for_creation(&parent, &create_key)`, then recover the creation and bind its child. On that attachment, `resume_run(&original, wait)` can return a running Turn. Read again to obtain its final status and authorized answer. A settled Turn remains readable after a same-Session reopen with writes disabled.

To prepare and select a revision on that owner, include `harnesses.prepare` in its write list and enable `--server-control-create-harness`. Check `client.supports_create_harness()`. Use a separate preparation key for `client.harnesses().prepare(&prepare_key, definition)` and keep the returned candidate’s revision. The create helper performs one create and one original receipt lookup. It returns the operation ref, receipt and published Agent view.

```rust
let original = client.operation_ref(&create_key);
// Persist original before sending if the workflow needs crash recovery.
let spec = aw_client::AgentSpec::new("Reviewer").harness(candidate.revision().clone());
let creation = client.agents().create(&create_key, spec).await?;
let child = creation.receipt.agent_ref.as_ref();
```

After reconnecting to the same trusted host, caller and origin, use `client.agents().recover_create(&original).await?`. The call returns the original receipt if visible. Only an applied receipt identifies a child to bind. A recovered handle has no captured create view. On Control endpoints offering `agents.get` for the child, the bound Agent’s `get()` returns its current view. If the create response arrives and the subsequent lookup fails or disagrees about the child, `Error::CreateObservation` retains the returned view, operation ref and lookup error.

Enable `--server-control-child-agents` for read-only `jobs.get` on a private child. The attachment verifies the saved creation key against its parent. It can read a taskless child before its first Turn and after a same-Session reopen with writes disabled.

```rust
let mut reader = aw_client::Client::connect(socket).await?
    .into_control_for_child_observation(&parent, &create_key).await?;
let child = reader.observed_child_agent().expect("verified child").clone();
let selected = reader.agent(&child).harness().await?;
```

`harness()` returns the current visible binding or `None` for an unbound child. For the full Agent snapshot and its opaque comparison version, call `reader.jobs_get(child)`. A bounded conditional `jobs.get` compares a saved version on the same target. Observing a Turn and reading its answer use their own selection.

To replace a selected child’s harness between Turns, enable `harnesses.activate` in the owner’s write list. Attach with the saved parent and creation key. Use the binding revision from the child's current Agent snapshot, and save a fresh activation key before the call.

```rust
let mut client = aw_client::Client::connect(socket).await?
    .into_control_for_child_harness(&parent, &create_key).await?;
let child = client.selected_harness_agent().expect("verified child").clone();
let operation = client.operation_ref(&activation_key);
// Persist operation before handing it to the worker.
let receipt = client.agent(&child)
    .use_harness(revision, expected_binding, activation_key).await?;
```

After reply loss, reconnect to the parent and call `operation_receipt(&operation)`. The original worker applies a fresh activation at an eligible boundary. The receipt identifies the child, published revision and new binding revision. Use the separate send and Turn observation attachments for the child's subsequent work.

When the constructor accepted an initial `task`, `creation.receipt.initial_input` carries its original Queue receipt if visible. The same create key can recover the task after reconnecting, including after later Turns have run on the child.

```rust
let creation = client.agents().recover_create(&original).await?;
if let Some(creation) = creation {
    if let Some(mut child) = creation.bind(&mut client)? {
        if let Some(run) = child.resume_run(&original, aw_client::RunWait::default()).await? {
            println!("Initial Input {} is {:?}", run.submission.request_id, run.submission.state);
        }
    }
}
```

An absent initial Input indicates that the lookup supplied no visible Queue receipt. A claimed or accepted Input may carry a provisional Turn number. The common operation receipt exposes the execution ref only after Queue settlement, when `settled_initial_turn()` returns the exact Turn. Its disposition continues to describe publication of the child.

The single-call wire wrapper `client.create(key, spec)` returns the published `AgentView`. Both entry points use the host’s existing execution binding and activation route.

The request can select canonical Agent or settled Turn history through `from`,
an explicit `project_ref`, a title, an initial task, private/inherited/custom
access, and automatic or existing Sandbox selection. Inherited access requires
an Agent source. Without an explicit Project, history selects its source Project;
otherwise the bound origin supplies it. Cross-Project construction still obeys
the original destination and explicit-Sandbox rules. Titles are at most 160
bytes, tasks 64 KiB, and custom access lists 512 grants, within the overall frame
bound. Provider settings, execution sites and credentials are host configuration.

Every create, including one without a task, uses the caller/origin/key namespace
shared with send/cancel. Exact recovery observes the same original construction;
changing semantic arguments under an existing key conflicts.

Publication and activation are separate facts. An activation failure can follow
durable Agent publication and initial-task acceptance. After an uncertain call,
`operation(&key)` returns `OperationView::AgentsCreate(CreateAgentReceipt)`:
Prepared/Rejected/Unknown have an explicit absent target; Applied identifies the
published Agent. Applied does not establish current runtime readiness. Inspect
that receipt before deliberately recovering the exact request under the same
key. The SDK never retries, activates from a read, or generates recovery keys.

### Send a follow-up to a private child

On the running Linux owner, select `--server-control --server-control-writes agents.send --server-control-child-send`. Reconnect to the original parent and select the child's applied creation key. The connection advertises `agents.send` for that child, alongside discovery and original operation lookup. Save a new send key for each follow-up. Its operation ref belongs to the parent that created the child.

```rust
let mut writer = aw_client::Client::connect(&socket).await?
    .into_control_for_child(&parent, &create_key, None).await?;
let child = writer.selected_child_agent().expect("selected child").clone();
let original_send = writer.operation_ref(&send_key);
// Persist original_send before submitting the follow-up.
let accepted = writer.agent(&child).send("Review the revision", send_key.clone()).await?;
```

If the reply was lost, recover the send through `operations.get` under its saved parent origin and send key. To read the follow-up while it runs, open a fresh connection to an owner offering `--server-control-child-turns`. Pass both keys. The owner must prove that the Turn admitted the original Input before granting the selection. The reader can use `resume_run` or `jobs_get` on its `selected_child_turn()`. Use the returned snapshot’s version for conditional `jobs_get` on that same Turn through settlement.

```rust
let mut reader = aw_client::Client::connect(&socket).await?
    .into_control_for_child(&parent, &create_key, Some(&send_key)).await?;
let run = reader.agent(&child)
    .resume_run(&original_send, aw_client::RunWait::default()).await?;
```

After the same Session reopens with writes disabled, receipt recovery and a selected settled-Turn read still work. On an owner offering child send, explicitly replaying the same send key and text recovers the original submission even when the child worker is cold. A fresh send needs the original live worker. The separate create authority can reactivate it by replaying the original creation request and key.

If the follow-up is still pending after a restart, reopen the parent with `--server-control-writes agents.create,agents.send --server-control-child-send` and the original harness selection. Replay the original taskless creation to restore its worker. To run that one accepted Input, select its saved send key and then submit the original request on the recovery connection.

```rust
let mut recovery = aw_client::Client::connect(&socket).await?
    .into_control_for_child_resume(&parent, &create_key, &send_key).await?;
let receipt = recovery.send(send_key.clone(), saved_send_request).await?;
```

`saved_send_request` is the original `SendTextRequest` including the child ref, text and optional revision precondition. Attachment reads the receipts. The explicit send can drive the unedited Input when it is next in queue order. Follow the Turn with the same send key.

### Page a private child's Turn history

Enable `--server-control --server-control-child-history` on the running Linux owner. Select the child with its creation key at the original parent. The greeting identifies the target in `selected_child_history_agent()`. Use the existing `jobs_list_turns` request to page that child's visible Turn refs, newest admission first.

```rust
let mut reader = aw_client::Client::connect(&socket).await?
    .into_control_for_child_history(&parent, &create_key).await?;
let child = reader.selected_child_history_agent().expect("selected child").clone();
let page = reader.jobs_list_turns(aw_client::contracts::ListTurnsRequest::new(child, 16)).await?;
```

For a bound parent or a selected child, `reader.turn_history_pages(request, max_pages)` reads one page on each `next().await?`. Process the returned refs and save the page’s `next_cursor` with those results. A null cursor on a processed page marks completion. A page budget can end while that page still has a continuation.

On reconnect to the same live registrations, pass `page.next_cursor` as the next request’s `cursor`. A cursor fixes the original membership and belongs to that child. A new registration needs a fresh listing. Selecting child history starts no worker. Open a separately authorized Turn reader to inspect a result.

### Cancel one private child Turn

On the running Linux owner, select `--server-control --server-control-writes jobs.cancel --server-control-child-cancel`. Reconnect to the original parent with its saved creation key. For a follow-up Turn, also pass the original send key. For the initial Turn, pass `None`. The owner verifies which Turn admitted that Input.

```rust
let mut writer = aw_client::Client::connect(&socket).await?
    .into_control_for_child_cancel(&parent, &create_key, Some(&send_key)).await?;
let turn = writer.selected_child_cancel_turn().expect("selected child Turn").clone();
let original_cancel = writer.operation_ref(&cancel_key);
// Persist original_cancel before calling jobs_cancel.
let receipt = writer.jobs_cancel(cancel_key, aw_client::contracts::CancelJobRequest {
    target: turn.into(),
    expected_revision: None,
}).await?;
```

After a lost reply, use `operation_receipt(&original_cancel)` on a fresh parent connection. An applied receipt records the cancellation request for that exact Turn. Replaying the same key and arguments recovers the same receipt even if the child has moved on to another Input. To observe execution or read its answer, open a separate child Turn reader under `--server-control-child-turns`.

### Read or deliver Events

Persistent Control hosts advertise `events_read`, `events_subscribe`, and `events_publish` through their corresponding dotted method IDs. Use `ReadAfter::Now` or `ReadAfter::Earliest` to obtain a starting checkpoint immediately. Persist it, then pass `ReadAfter::Checkpoint(next)`. Commit each page’s local effects with its successor. Retrying the previous checkpoint recovers retained, currently authorized markers after a lost response. Subscription changes and custom marker publication take a stable operation key. Each returns an applied receipt and supports keyed recovery through `operation`.

### Discover harness candidates

Use `client.harnesses().prepare(&key, spec).await?` to publish a full or derived definition and retain its immutable revision, digest, scope and original operation ref. `candidate.revision()` selects that revision for a new Agent. `candidate.get(&mut client).await?` reads and verifies the authorized definition against the publication receipt. To recover after a lost response, save `client.operation_ref(&key)` before preparing, then call `client.harnesses().recover_prepare(&original).await?` on the original host, caller and origin. Attached preparation establishes publication. Native installation determines execution readiness.

On a running Linux owner with `--server-control-harness-reads`, use `candidate.get(&mut client)` to inspect the published definition. Use `client.harnesses_diff(DiffHarnessRequest { before, after })` with the two exact revision refs to compare them. The same reads are available after a writes-disabled reopen of the original Session. [Consumer example](../../examples/sdk-client/README.md#select-a-prepared-harness-for-a-private-child)

`harnesses_prepare` accepts a complete `HarnessDefinition`, the original `PrepareHarnessRequest`, or a `DeriveHarnessRequest { from, changes }`. Both creation forms publish one immutable candidate. The compact changes support `append_instruction`, `name`, `limits`, and `repin` for an exact declared component. Keep the original key and the same construction arguments on recovery.

`harnesses_list(ListHarnessesRequest)` lists the caller’s private candidate revisions.
On a stock Linux owner, enable `--server-control-harness-list` and omit
`scope_agent_ref` or supply the bound parent. Standalone hosts can also allow
a visible Agent in the same Project. Use a `limit` of 1–128 and pass the returned
`next_after` as `after` on the same origin. Rows arrive in ascending digest order.
A null cursor ends the scan. Each page reads current metadata. Match the digest
you saved and use `harnesses_get(&revision)` with the independent exact-read
selection to retrieve the definition. `client.agent(&agent_ref).harness()` reads the visible selection.
Use `client.jobs_get(turn_ref)` to inspect the revision recorded at Turn admission.
A selection reports `bound`, `unbound` or `unavailable`.

### Inspect and edit Agent state

`list(ListAgentsRequest)` reads one Project page of at most 256 visible Agents.
Use the returned `next_after` as the next request's `after` cursor. A full page
supplies its last Agent as the continuation; the following page can be empty.
Both the Project and cursor use checked canonical references.

State edits use a required `expected_revision` and reject operation keys:

| SDK method | Request | Result |
|---|---|---|
| `edit` | `EditAgentRequest`: Agent, expected revision, title | Current `AgentView` |
| `admission` | `SetAgentAdmissionRequest`: Agent, expected revision, open/held state | Current `AgentView` |
| `access_list` | Agent ref | Current `AgentAccessView`, requiring Manage |
| `access_set` | `SetAgentAccessRequest`: Agent, expected revision, principal, permissions | Current `AgentView` |

`permissions: None` explicitly revokes a grant. On the wire it is a required
JSON null; omitting the field is malformed. ACL responses contain at most 512
entries and preserve original principal kinds and grant revisions.

```rust
use aw_client::{
    contracts::{AgentRef, AgentView, EditAgentRequest},
    StdioClient,
};
use tokio::io::{AsyncRead, AsyncWrite};

async fn rename<R: AsyncRead + Unpin, W: AsyncWrite + Unpin>(
    client: &mut StdioClient<R, W>,
    agent: &AgentRef,
    title: String,
) -> aw_client::Result<AgentView> {
    let current = client.get(agent).await?;
    client.edit(EditAgentRequest {
        agent_ref: agent.clone(),
        expected_revision: current.revision,
        title,
    }).await
}
```

The original owner checks the revision and current authority when applying the
change. A concurrent edit can therefore cause a conflict. Results are current
state snapshots and can include subsequent changes; they are not immutable
receipts. A lost response leaves the change uncertain. Inspect current state
and deliberately select a fresh revision before another edit; there is no
automatic retry or keyed `operation` lookup for these state changes.
Holding admission does not cancel an already running Turn.

### Submit once and follow the original Turn

`agent.run` submits one `agents.send` and spends a bounded number of reads following that Input. Record the target Agent, the connection’s origin Agent and a stable key before sending. The target may be a child of the origin. The returned `AgentRun` retains both identities as `agent_ref` and `operation_ref.origin_agent_ref`. With a positive read budget, `run` checks that the connection offers receipt lookup and exact Turn observation for the target before submitting. Use `max_reads: 0` when only queue acceptance is needed.

```rust
use aw_client::RunWait;

// client is attached to the expected origin. target and key identify this request.
let operation = client.operation_ref(&key);
// Persist (target, operation) here if the application needs crash recovery.
let run = client.agent(&target).run("Review the change", &key, RunWait::default()).await?;
match run.turn.as_ref().and_then(|job| job.observation.as_ref()) {
    Some(observation) => {
        println!("Turn status {:?}", observation.status);
        if let Some(result) = &observation.result {
            println!("{}", result.answer);
        }
    }
    None => println!("Input {} is {:?}", run.submission.request_id, run.submission.state),
}
```

To continue after a lost response, reconnect to the same trusted host and principal, then call `client.agent(&target).resume_run(&operation, RunWait::default()).await?`. Recovery performs reads only. `Ok(None)` means the lookup returned no visible Input for this run. A successful send followed by a failed read yields `Error::RunObservation` with the last valid submission, its operation ref and the read error.

The default window permits 40 reads and waits 250 ms between repeated receipt lookups. A call may return earlier, and transport time adds to elapsed time. With `max_reads: 0`, `run` returns the submission immediately. Recovery needs at least one read. With `poll_interval_ms: 0`, the client checks the receipt once and can read a confirmed Turn with any remaining credit.

An ordinary run waits for Queue settlement before reading a Turn. A keyed child Turn attachment can read earlier because the owner also checks the original Input’s admission in the Turn journal. When the window ends, inspect `run.submission.state` and `run.turn`. A confirmed Turn’s observation holds its execution status, attachment, retained result and provider uncertainty. `run.admitted_harness` comes from the same authorized Turn snapshot. It is `None` before a Turn read. A read reports the original bound revision, `unbound` or `unavailable`. Code constructing `AgentRun` with a struct literal must supply this field. Work on the owner can continue after the client stops observing.

### Observe execution and its public result

Use `client.jobs_get(turn_ref).await?` to read an exact Turn. A `JobSnapshot::Snapshot` returns a version and a `JobSnapshotValue::Turn` with the original Job lookup and its admission-time harness selection. A missing retained Turn yields `job.observation == None`. The attached owner checks current authority on every call.

The observation keeps three facts separate: the original execution status,
whether its result attached to history, and any unknown provider dispatch.
A retained result includes its public answer and tool-effect reconciliation
flag. A missing result leaves reconciliation unknown; it is not an empty
answer or a promise that effects settled. Paid results remain visible when
history attachment is pending or conflicted, subject to current source
visibility. Provider-private reasoning and context are excluded.

Public answers contain at most 64 KiB of UTF-8 and carry an explicit
`answer_truncated` flag. The complete answer stays with its original owner.
The same method accepts an Agent ref for current Agent state. Use `events_read` to replay retained facts.

For repeated Agent or Turn snapshots, `let mut window = client.watch_job(target, 4, 250)?`
sets a budget of four calls: one initial `jobs.get`, then up to three conditional
`jobs.get` calls with a 250 ms server wait each. Pull with
`window.next().await?`; `None` means the window ended, **not** that the Turn
finished. `Unchanged` spends one call. A stale cursor or error ends the window
without a hidden retry. Drop it between calls to use the same client again;
dropping an in-flight exchange closes that connection but does not cancel work.
