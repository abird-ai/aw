# Local owner protocol — Phase 7


## Submit and observe an exact prompt

A private SQLite owner advertising `saved-prompt-submit-v2` accepts
`{"expected_instance":"…","locator":SAVED_PROMPT_LOCATOR}` on
`aw attach --server-socket PATH --attach-submit`. Use the v2 locator
below with the exact selected Agent, no Session/branch fields, and a
new request ID. The original input still specifies the current idle
view revision and the bound account and model. The owner does not open
the Agent, create a Session, transfer context, or fall back to direct
execution. A retry-operation ID is not accepted here.

The command returns the ordinary receipt. Retain the locator and instance
for [read-only observation](#observe-through-the-saved-locator) after a lost
reply. This is neither a retry nor explicit resume. Equivalent legacy and
canonical submissions share one receipt and fingerprint.

### Submit with a legacy locator

The same-user v1 prompt supports an optional `output_schema` JSON object on
a private durable Actor when the snapshot advertises `structured_answers`.
It uses the browser's original Input, fingerprint, schema validation and
receipt path. Text-only inputs retain their existing identities.
The native hello advertises `prompt-output-schema` in builds with this support;
the actual target must still admit the option.

A machine consumer can obtain a snapshot with
`aw attach --server-socket PATH --attach-snapshot`, then pipe one JSON object
to `aw attach --server-socket PATH --attach-submit`:

```json
{
  "expected_instance": "<snapshot.instance>",
  "input": {
    "request_id": "<new unique key>",
    "expected_revision": 0,
    "prompt": "Return a proposed replacement.",
    "account_id": "<snapshot.identity.account_id>",
    "model": "<snapshot.identity.model>",
    "session_id": "<snapshot.saved.session_id>",
    "branch_id": "<snapshot.saved.branch_id>",
    "output_schema": {
      "type": "object",
      "properties": {"replacement": {"type": "string"}},
      "required": ["replacement"],
      "additionalProperties": false
    }
  }
}
```

Use the actual snapshot revision and identities, not the illustrative values.
Submission returns the original acceptance receipt; it does not follow or
replay a Turn. A replaced owner instance is refused before submission.
Retain the request ID before sending. `--attach-receipt REQUEST_ID` reads the
current authorized receipt, including a validated final answer when available.
Add `--attach-wait` to observe the original accepted run using the native Follow
stream and reread its receipt when observation ends. A missing or still
accepted receipt does not prove non-execution. Detaching the client never
cancels or repeats the owner's work. Native `prompt_status` also checks the
complete original request, including the schema.

For streaming an exact saved prompt, pipe the same retained submission JSON
to `aw attach --server-socket PATH --attach-observe`. The command is
read-only; it emits JSON lines using the existing native `Packet` envelope:
matching live snapshot/delta events, optional End, then on normal completion
one Result whose `value` is the exact `PromptStatus`. Nonmatching active-view snapshots are
not forwarded. The result replaces incomplete live text with the linked
authoritative Turn; a missing or still-accepted result requires inspection.
On a replaced owner instance, only the original input fingerprint is looked
up; an old ephemeral run number is never followed. Context revocation
ends observation and requires discarding derived content. Closing the
subprocess detaches without cancelling or resubmitting the Input.
Rust consumers use `Client::observe_prompt` for the same operation on
older owners, or `Client::observe_saved_prompt` with a retained locator.

### Migrate a saved prompt locator for lookup

A private SQLite owner advertising `saved-prompt-status-v2` accepts the
ordinary read-only command `{"op":"saved_prompt_status","locator":…}`.
Use the current authenticated transport instance (also set it in the
`--attach-command` envelope). Do not replace any fields of the saved Input:

- To migrate an existing saved v1 prompt, send
  `{"version":"v1","original":ORIGINAL_PROMPT_INPUT}`. The owner verifies
  its recorded fingerprint and View on the actual receipt branch before
  returning `agent_ref` and the original receipt and linked Turn.
- For later lookups, retain
  `{"version":"v2","agent_ref":"…","original":ORIGINAL_PROMPT_INPUT}`
  with only `session_id` and `branch_id` omitted from the original Input.
  The owner resolves the saved Agent on its configured Store, not the
  current view. Keep the original key, revision, text, model, account and
  optional schema. A valid sibling Agent is not an alternate locator.

For lookup without streaming, pipe the same retained `--attach-submit`
JSON to `aw attach --server-socket PATH --attach-status`. Supply the
**original** instance in `expected_instance`: after restart only a durable
receipt can be returned. The `input` form prefers saved status when the owner
supports it and can still read exact v1 status on an older owner. The
`locator` form requires `saved-prompt-status-v2`. The command prints one
JSON status and never submits, resumes, follows, or rewrites the receipt.
A missing result is not permission to retry. Keep the v1 pair for legacy
owners.

### Observe through the saved locator

With `saved-prompt-follow-v2`, `--attach-observe` accepts
`{"expected_instance":"…","locator":SAVED_PROMPT_LOCATOR}` in addition to the
original `input` form. Use the instance that admitted the prompt (or
explicitly resumed it). The owner verifies the exact receipt before
streaming and forwards snapshots only while that Agent and run match.
On another instance the client reads saved status without following.
There is no view switch or submission. A terminal receipt is returned
without opening a stream; after live End the client reads status by the
same locator. The final `Packet::Result` carries the canonical status.

Interactive sends and `--attach-send` use the same exact Follow for
accepted prompts on an already saved target when the owner advertises
it. A refusal never falls back to following a run number. Explicit
`/follow`, unsaved prompts and older owners retain run-based Follow.
`/recover` remains lookup-only.

Native clients use `follow_saved_prompt` only on the original instance.
The Result value is `{"following":RUN_ID}` before Event/End packets, or
`{"status":SAVED_PROMPT_STATUS}` for an immediately final read. Use
`saved_prompt_status` after End. This is not an `--attach-command` operation.

### Ordinary commands and same-Turn steering

`aw attach --server-socket PATH --attach-command` reads one bounded
JSON object `{"expected_instance":"...","command":{"op":"..."}}` from
stdin. It uses the existing typed `Client::call` path, checks the selected
instance before any command, and returns one JSON result. No Hello,
Follow, stream upgrade, retry or implicit owner selection through this
adapter.

#### Explicit recovery of an unstarted saved text Input

Review the original interrupted receipt before choosing this effectful
command. Select the current owner instance at the transport boundary and
use its current idle revision separately from the original Input revision.
The idle view must be on the exact original Actor.

- A private Linux owner offering `saved-prompt-resume-v2` accepts
  `{"op":"resume_saved_prompt","expected_revision":CURRENT_REVISION,"locator":SAVED_PROMPT_LOCATOR}`.
  Use the verified v2 Agent locator or the v1 locator above. The owner resolves
  the locator without opening or switching views; it uses the same admission
  as `resume_prompt`.
- With the legacy `prompt-resume` capability, send
  `{"op":"resume_prompt","expected_revision":CURRENT_REVISION,"original":ORIGINAL_PROMPT_INPUT}`
  with the complete original Session/branch pair.

Prompt and status commands remain lookup-only for existing interrupted keys.

The exclusive Store recovery must prove that the original accepted Actor
Input was lost before dispatch and has no native Run or admitted Turn.
The new owner revalidates the private Session, writer and original branch
head/revision/next Turn, payload fingerprint and hash, and the original
provider identity (only a fresh grant revision may differ).
The original rejected admission remains immutable. One new deterministic
`wi_resume_...` admission is appended under the same logical web receipt
and original request fingerprint; the receipt retains its original
`run_id` and revision, and its `input_id` projects the latest admission.
The fresh admission follows the ordinary Actor driver. An accepted or
settled repeat is receipt lookup; a second interrupted admission cannot
be resumed again. Dispatching, cancelled/withdrawn, Prepared-only,
uncertain or legacy unproven cases are not eligible. No implicit new Input,
provider call or model fallback on refusal.

Initial scope: caller-retained plain text on the exact original saved
private Actor, not media, structured output, transferred context,
ephemeral prompts, or recovery of a live required-question continuation.
After explicit acceptance, use the same locator for durable status or
exact observation on the current instance. Do not change the original
revision or request key. Startup never resumes automatically.

For a durable local owner advertising `prompt-steer`, the snapshot's
`pending.steer` names the admitted original request and Turn. Use the
existing `ComposerCommand` contract, with `op: "steer"`:
- Inspect a fresh gesture using `action: "inspect"`, `request_id` and
  a unique `key`; retain its `inputs_revision`.
- On explicit confirmation, send `action: "send"` with those IDs,
  `expected_instance`, `run_id`, `turn_id`, `inputs_revision` and
  `text`. Use another authenticated connection while observing.
- Inspect the same IDs to recover its Add/Send receipts and delivery
  state. After restart use the current transport instance for the
  inspection, not a new Send. Accepted delivery is not yet applied.

Native and browser steering share the original Actor, staged Input,
key namespaces, required-question guard and receipt lookup. A stale
Turn or owner instance refuses Send. No new tool permission, follow-up
queue semantics, or approval bypass follows. The SDK exposes the typed
`Command::Steer(ComposerCommand)` variant.

For `prompt-followup`, use the same ComposerCommand with
`op: "followup"`. Its original gesture receipt projects `queue` and
the saved Session/branch, not a same-Turn delivery state. A pending
Input has no admitted Turn yet. The existing foreground handoff claims
it after the original Turn settles safely. Inspect the original IDs
for its queue state and admitted Turn. For an interrupted handoff, an
explicit `action: "resume"` with the original IDs, current
`expected_instance` and `expected_revision` can claim only the same
pristine pending Input on its selected idle Agent. Inspection alone
never wakes it; reconciliation requirements remain in force.

For `prompt-question`, inspect an original `ask_user` tool call with
`op: "question"`, `action: "inspect"`, `request_id` and `call_id`.
The owner returns the authenticated question, options, dependent step,
status and Input plan revision. Confirm `action: "answer"` with those
IDs, exact original `expected_instance`, `run_id`, `turn_id`,
`inputs_revision` and answer `text` (at most 4096 bytes). Required
waiting questions also accept `action: "skip"` with the same target
and IDs but no revision or answer. Skip ends the dependent Turn; it
is not approval. Inspect the same call after reply loss or restart.
Native and browser decisions share the same question gate and keyed
Input custody. No generic steer can bypass a waiting required question.
For `prompt-approval`, inspect the original `pending.approval` with
`op: "approval"`, `action: "inspect"`, original `request_id`,
`call_id` and `request_sha256`. Review the complete pending proposal,
including working root, exact Bash arguments and sandbox selection, or
the write path, proposed contents and any owner-bound precondition.
For a write, an independently authorized Files read at proposal time
can bind the original bytes to the approval. Inspection returns matching
text and its digest or reports a changed base; it never rebases the
decision. No preview is not evidence of an empty or unchanged file.
Confirm `action: "approve"` or `"decline"` with the same IDs and
exact original `expected_instance`, `run_id` and `turn_id`.
The owner rechecks the original admission, grant, live wait and expiry.
Only the original waiting Actor can consume the approval and dispatch;
`approved` and `consumed` are admission states, not tool success.
Inspect the same reference after reply loss or restart. The route
does not enable approvals or grant tools; the existing private Linux
SQLite owner's `--web-approve-write` / `--web-approve-bash` policy
still selects which original native calls require review.

These capabilities describe routes, not independent tool grants.

### Inspect a saved Agent without selecting it

On a private SQLite owner offering `agent-history-inspect`, send
`{"op":"inspect_agent_history","agent_ref":"…"}`. The owner resolves the
exact local Agent and checks Agent View and backing history disclosure
in one Store snapshot. The result has `inspection_only`, `agent_ref`,
`title` and retained `history`, without backing Session/branch coordinates,
invocation metadata or provider-context messages. The target must have no
active or unreconciled Run. This does not switch views, attach a journal,
or submit work. There is no fallback to the current Agent.

To change the shared foreground view explicitly, a private SQLite owner
offering `agent-open` accepts
`{"op":"open_agent","expected_revision":CURRENT_VIEW_REVISION,"agent_ref":"…"}`.
Use the current instance in the command envelope. This uses the original
local Agent startup checks and idle view revision; it does not create or
resume an Input, transfer context, or substitute configuration. The result
is the usual snapshot. The legacy `open` operation remains available for
older clients.

Older owners retain `sessions` and `inspect` with `session_id` and `branch`.
Neither observation route is an unlimited journal export.


The [VS Code selection consumer](../../examples/vscode/README.md) uses this
path to review an unsaved range and apply one local version-checked edit.

## Finite Jobs over the same-user socket

`aw agent --server-control` offers the `control-v2` capability on its existing Linux owner socket. A client completes the usual v1 Hello, peer UID and owner-instance checks. Native `control_origin` returns the currently bound Agent ref. The Control upgrade accepts that exact `origin` and echoes it in the v1 result. For `attach_control_with`, the SDK prefers `accept: "turn_timeline"` when the native hello offers `control-turn-timeline`, then `accept: "job_targets"` for `control-job-targets`. With neither capability it uses `attach_control`. The timeline profile includes the Job-target profile. Only after that result does the connection switch to ordered Control v2 JSONL with the usual `aw.rpc` greeting. Ordinary v1 connections continue to use length-prefixed frames.

The client can use `aw attach --server-socket PATH --attach-control-origin` to discover the Agent and `--attach-control-stdio ORIGIN` for the bridge.

For a one-shot typed Job consumer, pipe
`{"expected_instance":"...","request":{"v":2,"id":"editor","method":"jobs.get","params":{"ref":"..."}}}`
to `aw attach --server-socket PATH --attach-control-command ORIGIN`.
This adapter accepts the existing bounded Control request, checks the
selected native instance, negotiates the exact origin through the Rust
SDK, and returns its validated method/value result. Its subset is
system.describe, jobs.list (finite children or Agent Turns), jobs.get,
inspection-only jobs.read (text or base64), finite Process/node jobs.send,
jobs.cancel, and operations.get. No delivery credit or ACK, Agent queue
submission, arbitrary stream upgrade or automatic replay.
Use conditional `after`/bounded `wait_ms` for observation, absolute raw
byte offsets for output, and an original operation key for every write.
A stale comparison or denied read does not authorize rebaselining.
A fresh explicit inspection of the original root can succeed even when
the original node stream is no longer authorized. Output access and root
metadata authority remain independent. Recover the saved key at the same
authenticated origin using the current transport instance after restart.

The owner checks that the Control port belongs to its live Store, Unix principal and executing Agent. The client supplies the saved origin on reconnect. `system.describe` reports which methods the socket offers. With `--server-control` alone, the write selection is `jobs.ack`, including credited reads. Set `--server-control-writes` to `none` or a comma-separated subset of `agents.create,agents.send,harnesses.prepare,harnesses.activate,jobs.ack,jobs.send,jobs.cancel,events.subscribe`. Each selected method also needs its native grant.

Clients can list Jobs, observe a Process or Graph root, read retained output and acknowledge delivered bytes. `jobs.cancel` accepts a published Process or Graph root under the issuing Agent’s native cancellation grant. `jobs.send` accepts text or EOF for a Process or interactive Graph node when the owner also grants Process input. A fresh mutation rechecks authority at its original owner. Recover a lost reply through `operations.get` with the saved key. Observe cancellation settlement separately through `jobs.get`. A shared view switch to another Session or branch retires the binding. Reconnects recheck the live owner, authority and exact origin. [Rust SDK and runnable binary copy](../../examples/sdk-client/README.md#copy-a-finite-output-stream)

## Create a private Agent and recover its receipt

Select `agents.create` in `--server-control-writes` on the persistent owner. Save the bound parent origin and a new operation key before calling `agents.create`. The socket accepts an optional title, private access, and the automatic Sandbox. The owner supplies the Project, execution configuration and empty starting history. The child starts idle.

After a lost reply, reconnect to the saved origin and call `operations.get` with the original key. An applied creation receipt identifies the child even if activation subsequently failed. Lookup leaves an idle or stopped child alone. An explicit same-key create with the original parameters reuses the live worker or activates the same published Agent again. Observing or running work on the child requires its own authority. [Rust creation helper](../../crates/aw-client/README.md#create-an-agent-through-its-original-owner)

Replacing the execution binding or shutting down the owner joins its child workers. Reopening the original Session permits receipt recovery under current authority. Embeddings that supply their own Control opt in by binding a persistent Store and a creator that exposes its `ChildWorkerOwner` for retirement.

### Prepare and select a child's first harness

Select `harnesses.prepare` in the persistent owner’s write list to prepare a private candidate at the bound parent. The existing request takes a saved operation key and either a full `definition` or a visible `from` revision with `changes`. Look up the preparation key at the same origin to recover the revision and digest. Activation has its own operation and authority.

To rediscover candidate refs, enable `--server-control-harness-list` on the parent socket. Call `harnesses.list` with a `limit` from 1 to 128. Omit `scope_agent_ref` or supply the bound origin. A page contains that origin, the caller’s private `{revision, digest}` rows in ascending digest order and `next_after`. Pass a non-null `next_after` as the next request’s `after` at the same origin. Each page checks current access and reads current metadata. A candidate published later with a digest at or below the cursor appears on a fresh scan from the beginning.

To review a candidate, enable `--server-control-harness-reads` and attach to the parent. `system.describe` then offers `harnesses.get` with one exact revision and `harnesses.diff` with `before` and `after` revisions. Get returns the normalized definition, digest and publishing Agent. Diff identifies changed fields, setting keys and components. The Store checks the caller’s private ownership and current View of the bound Agent and each candidate’s publishing Agent in the same Project. Both sides of a diff use one Store snapshot. These reads also work with `--server-control-writes none` after reopening the parent Session.

Select `agents.create` and `--server-control-create-harness` to accept `harness_revision` on private creation. The greeting advertises `agents_create_harness` when the bound creator supports exact selection. Use a separate creation key. The Store records the requested revision with the child, and the worker checks its installed components before taking the initial Input. If installation fails after publication, recover the child and any pending initial Input through the creation key. The Turn’s `admitted_harness` records which revision actually ran. [Attached MCP workflow](../../crates/aw-mcp/README.md#prepare-a-harness-for-a-private-child)

### Observe a private child Agent

Enable `--server-control-child-agents` on the persistent parent. Negotiate `attach_child_agent` with the saved parent `origin` and `creation_key` when the native hello offers `control-child-agent`. The upgraded greeting names the exact Agent in `jobs_child_agent`. The connection offers `system.describe`, parent-scoped `operations.get` and `jobs.get` for that child.

Read `jobs.get` with the child ref to obtain its current Agent view, visible activity and `selected_harness`. Pass the snapshot’s opaque `version` as `after` with an optional `wait_ms` of up to 30,000. The Store rechecks the parent publication, child View and field disclosure at each comparison. A same-Session reopen can compare a saved version under the same authority. A version from a sibling returns `stale`. A read works for a taskless child and after a same-Session reopen with writes disabled. The snapshot describes the stored Agent and its queue. A fresh send or activation still requires a live worker. Reading a Turn’s answer uses the separate child Turn attachment. [Stock consumer](../../examples/sdk-client/README.md#observe-a-private-child-agent)

### Activate a revision on a selected child

Enable the `harnesses.activate` write and negotiate `attach_child_harness` with the original parent `origin` and `creation_key`. The greeting’s `harnesses_activate_child` names the one target. The attachment offers discovery, parent-scoped `operations.get` and `harnesses.activate`. Submit `agent_ref`, `revision`, `expected_binding` and `boundary: "next_turn"` under a fresh operation key. A fresh publication needs current Manage, a matching binding revision and the child’s idle worker. That worker installs a compatible revision within its original execution limits before admitting subsequent work.

The original parent and activation key recover the receipt, including after a same-Session reopen with writes disabled. Its binding records the child ref, candidate revision, digest and new binding revision. The separate child Turn reader provides each Turn’s admitted binding. [Rust and MCP example](../../examples/sdk-client/README.md#change-the-same-child-between-turns)

### Recover the first Turn of a private child

Add `--server-control-create-task` alongside the `agents.create` write to accept an optional `task`. The original creator publishes the child and enqueues that initial Input under the same creation key. The parent’s ordinary attachment can poll `operations.get` for the Input receipt after a disconnect. If a manager edits the pending Input, the creation key continues to identify the child. An independent queue wake can drive the edited entry.

Enable `--server-control-child-turns` for a v1 `attach_child_turn` upgrade with the parent origin and creation key. The owner checks the original caller’s publication, current View of the child and Manage for its initial Input. Once the journal admits that Input, the greeting can name its exact running Turn. Until then, poll `operations.get` at the parent. `jobs.get` rechecks the original Input and the Turn’s current disclosure on each read, including comparisons with `after`. Use the same Turn ref through settlement or on a read-only reopen. Older Runs without a retained admission link become selectable when the original Input settles. [Rust example](../../examples/sdk-client/README.md#recover-a-childs-initial-turn)

### Send another Input to a private child

Select `agents.send` in the owner’s write list and enable `--server-control-child-send`. A v1 `attach_child` upgrade takes the saved parent `origin` and `creation_key`. The owner resolves the original caller’s private publication and returns the child as the sole send target. Submit `agents.send` with that child’s ref and a fresh operation key. The existing child worker must be live for fresh acceptance. After a lost reply, look up the send key at the parent with `operations.get`. Same-key replay can also return the accepted receipt after the worker has stopped. If dispatch was interrupted, the receipt can still be pending. An ordinary retry observes that state without waking the worker.

A Linux owner offering `control-child-resume` also accepts the v1 `attach_child_resume` upgrade with the parent `origin`, `creation_key` and original `send_key`. Its greeting selects `agents_send_child` and `agents_resume_input`. Attachment and reads are observational. Calling `agents.send` on this connection with the exact saved request asks the existing worker to claim that Input. On a cold reopen, replay the child's original creation first to restore its worker. The Store checks the original publication and send, current Submit grant, writer epoch, queue order and original payload at claim. A claimed or settled Input returns its receipt. A competing worker operation can return a conflict. After a lost reply, inspect the saved send key at the parent. [Stock Rust and MCP workflow](../../examples/sdk-client/README.md#recover-a-handoff-between-two-children)

To follow the Turn, enable `--server-control-child-turns` and supply both `creation_key` and `send_key` in the upgrade. The Store resolves the send’s unedited Input and proves which journal Run admitted it. The selected `jobs.get` takes that exact Turn ref and checks current authority during execution and after settlement. A later Input on the same child has its own key and Turn. [Follow-up commands](../../examples/sdk-client/README.md#send-a-follow-up-to-the-same-child)

### Cancel the initial or follow-up child Turn

Select `--server-control-child-cancel` and the `jobs.cancel` write on the persistent Linux owner. When the native Hello offers `control-child-cancel`, negotiate `attach_child_cancel` with the parent `origin`, original `creation_key` and, for a follow-up, its original `send_key`. The Control greeting’s `jobs_cancel_child_turn` names the one admitted Turn. This attachment offers `system.describe`, `jobs.cancel` and parent-scoped `operations.get`.

Save a distinct cancellation key. Fresh cancellation requires the journal’s admission record for the original Input. Older Runs without that record retain their existing settled observation. The original Actor checks the exact active Turn, its queued Input and current Control authority before signaling. After reply loss, use the saved key at the parent to recover the receipt. A later Input has its own Turn and remains eligible to run on the same worker. A separately granted child Turn reader can observe how each Turn settled. [MCP Work commands](../../crates/aw-mcp/README.md#cancel-an-admitted-private-child-turn)

## Submit text to the bound foreground Agent

Select `agents.send` in `--server-control-writes`. Supply the exact bound `agent_ref`, text and a saved operation key. Optional `expected_revision` compares the Agent revision. The original Actor queues the Input with the current writer and Submit grant. A busy foreground Session or earlier eligible Input can refuse fresh acceptance with `conflict/not_started`. The request can then be retried with the same key. An accepted receipt stays in original queue custody across disconnects. The owner retries temporary Store or execution-root contention for that Input. If another Input takes priority between acceptance and claim, the accepted Input stays pending. A lost grant, shutdown or uncertain claim can also leave work pending or requiring inspection. Reconnecting or replaying the key reads the receipt without driving another Turn.

Recover the key with `operations.get`. After the Input settles, read its exact Turn with `jobs.get` on an owner that also selects `--server-control-turns`. The shared Session snapshot reports `busy: true` during either kind of foreground work. Only a web prompt has a `pending.run_id` for the browser’s Stop action. If Turn cancellation is enabled, the Actor handles its own cancellation and a web prompt retains its original web receipt. [Rust and MCP workflow](../../examples/sdk-client/README.md#submit-to-the-running-agent)

## MCP submission Tasks on the same-user socket

With MCP serving compiled in, a persistent foreground owner offers `mcp-tasks` in its native Hello when it selects `--server-control-turns` and both `agents.send` and `jobs.cancel` writes. After the normal peer and instance checks, `attach_mcp_tasks` takes the exact `origin`. The owner echoes the bound Agent in a v1 result. The connection then carries bounded MCP JSON-RPC directly to the owner's Tasks server. Each read or write checks the live binding. Changing the execution view retires the connection's authority.

The MCP client selects the Tasks profile and both writes. Submission handles retain the original Queue request ID and custody proof across reconnects. The public receipt lookup remains `operations.get` with the saved key. A Task cancellation must match the claimed Input and the exact Turn at the native Actor before it can signal. [MCP negotiation and commands](../../crates/aw-mcp/README.md#submission-tasks-on-a-running-owner)

## Page the bound Agent's Turn history

Enable `--server-control-turn-history` and negotiate `turn_timeline`. Check the greeting’s `jobs_list_turns` and the `jobs.list` method in discovery. Supply `{"scope":"turns","ref":"<bound Agent>","limit":16}`. A successful page echoes `agent`, `limit` and the submitted cursor in `after` (initially `null`). It returns canonical `turns` in descending original admission order and `next_cursor`, which is `null` at the end. The limit is 1–64.

A first request fixes page membership. Resume by passing the opaque `next_cursor` as `cursor` on the same live registration. The Store rechecks disclosure and the original writer even for an empty page. Replacing the registration or reopening the owner requires a fresh listing. Turn observation and finite child listing have independent capabilities. Check `jobs_list_finite` for the latter on a new owner. Older profiles can still use their original finite request when offered. [Rust and MCP workflow](../../examples/sdk-client/README.md#page-the-bound-agents-turn-history)

### Page a published private child’s Turn history

Select `--server-control-child-history` on the owner. When the native Hello offers `control-child-history`, send `attach_child_history` with the parent `origin` and original `creation_key`. The upgraded greeting names one Agent in `jobs_list_child_turns`. Use `jobs.list` with `scope: "turns"` and that exact child ref. The other methods are `system.describe` and parent-scoped `operations.get`.

Each page uses the original timeline pager with the parent and child registrations. It checks current access to both Agents and the Turn history. A cursor resumes the same set of Turns across client disconnects while the registrations remain live. It cannot be used on a sibling or after registration replacement. Listing never starts a child worker. [MCP Inspect example](../../crates/aw-mcp/README.md#page-a-private-childs-turn-history)

## Discover the active Turn on the bound Agent

Start the Linux owner with `--server-control --server-control-agent`. After the Job-target upgrade, check `jobs_get_agent` in the greeting and `jobs.get` in discovery. Call `jobs.get` with the attachment’s exact Agent ref. A readable active run has a decimal-string `value.agent.active_turn`. Combine it with `value.agent.agent_ref` to get the canonical Turn ref, for example `/d:local/i:alice/p:repo/a:main/t:7`. The field is omitted while idle, before admission, or when the reader lacks access to the active Turn’s source. The optional queue activity has its own disclosure requirements. Its `current_turn` can refer to the next allocation while idle. Use `active_turn` to identify an admitted execution.

Save the Agent snapshot’s `version` and compare with `after` and optional `wait_ms`. A change in disclosure authority can return `stale`. Read again without `after` to obtain the fields currently visible. Loss of Agent View refuses the read. A Turn that starts and settles between two reads can be absent from both snapshots. To follow a particular Turn through settlement, pin its ref and select exact-Turn observation separately. A Session or branch switch retires the original attachment. [Rust and MCP workflow](../../examples/sdk-client/README.md#discover-the-active-turn)

## Observe a Turn on the same-user socket

Enable `--server-control --server-control-turns` to offer conditional `jobs.get` on exact Turn refs of the bound Agent. A client that negotiates the Job-target profile checks `jobs_turn_observation` in the greeting and `jobs.get` in discovery. Pass the canonical Turn ref, then reuse its opaque snapshot `version` as `after` with an optional bounded `wait_ms`. A Session or branch switch retires the original binding and its pending waits.

The Store checks the reader's access to the Agent and the Turn's source. Committing a Session membership change wakes pending comparisons on that Store to recheck disclosure. The snapshot carries the original status, retained public result and `admitted_harness` under current disclosure permissions. A bound selection identifies the revision and binding revision recorded at admission. The Store reports `unbound` when it has no recorded selection and `unavailable` when the selection is inaccessible. For a missing Turn on a readable Agent the raw Jobs snapshot has no observation. Attached MCP Inspect selects an existing readable Turn with `--mcp-turn TURN_REF`. [Rust example](../../examples/sdk-client/README.md#observe-an-exact-turn-on-the-running-owner) · [MCP selection](../../crates/aw-mcp/README.md#observe-a-selected-turn)

### Cancel the exact running Turn

Add `jobs.cancel` to `--server-control-writes` on that owner. The negotiated greeting advertises `jobs_cancel_turn` and discovery offers `jobs.cancel`. Supply the exact Turn ref and a saved operation key. For a web prompt the foreground owner checks its web receipt against the active native run, current Control permission and original writer epoch before signaling that request's cancellation token. For a direct Input the registered Actor checks its own exact Turn and records the cancellation in its native Control custody. Web request sequence numbers and Turn IDs are independent. Optional `expected_revision` compares the Agent revision. A stale revision conflicts before a fresh key is recorded. The preflight can also encounter unresolved custody for an existing key, so a `conflict` can carry `effect_state: unknown`. Inspect the saved key with `operations.get`.

An `applied` receipt acknowledges delivery of the cancellation signal. Read the Turn through `jobs.get` to observe settlement. After a lost response, use `operations.get` on the same origin and key. An interruption after the durable claim can leave an `unknown` receipt. Replaying that key preserves the recorded outcome. A fresh key for a Turn that has already settled cannot interrupt a later Turn. [Runnable Rust and MCP example](../../examples/sdk-client/README.md#cancel-the-exact-foreground-turn)

## Alarms on the same-user socket

Enable `--server-control-register-alarm` alongside `--server-control` to offer `alarm`. The request carries an existing Turn of the attached Agent, a UTC Unix deadline in milliseconds as a decimal string, and a saved operation key. Omit `wake` or set it to false. The original clock registers the Job under the Store writer. Recover its original ref with `operations.get` after a lost reply.

Select `--server-control-alarms` independently to observe alarms. On the negotiated Job-target profile the Control greeting advertises `jobs_alarm_lifecycle` and discovery offers `jobs.get`. Pass the issued Job ref for its current state, then its opaque `version` as `after` with a bounded `wait_ms`. The owner checks the original caller, Agent, access generation, writer epoch and clock before the read and again before releasing the result. The registration receipt remains subject to its own lookup authority.

With `--server-control-alarms --server-control-writes jobs.cancel`, a target-aware attachment can cancel an alarm registered by the bound Agent. Check `jobs_cancel_alarm` in the Control greeting and `jobs.cancel` in discovery. Submit the issued Job ref and a separate saved cancellation key. For compare-and-cancel, pass the decimal `value.job.observation.revision` from the snapshot as `expected_revision`. The clock and cancellation use the same Store transition. If the deadline completes first, an unconditional cancellation returns a `rejected` receipt and the alarm stays `completed`. A stale `expected_revision` conflicts before a fresh key is recorded. Recover the cancellation receipt with `operations.get` and read the terminal state through `jobs.get`. A client that retains View can look up the original receipt after writes are withdrawn. [Rust and MCP workflow](../../examples/sdk-client/README.md#resume-an-alarm-by-its-saved-key)

## Register a directory watch over the same-user socket

`aw agent --server-control --server-control-register-watch` enables the `fs.watch` constructor when the issuing Agent has the native scoped `read` grant. A client supplies its saved operation key, an existing canonical Turn of that Agent, a root-relative directory, an `on` filter and optional `recursive`. `wake` defaults to false and must stay false on this socket. The original driver arms the watch, and the Store commits the source Job and its starting checkpoint under the original writer. Use `operations.get` with the same key after a lost reply. `--server-control-watch-events` independently enables replay and status for existing watches. [Register and drain from Rust](../../examples/sdk-client/README.md#drain-a-directory-watch-into-sqlite)

## Directory watch replay over the same-user socket

With `--server-control --server-control-watch-events`, `system.describe` offers `events.read` when the original file read grant is available. Recover the `fs.watch` registration with `operations.get`. Address its exact `stream.subject` and supply `stream.after` on the first read or the application's last committed checkpoint on reconnect. The owner verifies the registration, caller, Agent, file grant and writer generation before admitting a read and before releasing its result. If the original grant is unavailable, a baseline request is refused and a read from a saved checkpoint returns `authorization_unavailable` without a successor. Replacing the bound Agent wakes pending reads. The Store supplies the original change records, gap indications and checkpoint outcomes. [Runnable consumer](../../examples/sdk-client/README.md#drain-a-directory-watch-into-sqlite)

## Directory watch lifecycle over the same-user socket

With `--server-control-watch-events`, pass the exact Job `ref` from the registration to `jobs.get`. Its `version` is the cursor for a conditional read with `after` and an optional bounded `wait_ms`. To stop the watch, also select `jobs.cancel` in `--server-control-writes`. The original owner checks the native read grant, Agent control authority and registration’s writer epoch when committing the keyed cancellation. Save a separate cancellation key to recover the receipt with `operations.get`. Observe the terminal Job through `jobs.get`. Authorized clients can still replay committed changes through `events.read`.

The Control greeting advertises `jobs_watch_lifecycle` for this scoped watch profile and `jobs_cancel_finite` for finite Process/Graph cancellation. Check the corresponding method in `system.describe` as well. The original `attach_control` upgrade keeps finite-only Job targets, including on newer owners. Legacy clients can still register and replay watches when selected. On a legacy local socket that omits the target hints, an advertised cancellation applies to finite roots. [MCP selection](../../crates/aw-mcp/README.md#observe-and-cancel-a-selected-directory-watch)

## Directory watch delivery over the same-user socket

With `--server-control-watch-events --server-control-writes events.subscribe`, the socket accepts keyed subscription changes for the watch's exact `stream.subject` and the issuing Agent as `recipient_ref`. On a waiting watch, `enabled: true` opens a new subscription at the current Event position. Repeating an accepted key returns its original update. Add `once: true` for one durable input. Withdraw with `enabled: false` under a fresh key. Use `operations.get` with each saved key to recover its original update, including the generation.

The native producer admits an eligible occurrence as a durable Agent EventInput under the original file grant and current Store authority. A temporary delivery failure preserves the published change. The native worker retries pending inputs while the watch is live. The foreground owner leaves inference to a separately authorized driver. Path details and missed history come from `events.read` using the application's last committed checkpoint. [Selected MCP Work connection](../../crates/aw-mcp/README.md#deliver-changes-from-a-selected-watch)

## Phase 8 nonbreaking control-protocol note

The native client protocol remains version1. The existing permitted account list may now include an explicit personal-device Bridge; prompt selection already carries account/model. No client endpoint/key/actor mutation field is added. The device inference protocol is a distinct authenticated bounded connection with its own version/schema, not a raw escape hatch in `Prompt`. Native attach still loads no local provider configuration; `aw device run` is the separate explicit worker. [Device protocol](DEVICE-PROTOCOL.md).


**Protocol version1; source package0.8.0; pre-1.0 and not compiled/transport-tested as Rust in the authoring environment.** This is a Linux same-user filesystem Unix-socket protocol, not the full future remote/team API. [Owner/identity contract](LOCAL-OWNER.md).

## Transport and bootstrap

Frames are `u32` big-endian byte length followed by exactly that many UTF-8 JSON bytes. No newline framing, compression, HTTP, cookies or passed file descriptors. Maximum request1MiB/response32MiB; zero lengths and malformed/truncated data are refused. The caller must use one ordered request channel. Larger authored prompt limits remain128KiB. JSON control fields deny unknown fields; snapshot content is version-matched data.

Before data, the server checks peer UID. The client checks the private socket path, connected UID, inode identity and handshake identity. The first frame must be Hello, ID1, version1 and no expected instance:

```json
{"version":1,"id":1,"expected_instance":null,"command":{"op":"hello"}}
```

The result identifies `protocol`, random `instance`, verified `principal`, `owner_uid`, package version and actual limited capabilities. It contains no provider key, credential environment reference or endpoint. `shared_active_view=true` explicitly says this owner is not a per-client active-session engine. `inference_location` says configured owner, not a delegated caller device.

Every later frame has a strictly increasing positive transport ID and exact current owner instance. A native caller cannot authenticate as another UID by changing the frame. A reconnect starts a new transport-ID sequence and revalidates the peer; it does not replay prior commands.

## Commands

Exact Serde definitions: [protocol.rs](../../crates/aw-client/src/protocol.rs).

| `op` | Fields / meaning |
|---|---|
| `snapshot`, `accounts`, `sessions`, `branches`, `tree`, `usage` | Existing authorized owner projections; no model dispatch. |
| `inspect` | Legacy `session_id`, `branch`; independent read-only stored ancestry. |
| `inspect_agent_history` | Exact `agent_ref`; local retained ancestry without changing the shared view. |
| `prompt` | `request_id`, `expected_revision`, `prompt`, explicit `account_id` and `model`, `session_id?`, `branch_id?`. Normal current account/tool/journal gates. |
| `prompt_status` | `original` exact PromptInput; lookup only, including exact linked final turn where retained. |
| `prompt_receipt` | `request_id` from the original submission. Returns `{"receipt": null}` when absent, or the authorized receipt with its pinned schema digest and any settled structured answer and usage. Advertised as `prompt-receipt`. |
| `cancel` | `run_id`; target must be current active run or be reported already settled. No implicit new run. |
| `reset` | `expected_revision`; new saved session or memory reset under existing rules. |
| `open` | `expected_revision`, `session_id`, `branch`; idle, compatible context and current permissions. |
| `fork` | `expected_revision`, `name`, optional `at_node`; safe completed boundary, no file changes. |
| `checkpoint` | `expected_revision`, `summary`; explicit human context, no automatic model call. |
| `acknowledge` | `expected_revision`, `confirmed_inspected:true`; only after actual inspection. |
| `follow` | `run_id`; switches this connection into bounded observation until End. |

Saved target fields must be present together and match the active persisted branch when submitting. Missing/unauthorized accounts are errors, never silent fallbacks. There is no credential upload, arbitrary path/program, native surface mutation, network proxy, shutdown, auth impersonation or endpoint registration command.

```json
{"version":1,"id":2,"expected_instance":"OWNER_INSTANCE_FROM_HELLO","command":{"op":"snapshot"}}
```

```json
{"version":1,"id":3,"expected_instance":"OWNER_INSTANCE_FROM_HELLO","command":{"op":"prompt","request_id":"user-generated-unique-id","expected_revision":4,"prompt":"Explain this failure.","account_id":"permitted-owner-account","model":"permitted-model","session_id":"s_example","branch_id":"b_example"}}
```

The uppercase and `s_example` values are placeholders, not active IDs. Request IDs are at most64 ASCII letters/digits/underscore/hyphen. A transport ID is not a prompt deduplication ID.

## Responses and observation

Each response repeats `version` and request `id`, with a tagged `packet`:

```json
{"version":1,"id":2,"packet":{"kind":"result","value":{"example":"operation-specific data"}}}
```

Other packets: `error {code,message}`, `event {sequence,event,data}`, `end {reason}`. Error codes reuse the current owner categories (400 malformed,401 expired,403 denied,409 stale/conflict,413 bounded limit,429 capacity,503 unavailable). A readable error string is not permission to retry an uncertain mutation automatically.

Follow first returns a Result acknowledgement. It then sends an initial snapshot, ordered deltas/changed markers or refreshed snapshots, optional keepalive events and finally End. A request for a nonactive run still gets a current snapshot and End; obtain its exact result through PromptStatus, not by guessing the latest turn. The server subscribes before copying the snapshot, discards events at/below that high-water mark, and refreshes after broadcast lag. Once End arrives the connection can accept the next ordinary request.

While following, do not interleave commands on that stream. Use another verified connection for cancellation. The SDK's incremental Reader preserves partial header/body progress across cancelled observation polls. An ordinary request future may have partially written or read data: dropping it poisons that client connection instead of allowing the next call to consume a stale reply. The admitted owner task is unaffected by transport disposal.

## Submission, result recovery and shared views

The existing prompt fingerprint includes exact expected view revision, text, resolved account/model, authenticated actor, saved session and branch. Durable lookup occurs before checking the new active view so a previously admitted exact request can be recovered after reset/switch/restart. Current session read access is still checked before its result is disclosed.

`prompt_status` returns `{found,receipt,completion,turn,durable}`. A durable result comes from the actual native-run/final-node link. A preflight failure may have a settled receipt but no native turn; report unknown/failed preparation rather than success. Memory-only receipts may retain completion metadata after reset without old answer bytes. `found:false` never runs anything and is not proof that another owner/database never executed the request.

Interactive `/recover` retains the original input and owner instance.
It reads the receipt; it never follows an accepted run number, cancels,
or resubmits. A replacement owner can supply only durable evidence for
that request, not a volatile receipt. Use `--attach-observe` with the
retained locator and instance to observe the exact prompt, or `/follow`
to explicitly observe the current view.

Open/reset/fork/checkpoint are shared execution-view operations with expected revision but no separate durable idempotency key in this slice. If their reply is lost, inspect the owner/tree before another explicit mutation. They never invoke inference as a side effect of inspection.

Snapshots retain current owner instance/sequence/revision, turns/pending, accounts/tools, reconciliation and saved selection. The owning principal remains Unix-scoped, not a federated user string. Raw generated text may be sensitive or contain terminal controls: the shipped native CLI escapes rendering; an SDK consumer is responsible for safe presentation. No semantic secret detector is claimed.

## Compatibility and security limits

The client and binary are version-pinned source SDKs, not published/stable wire releases. Unsupported protocol/version/instance/schema fails explicitly. No automatic remote negotiation, CORS, secret export, browser pairing-code reuse for native peers, peer-to-peer authority or cross-machine Unix-ID equivalence is introduced.

The exact Linux `SO_PEERCRED`/filesystem semantics are described in `https://man7.org/linux/man-pages/man7/unix.7.html`. They apply to local connected peers, not an arbitrary remote user behind a forwarder. Tokio's pinned source/API must be compiled and tested on the host; reading documentation is not that verification.

## Bounded reply handling

The client rejects oversized/control-bearing handshake labels and more than32 advertised capabilities. Ordinary application error replies remain usable; unexpected reply kinds/schema poison the connection rather than leaving unread streaming data available for the next command. These checks are authored and covered by Rust test source, not compiled evidence in this environment.

## Phase 10 context commands

The version1 matched-build local-client envelope gains tagged `context` with a bounded JSON `command`, and `context_cancel` with its request ID. The owner deserializes into the same typed context action used by the web/CLI; arbitrary actor/key/endpoint fields are not accepted. This is a source-compatible protocol-family increment, not a claim old matched-build binaries understand new variants.

Attach `--context-action FILE` or `/context-flow JSON` performs the command; generated operations return accepted/status handling through the same shared owner. `/summary-cancel ID` is explicit and distinct from ordinary agent cancellation. Permission, account, source release, target revision and exact receipts are rechecked server-side. Read-only status recovery never repeats paid work. [Implementation guide](CONTEXT-FLOW-IMPLEMENTATION.md).
