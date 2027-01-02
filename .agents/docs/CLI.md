# CLI

## Canonical options

Use canonical options only. For example: aw --state-memory-only --provider-profile llama --model-id MODEL --provider-base-url URL --tools-mode off --output-format jsonl --output-print "Hello". The old --profile, --model, --base-url, --no-state, --print, --output, --tools, --tool-root and other deprecated long spellings are intentionally NOT recognized. No migration helper or compatibility switch is provided.

The same typed Clap Arg IDs, short flags, value parsers, environment names, static defaults, source-bound tool permissions and durable Session checks remain authoritative. Offline aw cli schema now reports schema v2 with supported canonical flags only (no before, old_aliases or deprecated_aliases). The compiled feature cut determines which command paths and options are available through --help. For independent RPC clients, use aw rpc --agent-stdio with canonical provider/state options.

This is a breaking source change; release/version decisions and unfinished qualification are tracked in [release readiness](../plans/release-readiness/TODO.md). Historical implementation is accepted at the [recorded Git checkpoint](../archive/2026-q4/plans/phases-0-68-source-checkpoint-2026-10-18.md).


## Session execution

`aw agent` (alias `aw serve`), `aw web` and `aw team serve` accept
`--session-execution` at launch. The owner keeps the listener, credentials and Store.

- `process` (default): start a private worker per Session on first use.
  Reuse it across successful Turns. Isolates crashes, not OS permissions.
- `in-process`: run directly, as ordinary CLI, RPC and SDK calls still do.
- `sandboxed-process`: require the Linux Compute profile. No fallback.

For example, use `aw agent --session-execution in-process` to opt out. Check
[worker support](../plans/shared-agent-apis/EXECUTION.md#current-support)
before installing extra Tools. Unsupported offers and exhausted worker
capacity reject the Turn before inference.
After worker loss, inspect the original receipt and effects. The listener can
stay up even though the affected Session needs reactivation. Do not replay
an interrupted request just because the worker stopped.

Use `--subagent-execution` separately for permitted native CLI children.
The server switch does not grant delegation.

### Resource limits

For a whole-instance ceiling, configure the service manager alone. To limit
**each Session tree** on Linux, first provide a [delegated service](../plans/shared-agent-apis/RESOURCES.md#linux-host).
For example, inside that service:

```sh
aw web --session-resources 'memory-max=1GiB,cpu-quota=150%,tasks-max=64'
aw serve --resource-profile 'standard=memory-high=768MiB,memory-max=1GiB,swap-max=0' \
  --session-resources standard
```

- Also supported on `aw team serve`: a fresh allowance per participant.
  Omit the flag for ordinary execution. An unavailable backend or
  `in-process` placement is an error, not an unconstrained fallback.
- For native CLI children, add `--subagent-resources 'cpu-quota=50%,tasks-max=32'`
  to `--subagent-enabled --subagent-execution process`. Every offered
  placement must be a process. Nested children remain under their ancestors.
- Percentages are relative to one CPU. [All controls and units](../plans/shared-agent-apis/RESOURCES.md#policy-reference)
  include per-device I/O, not disk capacity. A budget is not a sandbox.
  Keep separate headroom for owner-side work and recovery.

## Native Agent references

In a durable Session, native Jobs and model history-source requests accept `^` for the current Agent’s visible parent. Forking history does not create a parent relation. A direct parent can queue work or request close on its delegated child, not on a sibling history fork in the child’s Session. Attached RPC clients use canonical refs instead.

For native model Tools, `jobs_send` accepts ordinary Agent text or interactive Process-root stdin/EOF. Do not supply `mode` or target a Turn, Graph or Node. Attached Control's typed request selectors are separate. See [SDK migration](SDK.md#migrating-older-model-tools).

An admission hold pauses future Turns; it does not freeze pending queue text. Closing the recipient Agent does: even a pending item at its current revision cannot receive replacement text after close begins. If explicit deletion reports a vault error, inspect the Queue receipt before taking further action: `Deleted` can already be committed even though its encrypted file remains.

A [shared Agent change](SDK.md#observe-agent-changes) can report admission or lifecycle changes. Reread the Agent: `closing` means the request took effect, not that all work has stopped. Only `closed` is terminal.

A host steer or interrupt targets one exact running Turn. If that Turn ends before acceptance, the update does not carry over to the next Turn. An `Unknown` receipt still needs inspection after the Turn ends; do not resend the update.

A SQLite-only restore can show a staged Input without its text. Restore the matching SecretStore key and encrypted items before adding or sending Inputs; resubmitting the draft does not recover it.

A stdio `agent_inputs_send` error can mean the remaining drafts could not be read **after** publication. Inspect the original Input and use the [same request and origin](SDK.md#staged-input-retries), not a new ID or a different spelling of the target.

## Native terminal custody

- Linux Workspace palette `terminal-promote`: move the focused running shell
  into an independent broker, retaining its PID/parser after Workspace exit.
  Cancel outstanding docking offers first; use the printed, quoted attach command.
- `aw workspace attach INVITE`: one admitted native controller; F12 detaches.
  A partial request does not renew the four-second control window. On loss,
  inspect the original shell before sending more input; never resend blindly.
- `aw workspace persistent stop INVITE`: explicit stop after detach; success
  requires observed exit of the exact shell, not all escaped descendants.
- `aw workspace persistent inspect DIRECTORY`: read-only custody status.
  `ACTIVE_RECORDED` is historical. A missing broker lock, including on older
  brokers, leaves custody `UNKNOWN`. A held lock is not a shell health check.
  Neither outcome resumes the source or replays input.
- `aw workspace persistent start ABSOLUTE_ROOT ABSOLUTE_BASH` continues to create
  a new broker-owned shell. Native docking still needs its original owner.

The broker creates no Agent/State/provider context. Migration is Linux trusted
local. The [different-UID test](../plans/workspace-views/NATIVE-PTY-CUSTODY.md#different-uid-runtime-gate)
qualifies FD-transfer refusal, not cross-user custody.

## Inspect a quarantined restore (Linux, full CLI)

Confirm `quarantine-inspect` appears in `aw --help` before supplying paths.
Other builds can treat unknown commands as prompts.

```sh
aw quarantine-inspect --state-archive ARCHIVE_DIR --state-restored RESTORED_DIR
```

Keep the [complete composite and offline restore](STATE.md#inspect-a-quarantined-composite-linux)
private and intact. The effective Unix principal must own every copied Session.
JSON `risks` can overlap. `recorded_effect_requests` counts requests on this
copy for this generation, not settlements. Inspect unknown effects at the source;
attempts may have been charged. Neither exit 0 nor zero counts permit activation or replay.

---

## Run a foreground Graph on approved Git sources

For an existing local SQLite Agent, add these options to `aw rpc`:

```text
--agent-stdio --agent-actor-owner --agent-ref AGENT_REF
--agent-native-source-root APPROVAL_DIR --agent-native-source-grant-rev REV
--tools-mode rw --tools-allow read,write,batch
```

Use the saved layout and original provider binding. The private
`git-native.json` must approve the exact Store generation, manager, Actor,
Agent, Sandbox revision, base and complete set of Git directories, identities,
binding revisions and access modes. Protect these paths against aliases and
other writers. Grant revision 0 means first grant. To open a held Agent also
supply `--agent-native-source-open-rev CURRENT_AGENT_REV`.

Use `actor_enqueue` and `actor_step`. Without `batch` only the selected
direct tools run. With it the Agent can also propose serial foreground
Graphs of eligible peers. `bread` stays direct-only. No shell, background
Job, wake, subagent, removal or ambient parent access. In a named layout
use paths such as `docs/tracked` and `code/created`; a writable sibling
does not make `docs` writable. Known refusals are failed nodes. Inspect
interrupted or uncertain work before doing anything else; do not resubmit
the Graph. The live approval can be withdrawn with `native_source_withdraw`.

### Recover an interrupted native Turn

Stop the original owner and retain the private Store and artifact directory.

1. If an effect still lacks a release, use `aw native-source-recover APPROVAL`
   for the exact direct call or Graph node. Version 3 selects a node by
   constructor call ID and one-based coordinate. Approval must cover the
   original layout, including read-only siblings. Independently establish
   worker quiescence and exclude other writers before physical inspection.
   A release covers only that effect.
2. Run `aw native-turn-reconcile --state-dir DIR AGENT_REF TURN`. The
   exclusive owner checks every direct tool and native Graph node. Each
   needs a matching release or proof that it could not have started.
   Process routes are excluded. A missing release leaves the Run and
   Input unresolved.
3. Check `source_effects`, `unclaimed_no_start`, `input` and `queue`.
   A proposal denied before execution counts toward neither total.
   An admitted Graph counts individual nodes, including skipped nodes
   with proof of no start. Inspected does not mean the Turn succeeded.
   Repeating the command does not rerun work. Resume only pending Inputs
   under fresh authority.

### Release a recorded source Process

Stop the original owner. If a fixed foreground Process on named sources
recorded quiescence but missed its release, select **one** original effect:

```sh
aw source-process-release --state-dir DIR --agent-sandbox SANDBOX_REF \
  --agent-driver LOCAL_ID [--agent-driver-extension EXTENSION_ID] \
  [--agent-node N] AGENT_REF TURN CALL_ID
```

Use the original Sandbox driver's local ID. Omit `--agent-driver-extension`
for a built-in driver. For a Graph, supply its constructor call ID and the
one-based Process node. For a direct call, omit `--agent-node`. Use the original
private Store and canonical refs. The local principal needs Agent View
and Manage, Project authority and the original writer epoch. The Store
checks the closed Run and complete bindings. A fresh release needs
compatible SourceDrivers (for Git, the trusted Git executable), not a
Process implementation.

Check `scope: "source_effect_only"` and `outcome`: `not_started` or
`settled`. Settled can include a failed command that changed sources.
An exact retry reads the release. The command cannot inspect or launch a
worker, accept a caller's proof, release an ambient layout claim or
reconcile the Turn. Missing proof requires [independent recovery](SDK.md#release-a-recorded-process-effect).

### Release one abandoned Process layout

Stop the previous owner. Use the original private Store, canonical Job root
(`/d:…/i:…/p:…/a:…/t:…/j:…`) and one-based node (1 for a standalone shell).

```sh
aw process-layout-release --state-dir DIR JOB_REF NODE
```

The default only releases an unarmed reservation. If the Job ref is
ambiguous, supply the original `--agent-generation GENERATION`. Never
guess or use the new router’s generation.

**Manual override for an armed or legacy claim:** first independently verify
that the command and all descendants can no longer use the layout. A stopped
owner or a settled Job is not enough. If unsure, leave the claim in place.

```sh
aw process-layout-release --state-dir DIR --agent-confirm-quiescent JOB_REF NODE
```

Both paths require the original local Actor and writer epoch under the
exclusive Store lock. The override also requires current Manage on that
Agent and a live Project. It records the operator’s confirmation, not
Process evidence. Neither command kills workers, settles or retries work,
releases named-source effects, or clears another node’s claim.

### Reconcile a Process-capable source Turn

For a fixed foreground Process, a mixed native/Process Run or a
Process-capable Graph, use the broader command explicitly:

```sh
aw source-turn-reconcile --state-dir DIR AGENT_REF TURN
```

Stop the previous owner. Use the original private Store, canonical Agent
ref and terminal Turn number. The local principal needs Agent Manage,
Project authority and the original active writer epoch. Only attached,
direct owner Runs qualify. The command also accepts native Runs.
`native-turn-reconcile` never falls back to it.

Both commands can reconcile the original Turn while the Agent is
`closing`, not after it is `closed`. Admission stays held. Retire any
pending Inputs separately before finishing close.

Each claimed effect needs a release against the original complete source
bindings. If the Process proof was recorded but its release was lost,
use [source-process-release](#release-a-recorded-source-process) first.
Without proof, independent physical recovery is required. A stopped
owner or child exit alone is not a release. An unclaimed intent counts
only when its original route proves it could not have started.

The command can clear that Run’s hazard and mark its Input and Queue
`inspected`. It cannot inspect workers, release source leases, change
the Turn or resolve unknown provider usage. If Queue cleanup fails,
check the original receipts. After restoring the original vault, repeat
the exact command to finish cleanup, not the Input.

## Change a managed Git source

A tool-free local SQLite Actor owner can opt into
`--agent-sandbox-source-approval FILE`. Use `sandbox_sources_set` with
the exact current Project Sandbox `ref`, `name`, `binding` and positive
`rev`. The private approval fixes the entire isolated layout and the
permitted change. A bound Sandbox requires one quiescent, held Agent.
Only an explicit `binding: null` requests removal.

Keep the original request ID across reconnects. Attach, replace and
remove share one ID namespace per caller. Renewing approval or changing
the revision does not free an ID. Once the port is configured, an exact
retry of a settled change reads its receipt before consulting the current
approval. It returns the current redacted Sandbox snapshot, not the
original private version or permission to remove a later attachment.
On a miss, the Store checks the requested revision, writer, quiescent
layout and retained leases before the port rereads policy. A past ambient
Session on either path can block managed changes or closed-Sandbox physical
cleanup even after logical close. An alternate spelling such as a trailing
`/.` does not bypass this check. Fresh work and offline recovery still
require independent approval and physical isolation checks.
For an uncertain removal, inspect the original revision and release
evidence. Only an independently authorized offline operator can reconcile
it with `aw sandbox-source-release --state-dir STATE FILE SANDBOX NAME`.
That command can also perform a fresh removal; it is **not** a read-only
probe. Do not resubmit under another ID or infer an old request ID from
an unkeyed historical release.

## Close a Sandbox

Keep View of the bound Agent and independent Project access for both
close and replay. Use `sandbox_close` with the canonical current-Project `ref` and
optionally its observed `rev`. On reconnect, send the same request ID,
ref and revision (including omission). A successful close or an
acknowledgement of an already closed Sandbox consumes the ID. Exact
replay returns the currently authorized closed snapshot, which may
reflect later cleanup, or only `prior_invocation` if access was lost.
New requests still check the supplied revision. A live native file observer
or routed native filesystem worker on the same Store-known layout blocks
close until the underlying work releases it, including through lexical
variants of the original Session paths. Active Runs, unresolved execution
hazards, and Actor Input or Control custody also block through those
variants. A claimed or accepted Queue delivery holds the layout even without
a Run; a pending item alone does not. Closing a source Sandbox also
requires no live Agent on those paths. Routed native Graphs reject a
mismatched tool root before reading topology and recheck at node launch.
Configured foreground and background shells use the same Job owner as
shell nodes in Graphs. There is no standalone shell fallback. Routed
ambient shell Jobs, including best-effort Jobs, check the configured root
before resolving cwd and recheck before node preparation. Routed native
and shell workers take the local layout pin only under their original
finite Job's writer epoch. A writer transfer does not release an existing
pin or let an old reservation take a new one. The spawn lane rechecks the
Tool grant, router registration, Job, writer epoch, Actor access generation
and current Agent admission before transferring the local layout pin to
the managed Process. Initial stdin follows the same execution deadline
and stop signal as the rest of the run. An interrupted write may already
have passed bytes; AW does not retry it. The pin blocks close even between
Turns and lasts through teardown. It is not proof of descendant exit.
A routed Job with explicit closed-descendant policy skips before launch
unless its original router supplies the layout claim. Once claimed,
close waits for the original owner's no-start or permanent closed-scope
emptiness record. Cancellation and Job settlement cannot release that claim. An
abandoned claim survives restart. Use [offline layout recovery](#release-one-abandoned-process-layout)
for that claim only. Close never removes files or certifies containment
or retention. Historical unkeyed closes have no replay receipt.

After writer transfer, reconnect before starting any new Sandbox or
checkpoint change, even if the writer has returned to this node. Retry
a settled request with its original ID and arguments. Disclosure still
depends on current access. Retention commands use the exact resource
and matching private approval, not a client request ID.

## Read approved source identities

For Sandbox and Checkpoint reads, the bound Agent must still be visible.
A Sandbox also requires Project access; a Checkpoint requires View of
its source Agent. Both stay in the original Project. The [native Host
reads](SDK.md#inspect-checkpoints-and-sandboxes) use the same redacted
fields, not the stdio identity approval.

A tool-free SQLite Actor owner can opt into
`--agent-source-metadata-approval FILE`. Keep this private file and its
ancestors outside Agent and State directories. The host registers
`aw.source_metadata` on the Store's opening definition root. Each read
still needs the original resource permission and a current approval for
the exact Store generation, caller, Project and binding or anchor.

Request `"include":["aw.source_metadata"]` on `sandbox_get` or
`checkpoint_get`. Approved identities appear under `extensions`, not
twice in the core. A denied or unavailable View leaves core data readable.
Other registered Views aren't selected by name. Without this include,
the existing approved inline projection remains available. Neither path
grants source use or exposes recovery locations.

## Select a local signing Vault

For an existing tool-free Agent, add these options to `aw rpc`:

```text
--agent-stdio --agent-actor-owner --agent-ref AGENT_REF
--tools-mode off --agent-signing-vault-root PRIVATE_DIR
```

The exclusive SQLite owner registers the configured provider on its
existing definition root. Supply the absolute canonical directory of
the existing private `signing.json` and key store, separate from AW State
and the Agent layout. Protect it and its ancestors from Agent access,
aliases and other writers. Do not combine this mode with native source
execution, extensions, subagents or MCP.

`agent_vault_list` reports bindings, not key bytes. Entry references
require separate metadata approval. Use `agent_vault_set` with the
observed Agent revision and an authorized binding, or `null` to remove.
A fresh attachment requires an open Agent. The host checks Manage, revision
and its original writer epoch before entry lookup and again at publication.
After writer transfer, reconnect before changing bindings, even if this
node regains ownership. The original request ID and unchanged parameters
can still recover a receipt under current disclosure. Closing or closed
Agents permit removal, not attachment.

Only `--agent-signing-broker-entry ENTRY` enables `signing_broker_sign`.
A request supplies `grant_rev` and text `message`, not an entry or scope.
A bad selection leaves no installed provider. Restart requires fresh
authority; replaying the old binding receipt does not grant it. If the
Project becomes unavailable, the binding reports `stale` without the entry
reference. Signing and attachment stop; an authorized manager can still
remove the binding.

## Maintain Vault bindings without a provider

For the same tool-free local Actor, use `--agent-vault-maintenance`
**instead of** the signing root and broker options. This explicitly enables
redacted binding metadata for the selected Agent. It opens no provider.
`agent_vault_list` requires Manage and omits entry references. To withdraw
future access, use the current **Agent** revision, not the grant revision:

```json
{"v":1,"id":"remove-1","method":"agent_vault_set","params":{"ref":".","name":"signing","binding":null,"rev":12}}
```

After a lost reply, reconnect and repeat the original ID and parameters
(including the same literal ref). This can recover an attachment receipt,
but cannot attach or replace a grant. Removal neither deletes keys nor
retrieves proofs already delivered to a Process.

## Create a history-only checkpoint

For `aw rpc --agent-stdio --agent-actor-owner`, enable
`--agent-checkpoint-create` and send `checkpoint_create` with
`{"sources":"none"}`. The source defaults to `.`; an explicit `ref`
must name an Agent in the same Project. Both the bound Agent and the
source must be visible. The result records the latest committed history,
not work in progress. Without a capture root, `"sources":"auto"`
(the default) requires an open binding with no required sources.

After a lost reply, repeat the request ID, literal selector, coverage
and optional note. A different current Agent cannot retarget the old
request. Lost access does not permit a fresh ID. [Rust Host retries](SDK.md#create-or-retire-a-checkpoint-and-close-a-sandbox)
use the same Store receipts.

## Capture a Git checkpoint

With `--agent-checkpoint-capture-root DIR`, `checkpoint_create` uses the
original caller, request ID, literal Agent selector, source selection
and note. Omitted `ref` means `.`. On reconnect repeat that selector,
not the resolved Agent ref. An exact replay checks current Project and
View access to the original Agent. It neither reads `git-native.json`
nor captures the new current Agent. Older receipts that recorded only
a canonical ref cannot prove an alias was used.

For an interrupted capture, use the **original canonical Agent** with
`aw checkpoint-capture --state-dir STATE DIR AGENT REQUEST --agent-rpc-request --agent-recover`.
Repeat any `--agent-note` and named `--agent-source` selections. Use
`--agent-abandon` instead only for authorized cleanup of the original
unpublished candidate. Both require independent control of the original
repositories, writers and retention refs; neither retries capture.
The configured Git path checks the open Agent binding, Project writer
and Submit permission before reading `git-native.json`. These checks
do not grant access to any repository.

## Verify a live Git checkpoint

```text
aw checkpoint-verify --state-dir STATE FILE CHECKPOINT
```

Use a version 1 [captured-restore approval](#restore-history-with-a-retained-git-baseline)
and its private empty destination. Add `--agent-project PROJECT` only for
an explicit destination in that file. The same exclusive Store, restore
permissions and independent protection of the entire layout are required.

- `{"status":"verified"}` (exit 0): the captured refs and required Git
  objects were present. This does not reserve or guarantee a later restore.
- `{"status":"damaged"}` (exit 3): an expected ref was missing or changed,
  or Git reported missing snapshot objects.
- An unavailable approval, retired checkpoint, incompatible driver or
  inconclusive probe is an error, not a damage report.

No request ID, task, worktree creation, ref repair or cleanup. A retained
destination baseline or a retirement approval cannot substitute for the
captured sources.

## Retire a checkpoint

`--agent-checkpoint-delete` enables logical retirement only. It grants
no authority. A new `checkpoint_delete` requires current Manage on the
source Agent, a live Project and the original stdio writer epoch.
Reconnect after writer transfer. Retirement and replay also require View
of the bound Agent. An exact retry can recover the original receipt without
writer authority; loss of disclosure returns only `prior_invocation`.

For explicit Git cleanup, use `--agent-checkpoint-retention-approval FILE`
and `checkpoint_retention_reconcile` with the retired checkpoint ID.
The Store checks eligibility before opening the file. A settled cleanup
still requires the matching approval but does not inspect Git again.

## Import checkpoint history into an empty Sandbox

For a checkpoint without captured sources, start the destination controller
with `aw rpc --agent-stdio --agent-actor-owner` and:

```text
--agent-checkpoint-restore-root ROOT --agent-checkpoint-restore-history CHECKPOINT
```

Use an existing private empty directory under independent host control.
Send `checkpoint_restore` with the selected `id` and explicit destination
`project`. The root alone permits only same-Project restore. The history
selector defaults to a private, taskless import in the same Domain.

- Add `--agent-checkpoint-restore-task-sha256 HEX` to select an exact private
  initial task instead.
- Or add `--agent-checkpoint-restore-inherit-viewers` and request
  `"access":"inherit"`. The source Agent's **current** direct ACL must grant
  only View. Stronger permissions reject the entire restore.
- Or repeat `--agent-checkpoint-restore-viewer PRINCIPAL` for the exact
  ordered list of user or group refs. Send a matching `access` array, e.g.
  `"access":[{"principal":"PRINCIPAL","permissions":["view"]}]`.
  This selects an explicit ACL rather than copying the source ACL. Each
  viewer must pass the existing history disclosure checks.

Both viewer modes require the same Project owner in the same Domain and
neither admits a task or grants source access. After publication the two
ACLs are independent; group membership stays live. For a lost response,
repeat the original selection, request ID and parameters. Replay checks
current destination access without selecting the source ACL again.

## Restore history with a retained Git baseline

`aw rpc --agent-stdio --agent-actor-owner … --agent-checkpoint-restore-approval FILE`
and offline `aw checkpoint-restore --state-dir STATE FILE CHECKPOINT REQUEST --agent-project PROJECT`
use the same private host approval. Version 1 restores the exact captured
sources. Version 2 selects **destination** versions for a history-only
checkpoint. Include the original Store directory, ID and generation,
manager, checkpoint, binding, destination identity and repositories, plus
an explicit `destination_project` and the same required-only `baseline`
SourceSet as a retained Git Sandbox creation. Supply that exact Project
in the request. The destination must be private and in the same Domain.
The host must independently protect the versions, backing repositories,
approval and destination from other writers and aliases.

The result reports the checkpoint's coverage (`none`), not the new
Sandbox contents. A task stays pending on the held Agent. After loss,
inspect with the original invocation and `--agent-recover`, or reconcile
an unpublished candidate with `--agent-abandon`. For stdio requests add
`--agent-rpc-request`. Repeat the original title and exact task bytes via
`--agent-task-stdin` if supplied. Never resubmit under a fresh ID to recover.

Prepared Git checkpoint restore, Sandbox baseline creation and derivation
reserve the exact Store-known root and working directory until publication
or proven abandonment, including after restart. This blocks a second AW
Agent from taking either path; it is not physical isolation or an external
writer fence. New source materialization cannot reuse a prior ambient
Session's layout on the strength of logical close alone.

For Git restore, Sandbox creation and derivation, an exact published result
replays under current disclosure, even after writer transfer. Before opening
the private approval for new work, the Store checks the destination writer,
restore history and audience, or the complete mutable parent for derivation.
For an unresolved restore, baseline creation or derivation, `--agent-recover`
also requires the **original destination writer epoch**. Transferring the
writer away and back does not let the new epoch publish that candidate.
A current local writer can still use `--agent-abandon` with the original
request, exact layout and independent cleanup approval. An abandoned
request is terminal.

For an interrupted attachment or replacement, `--agent-recover` and
`--agent-continue` check the original writer epoch and the complete resulting
layout before opening policy. Only a fresh request must clear the retained
leases, including the first-source layout reservation. A new writer may
request exact cleanup, not publication. If the old checkout has already
been released, abandonment cannot prove it intact: keep the hazard.
Even on settled offline replay the approval must supply the original
revision and anchor.

If the host lowers its source limit, it cannot publish a layout over the new
limit. Keep the complete original source selection for authorized cleanup.
Do not drop a source to make the request fit.

## R12 — machine-readable stdout and stdio RPC

For one model turn without human terminal output:

    aw --output-format jsonl --output-print "Explain this code"

Full enables ordered media and strict output by default. Lightweight builds can opt in with `--no-default-features --features minimal,prompt-media,structured-output`. Both use a local memory-only one-shot Turn. Persistent JSONL, interactive and RPC prompts do not accept these options. Use a model that accepts the selected inputs. Each `--agent-input-media FILE` sends the original bytes. Repeat it and `--agent-input-text TEXT` in the order the model should see them.

    aw --state-memory-only --provider-profile openai-responses --model-id MODEL \
      --output-print --agent-input-media before.jpg \
      --agent-input-text "Compare this with the next screenshot." \
      --agent-input-media after.webp

    aw --state-memory-only --provider-profile gemini --model-id MODEL \
      --output-print --agent-input-media recording.webm \
      --agent-input-text "What was on screen when the alarm sounded?"

The positional prompt is the first text part. With an approved
`--resources-template`, the rendered prompt takes its place. The remaining
parts stay in order. They can also stand alone. Use a lone positional `-`
to read leading UTF-8 text from stdin. The earlier `--agent-input-image FILE`
continues to accept one static PNG with an ordinary prompt. By itself,
`--output-schema FILE` requests a strict final answer from the Responses adapter.

| AW provider adapter | Image input | Audio input | Video input |
|---|---|---|---|
| OpenAI-compatible Responses (API profile) | PNG, JPEG, WebP, GIF | — | — |
| OpenAI-compatible Chat Completions | PNG, JPEG, WebP, GIF | WAV, MP3 | — |
| OpenRouter Responses | PNG, JPEG, WebP, GIF | WAV, MP3 | MP4, WebM |
| OpenRouter Chat Completions | PNG, JPEG, WebP, GIF | WAV, MP3, Ogg, FLAC, audio-only MP4/M4A or WebM | MP4, WebM |
| Anthropic Messages | PNG, JPEG, WebP, GIF | — | — |
| Gemini GenerateContent | PNG, JPEG, WebP | WAV, MP3, Ogg, FLAC, audio-only MP4/M4A or WebM | MP4, WebM |
| Native Ollama (not the Cloud preset) | PNG, JPEG | — | — |

For native Ollama, supply at most one text part before the images. A positional
prompt counts as that part. The images stay in the specified order. To send
only images, omit the prompt. The model must accept the selected inputs;
`/api/tags` does not confirm vision support.

    aw --state-memory-only --provider-profile ollama --model-id MODEL \
      --agent-input-media before.png --agent-input-media after.jpg \
      --output-print "Compare these two screenshots."

These adapters use their API profiles. OAuth connector profiles decline ordered media. Images must be static. AW limits one Turn to 32 parts including the positional prompt, 8 MiB per static image and 32 MiB of media in total. The media reader checks image dimensions and decodes the image at admission. It identifies audio and video by their container or codec signature and reads the track metadata in MP4 and WebM. A voice-only WebM reaches Gemini as `audio/webm`. A clip with a video track reaches it as `video/webm`. The selected endpoint and model determine playable codecs and may impose smaller limits. Applications choose any conversion, transcription or frame extraction.

    aw --state-memory-only --provider-profile openai-responses --model-id MODEL \
      --agent-input-image screenshot.png --output-schema answer.schema.json \
      --output-format jsonl --output-print "Describe the marked region."

For another compatible API, specify the exact [schema protocol](../../crates/aw-providers/README.md#select-a-strict-final-answer)
in the same memory-only request. For example:

    aw --state-memory-only --provider-profile gemini --model-id MODEL \
      --tools-mode off --model-request '{"schema_protocol":"gemini","max_tokens":512}' \
      --output-schema answer.schema.json --output-print "Describe this change."

- `chat` (standard or OpenRouter) and `messages` (standard) allow tool
  follow-ups when authorized. `gemini` and `ollama` require tools off and no
  tool history. The Ollama Cloud preset does not support this option.
- A strict schema requires request permission for `options` on the exact
  model, including when `--output-schema` selects Responses by default.
  The CLI checks local policy before looking up a required snapshot,
  then checks the schema and media against that snapshot. It never
  switches models or substitutes ordinary JSON mode.
  A model may still reject a schema. Media support is independent.

For example, a schema can require a single string field with `{"type":"object","properties":{"description":{"type":"string"}},"required":["description"],"additionalProperties":false}`. Plain print writes the validated JSON to stdout on success. JSONL includes `data.result.structured_answer` on the settled frame with a `status` of `validated`, `refused`, `incomplete` or `invalid` when the corresponding outcome exists. Only `validated` carries a typed `value`. This value occupies the settled result once. The ordinary text stream stays available through the delta events. Each `attempt_finished` frame carries the provider's available usage. Tool-round progress stays outside the final value.

Image dimensions are limited to 16,384 pixels per side and 32 million pixels total. The schema ceiling is 64 KiB. Use a closed root object with all its properties required. Nested objects, arrays, scalar types, enums and nested `anyOf` are supported. Native Process Jobs such as `bash` need a bound owner. The local memory-only CLI binds the original Agent to its live Job runtime; neither history nor interruption receipts survive exit. Tool selection and approval still apply. The private browser owner accepts both media and a final-answer schema on its keyed SQLite Actor Input. A Rust client can recover the structured result and the original Turn’s usage with `aw attach --server-socket PATH --attach-receipt REQUEST_ID`. Direct CLI media and schema flags use the in-memory path. [Durable browser workflow](BROWSER-WORKSPACE.md#request-a-structured-final-answer) [Runnable loopback check](../../examples/sdk-client/test_responses_input.py)

Full binary stdio RPC, with provider, tool, model and target flags after the RPC subcommand:

    aw rpc --agent-stdio --provider-profile llama --model-id MODEL --provider-base-url URL --state-memory-only
    aw rpc --agent-stdio --provider-profile llama --model-id MODEL --state-backend jsonl --state-dir /private/aw --session-resume

JSONL-minimal binary, with existing global flags before the RPC subcommand:

    aw --provider-profile llama --model-id MODEL --provider-base-url URL --state-memory-only rpc --agent-stdio

RPC stdin is one version-1 JSON request per line with a unique ID and typed params. Stdout starts with a versioned hello/capabilities record and then emits accepted, streamed AgentEvent records and settled, or typed errors. Never assume acceptance means execution finished. Broken pipes can mean uncertain paid/tool effects: reconnect to the original Agent or JSONL history and inspect state/messages, never automatically replay. Active abort signals the original Agent cooperatively and never undoes already-dispatched effects.

Read-only methods include get_state, get_messages (bounded recent public turns), and available_models (no implicit network discovery). Prompt and named prompt_template route through the existing Agent and R11 pinned source trust. JSONL new_session/open_session and compact use existing owner-bound journal and R10 compaction, and stateless model/effort changes require the currently approved profile. Direct privileged trusted_bash/extension_control RPC methods are deliberately unsupported.

Opt-in --diagnostics-protocol belongs to Diagnostics & validation and writes only event type/frame size to stderr, not raw model prompts, HTTP wire or credentials. Rust and Python external examples: [client protocol README](../../examples/sdk-rpc-client/README.md).

---

## R11 — source-pinned project instructions, named skills, prompt templates and themes

Normal full and JSONL-minimal builds share one grouped --resources-* family. This is NOT automatic project trust; first explicitly approve the current exact source snapshot (without starting a provider or tools):

    aw -C /project/sub --resources-trust-project /project
    aw -C /project/sub --resources-project /project --output-print "Read approved project instructions"
    aw -C /project/sub --resources-project /project --resources-template review --resources-var language=rust --output-print "Check code"
    aw -C /project/sub --resources-project /project --resources-theme ocean --agent-skill review --output-print "Check code"
    aw --resources-revoke-project /project

The user-private configuration stores canonical root and exact SHA-256 hashes, never project-derived provider/tool authority. Sources include ancestor AGENTS.md/CLAUDE.md/AGENTS.override.md, root .agents/prompts/NAME.md, .agents/skills/NAME/SKILL.md and .agents/themes/NAME.json. Every newly admitted prompt rechecks exact current snapshots; changed/added/deleted/symlinked sources require reapproval. Templates expand only explicit input and NAME=VALUE variables as the User prompt; selected skills require explicit --agent-skill NAME or interactive /skill:NAME TASK. Native local Agent /prompt and /skill show approved resource names; /prompt:NAME TASK executes an approved named template; /theme NAME selects an approved semantic palette, while /theme auto|light|dark resets any named accent.

An approved `/prompt:NAME TASK` or `/skill:NAME TASK` can start the
first Turn. Each supplies the whole user message; the default template
applies to subsequent ordinary input, not to the named command.

This phase deliberately admits project files only in the local single-user Agent, NOT browser/owner or Workspace execution. The existing full+minimal CLI /help categories now include Project resources & trust.

---

## R10 categorized provider attempts and Session context (2026-10-10)

Canonical options, full and JSONL-minimal unless noted:

- `--provider-pre-dispatch-retries 0..2` sets **extra attempts per model
  round** within the original deadline (built-in 0), subject to the
  [scoped ceiling](../../crates/aw-providers/README.md#retry-before-dispatch).
  This is separate from [scheduled opening-step retries](#scheduled-opening-step-retries).
  Requires a trusted adapter's positive no-dispatch evidence.
  A direct connection refusal can qualify. An HTTP response, timeout,
  uncertain private Responses round or partial stream never qualifies.
  For a configured preference or ceiling, the full Agent terminal's `/status`
  shows the effective count and ceiling, plus the first delay when enabled.
- `/compaction` shows the current method, default, revision and installed
  choices. Use `/compaction recent`, `/compaction off` or `/compaction default`
  between Turns. `--context-compact-method METHOD` starts with a Session
  override. These controls are local to the running Agent and its selected
  provider/model. A pending choice survives a same-model policy edit,
  a same-branch checkpoint or a failed switch. Starting a new Session
  or switching Session, branch, provider or model discards it.
  The method must still be available and permitted when applied.
  Local Workspace prompts check the same pending choice and profile
  default. These controls neither rewrite the profile nor invoke a model.
- To set a profile default, add `compaction = { method = "recent", keep_recent = 8 }`
  under `[profiles.NAME]`. Recent keeps whole completed Turns **in the request**;
  off uses the full active history. Neither erases Turns nor undoes a saved
  checkpoint. Without configuration, JSONL keeps its summary policy; other
  stores make no automatic cut. `--context-compact-mode off` permits only off.
- `summary` requires JSONL. To offer `in-band`, set a positive
  `compaction.compact_threshold` on a non-OAuth encrypted Responses profile
  and use a scoped Session journal. It uses the next ordinary request, not
  a separate summary call. Unsupported choices fail without fallback.
  [Standalone paid compaction](SDK.md#compact-a-live-responses-session)
  needs a native owner journal. No remote control or durable override.
- --context-compact-mode ask|off|auto (default ask), --context-keep-recent 16 (1..64), --context-trigger-turns 64 (2..256), --context-known-window-bytes optional, --context-auto-spend off by default. Auto requires both trusted known context metadata and explicit paid consent; otherwise asks. No auto if unresolved effects.
- --context-compact-now explicitly runs one paid, tool-free summary+append-only JSONL CAS for an already-bound exact provider/owner, then exits; in minimal interactive mode /compact does the same. Previous raw turns remain immutable in the JSONL Session log. Full SQLite uses the pre-existing explicit context prepare/generate/apply workflow (not this JSONL shortcut). After crash, a completed saved summary can apply without any second paid model request.

    aw --provider-profile llama --model-id MODEL --context-compact-mode ask --context-keep-recent 16
    aw --state-dir /my/private/state --session-resume --context-compact-now --context-keep-recent 8
    aw --state-backend jsonl --session-resume --context-compact-now
    aw --provider-pre-dispatch-retries 0 --output-print "Never silently retry ambiguous vendor errors"


---

## Inspect and queue work on the current Agent

In the Agent terminal or Workspace, `/prompts human` restricts recall to human
messages, including human updates in mixed Turns. `/prompts turns` requires
every contributor to be human and includes reply and Tool previews.
Other filters: `mine`, `automation`, `agent`, `unknown`, a tag such as
`plugin:ralph`, or `all` to reset. Previews show up to 64 matching inputs;
Ctrl+P and Ctrl+N recall up to 128. Search text after the selector narrows
previews, not recall.

SQLite restores [private origin and tags](STATE.md#private-input-attribution)
on reopen or fork only for the exact authorized history of an idle branch.
The opening prompt and each incorporated steer or interrupt have separate
attribution. Missing evidence, including imports and reloaded JSONL, means
`Unknown`, not human. Labels stay out of model requests and JSONL exports.

On a saved local SQLite Agent, queue a separate Turn **without running it**:

```text
/queue checks Run the tests
/queue review Review the diff
/pending
/pending show checks
```

- Choose a short key (1–48 ASCII letters, digits, `.`, `_`, `-`). Keep it.
  The same key and rendered text recover the original publication. If
  publication is uncertain, check its key and `/agent-inputs-list` before
  resubmitting. An Add without a Send is staged, not queued.
- Keep rendered text and replacements within 64 KiB of UTF-8. Only tabs
  and newlines are allowed as control characters. `Pending` and `Claimed`
  items share 32 slots per branch per recipient site. A full Queue refuses
  new work rather than evicting older messages.
- While the model runs, ordinary Enter keeps an unsent draft. Explicit
  `/queue KEY TEXT` publishes a future Input. `/steer KEY TEXT` and
  `/interrupt KEY TEXT` target only the live Turn, never the next one.
  Interrupt requests a change at a safe boundary, not rollback of any
  completed work. Ctrl+C asks to cancel the running Turn.
- Check `/pending steer TURN KEY` or `/pending interrupt TURN KEY` on
  the original Agent. **Accepted** means the owner received the update;
  **Applied** means it reached a Turn boundary. Check the model admissions,
  starts, responses and confirmed non-dispatches for that boundary, not
  the whole Turn. A response doesn't prove the model answered the update.
  A stale control never becomes a queued message. Wait for the receipt
  before entering another command.
- On the idle original Agent, `/pending recover steer TURN KEY` or
  `/pending recover interrupt TURN KEY` can copy a provably unused local
  update into an unsent draft. It needs the original private owner,
  writer and latest attached Turn, with an intact opening-only journal.
  An applied, ambiguous or superseded control doesn't qualify. This
  doesn't change receipts, clear holds, queue text or send anything.
- In Workspace use the visible **Conversation** composer for live commands.
  Keep Input commands on one line. Idle receipts appear in Conversation,
  outside model history. `/agent-inputs-list` is standalone only.

### Manage a pending follow-up

When idle, use `/pending` for **Queue IDs** and revisions, not the short
publication key or staged Input ID. In `hi_… rev 2`, copy the full ID and
use `2` for `REV`. Check again after a conflict or uncertain outcome.
`/pending` separates the latest Run from up to eight recent deliveries.
A delivery shows a Turn only if the journal links that exact Input and you
can still read the Turn, including when delivery hasn't finalized. Check
unknown usage and inspection separately. A failed, interrupted, incomplete
or cancelled Turn has no confirmed answer.

For revision controls, the Session owner must have authored and sent the
follow-up individually to this same local Agent (`Auto`, priority 0),
without a Turn target or separate execution owner. Turn-bound browser
inputs don't qualify, even as move anchors. Editing, moving or removing
an item requires Manage, an active Project and the original writer epoch.
Use unclaimed `Pending` items:

- `/pending edit ID REV TEXT` replaces the text of your pending follow-up
  in place. The replacement is literal, not another command or template.
  Even an identical edit makes the new payload's origin `Unknown`; a move
  preserves attribution.
- `/pending move ID REV before|after ANCHOR ANCHOR_REV` moves it relative
  to another pending follow-up. Choose `before` or `after` and supply the
  other Queue ID and revision. Both need the same site, target and priority.
  Edit and move advance only the changed item's revision. Mailbox order is
  shown before priority and fairness; neither command runs anything.
- `/pending pull ID REV` saves the text as an **unsent Agent draft** and
  marks the item `Deleted` in one transaction. Use `/pending saved ID REV`
  with the original ID and revision to reopen that draft after a lost reply.
  `/pending drop ID REV` (alias `/pending discard ID REV`)
  deletes it without returning the text. Drop can also remove a local,
  unclaimed `Exact` item whose Turn has already passed. This exception
  doesn't allow editing, pulling or running it, or removing protected
  items or items with a separate execution owner.
- `/pending show KEY` checks the original publication and any confirmed
  Turn status and attachment. It can show a changed revision but never
  attributes that revision's execution to the original key.
- `/pending delivery KEY` follows the **submitted content** across moves
  and restarts. It reports the matching Turn only with journal evidence.
  Even an identical edit yields `Superseded`; a pull or drop of unchanged
  content yields `Withdrawn`. This private read needs View, Manage and the
  current writer. It never opens the text, runs work or refreshes a claim.
- `/pending run KEY ID` runs **only the original**, still-pristine next
  Input (revision 1). After an edit or move, use `/pending run-id ID REV`
  to run **one** exact pending follow-up. Check delivery by ID in `/pending`.
  Both run commands require Submit and can incur charges on the bound model.
  Reopen the same Session and Agent after a restart. A different eligible
  head, routing strategy, hold, budget block or unresolved hazard prevents
  execution.

`/pending hold` and `/pending resume` change future admission. Neither
runs nor discards anything. A hold permits edits and moves; closing the
Agent blocks both.

### Recover an interrupted Queue delivery

After owner loss, reopen the original private SQLite Session and Agent.
Check `/pending` **before closing that process**. Use the current Queue ID
and revision, not the earlier `Pending` revision. Hints don't prove eligibility.

Both commands require the next exclusive owner that fenced the lost claimant.
Live or cleanly stopped claimants, intervening owners, direct opens, restored
Stores and imported Sessions don't qualify. The same self-sent follow-up,
Manage and writer checks apply. Competing deliveries, unsettled Jobs or
controls, and unresolved effects can block either command.

- **Before dispatch or Run admission**, `/pending recover ID REV` requires
  the original idle context and the reserved Turn still next across the
  Session. `Claimed` requires no Actor Input yet or only its matching
  `Prepared` Input; `Accepted` requires the matching `Accepted` Input.
  Recovery marks the Queue and any matching Input `Inspected` together.
- **After a Run**, `/pending reconcile ID REV` closes the exact `Accepted`
  revision. Any edits or moves must be traceable from the original
  publication through the claim. The journal must link that exact Input
  (`Dispatching` or `Settled`) to the Session's latest Run, `Attached` at
  the branch head. No Tools, later controls or new logical attempts.
  - **Completed:** one direct request with a confirmed answer.
  - **Failed:** every invocation must prove it never dispatched. No scheduled,
    claimed or authorized retry. The unanswered prompt stays in `/history`;
    use `/prompts all` and Ctrl+P to recall it.
  - Reconciliation marks the Queue `Settled`, settling the Input if needed.
    It doesn't return a draft. If vault cleanup fails, recheck `/pending`:
    settlement may have committed.

Neither command retries, requeues or advances later messages. Close a
missed settlement before advancing the Session, even on a sibling Agent.
If a retry wait blocks settlement, inspect it first. `/pending stop TURN`
cancels the wait without removing the unanswered prompt.
[`/pending retry TURN`](#scheduled-opening-step-retries) requests a new attempt.
If dispatch or effects are uncertain, or a Run lacks that evidence,
inspect the original receipts instead. Don't resend.

Both **pull** and **recover ID REV** need a private audience, space in
the staged plan, the original vault key and an empty interactive composer.
They save an encrypted Agent draft before returning the text. It follows
[staged Input permissions](#edit-staged-agent-inputs), not local composer
privacy. Editing or submitting the composer copy does not remove the
saved draft. Check the plan before sending a batch. If the draft has
changed or been removed, `/pending saved` won't substitute another copy.
The composer quotes a leading slash
automatically: `//pending hold` sends the literal text `/pending hold` on
Enter, subject to ordinary prompt templates. The extra slash escapes
commands only; omit it in the text argument to `/pending edit` or `/queue`.
Commands must start in column one. Queue and control commands aren't
saved in recall. To queue again, use a fresh key. See
[Workspace draft handling](WORKSPACE.md#queue-and-recover-follow-ups).

### Scheduled opening-step retries

Set [scoped preferences](../../crates/aw-providers/README.md#scheduled-opening-step-retry-preferences)
in trusted host configuration for new native SQLite operations.
`[model_policy.organization.scheduled_retry]` is the shared baseline;
use `[model_policy.organizations."<DOMAIN_ID>".scheduled_retry]` for one
Domain. Then apply Workspace, project (saved working directory), user,
user-Workspace and user-project settings for the selected actor. The last
matching preference wins per field, subject to every matching
`scheduled_retry_limits` ceiling. Limits and delays alone never opt in.

`restart` is independent of `autonomous`. From strictest to loosest:
`off` < `ask` (default) < `resume-safe` < `retry-last`. Only `retry-last`
can permit a [startup attempt](#try-one-due-retry-at-startup). None of
these settings starts a model, resumes a Turn or changes a due time.

Existing operations keep their original effective policy and due time.
To restrict pending work, use **`scheduled_retry_limits`**, not a new
preference. A `restart` ceiling below `retry-last` blocks startup only.
An `autonomous = false` ceiling blocks both startup and `/pending retry`;
tighter `max_attempts` and `max_elapsed_ms` also apply to both. Removing a limit
cannot grant a retry the original policy disallowed.

- Default: interactive (`autonomous = false`), `max_attempts = 16` (**1–16 total**,
  including the original). These are operation attempts, not individual
  provider calls. One attempt can start several billable requests.
  With `autonomous = true`, waits double from
  `initial_ms` (default 1000) to `maximum_ms` (60000), then repeat at that
  cap unless `periodic_ms` selects a longer interval. `0` clears that
  interval. Optional `max_elapsed_ms` bounds new retries from the original
  operation's admission, including time offline. It never cancels in-flight
  work or moves a server deadline earlier. Standalone `/status` shows the
  current settings and their sources and ceilings, not a saved operation's
  frozen policy. Enabled scheduling also shows the delays.
- **Scheduling is not execution.** Native scheduling requires a failed
  opening text step with positive proof of non-dispatch throughout, e.g.
  a refused connection. No timeout, HTTP response (even 429), lost or
  partial answer, Tool step, incorporated update, one-prompt attachment
  or inherited history. Ordinary reopen, a due time and `/pending` never
  start a retry or drain the Queue.
- `/pending` shows up to 32 scheduled or claimed waits for this actor and
  branch, with due time, expiry if set, next attempt and unknown usage
  count. A claim isn't a Run. Blocked and expired waits are listed last
  and cannot run. `/pending stop TURN` disarms either kind of wait;
  it doesn't cancel a running Turn, erase usage or remove queued work.
- In the **standalone Agent terminal**, `/pending retry TURN` selects one
  due autonomous wait by Turn, not an interactive `/retry` offer. It needs
  neither `retry-last` nor startup request evidence. The original provider
  needn't support startup. A routed retry must reuse the original decision.
  Under `retry-last` it can record evidence for its own attempt, never
  supply missing evidence for an earlier one.

### Try one due retry at startup

Before the original prompt, opt in for the intended scope. For example:

```toml
[model_policy.workspaces."WORKSPACE_ID".scheduled_retry]
autonomous = true
restart = "retry-last"
max_attempts = 3
```

Enter ordinary text in the standalone Agent composer with Tools off. If
it fails at the opening step, check `/pending` and save the canonical Agent
ref from `/status`. To permit **one potentially billable attempt** on a
later launch:

```sh
aw --state-dir STATE --agent-ref AGENT_REF --tools-mode off --agent-recover-due
```

Use the full binary's root command, with terminals on stdin and stdout.
Both the [exact local Agent](#start-a-local-agent-by-ref) and **explicit**
`--tools-mode off` are required. The only other options allowed are
`--state-dir`, `--config-file`, `--state-backend sqlite`, `--ui-mode agent`
and `--tui-mode`. No prompt, provider override, other action or grant.

- AW checks only this actor's wait at the selected Agent's **current head**,
  not the earliest due wait in `/pending`. A blocked, expired or unknown-usage
  wait is refused. By default, if nothing is due, the composer opens
  without a timer. AW never tries another wait, falls back to
  `/pending retry` or treats saved text as a command or draft.
- **Wait once:** use `--agent-recover-due=wait` to leave the empty
  composer armed until backoff and any known budget reset have passed.
  The first terminal event cancels this wake; typing still edits the draft.
  This does not stop the durable wait. Use `/pending stop TURN` for that.
  AW holds no claim while waiting and rechecks the same Turn at wake.
  A reset beyond the retry deadline cannot extend it.
- **Both retry paths** require the latest Turn on the selected Agent to
  belong to this actor and have failed at the opening step. AW rechecks
  the original prompt and destination, Submit and holds on the original
  and latest Agents, writer, settled Actor Inputs, effects and budget.
  Either can incur a charge. The terminal switches to a fork at the
  original head. The Queue stays behind. If another wait is scheduled,
  use the fork's ref and Turn.
- **Startup only:** use the exclusive owner of the original, unrestored
  SQLite Store, the original writer epoch and an owner-private Session
  including all its Agents. Use a direct, credential-free connection with
  standard headers: native Ollama (not Cloud), stock `llama`, `llamacpp`
  or `ollama-chat`; openings also accept stock `ollama-anthropic` and
  `zerogravity`. AW checks the actual endpoint and adapter, not the
  profile name. No API key, OAuth or custom CA. Use the live
  default selection and plain text history. No routing, Tools, Hooks,
  harness, extra context or configured compaction, even a configured
  `off` method.
- A wait alone doesn't prove [startup eligibility](LLM-RETRY-RECOVERY.md#native-startup-recovery).
  The exact request and full identity must match evidence from **every**
  attempt. Positional prompts, named commands, queued Inputs, Workspace,
  RPC and `/retry` don't supply it. On refusal, inspect the original Agent
  without the flag. No fresh submission, account, model or provider fallback.

### Check named Agents without opening a terminal

```sh
aw agent recover-due --state-dir STATE --tools-mode off AGENT_REF OTHER_AGENT_REF
aw agent recover-due --state-dir STATE --tools-mode off --agent-follow AGENT_REF
aw agent recover-due --state-dir STATE --tools-mode off --agent-pending
aw agent recover-due --state-dir STATE --tools-mode read-only AGENT_REF
aw agent recover-due --state-dir STATE --tools-mode rw --tools-allow ls,read,edit AGENT_REF
aw agent recover-due --state-dir STATE --tools-mode rw --agent-continue-queue AGENT_REF
```

Use the same [startup consent and evidence](#try-one-due-retry-at-startup).
Each attempt can incur a charge. Specify 1–32 distinct, direct local Agent
refs, or use **`--agent-pending`** with `off` instead of refs for a single
snapshot of up to 32 private, opted-in opening retries. Each candidate
needs fresh live evidence. Optional `--config-file FILE`; no prompt or stdin.
Ordinary startup and Store opening remain inert.

- **`off`** is for opening retries. Those run on forks, without the Queue.
- **`read-only`** defaults to `read`; **`rw`** defaults to `read,edit`.
  For other native file sets, supply the original comma-separated
  **`--tools-allow`** list, including unused declarations. Use matching
  mode and root. Binary file reads need explicit `bread` consent.
  This authorizes [disclosure of the settled results](LLM-RETRY-RECOVERY.md#answer-after-settled-tools)
  to the same model for one answer on the original branch, not Tool execution.
  A new Tool request stops it. A missing or changed request, an unsettled
  edit or uncertain provider dispatch stays held. Never substitute `/retry`.
- **`--agent-continue-queue`** on one named Tool checkpoint also authorizes
  up to 32 subsequent model-only starts, one pending native Auto follow-up
  at a time. It pins unedited IDs and revisions before waiting. No successful
  checkpoint, no drain. A hold, changed order, ineligible item, failed Turn
  or limit stops this pass; inspect `/pending`. Without the flag nothing
  advances the Queue.

- By default, check each head once. A future wait, missing wait or completed
  operation starts nothing. A refusal on one Agent doesn't skip the rest.
- **`--agent-follow`** waits for known due times, including budget resets.
  It closes the owner between checks. Another terminal can inspect or
  [stop a wait](#inspect-and-queue-work-on-the-current-agent). A timer
  isn't a claim: each wake rechecks the same Store, Session, access, head,
  Turn and policy. If another owner still holds the Store, inspect and
  rerun explicitly. An earlier policy change doesn't advance the timer.
- For opening retries, only a new eligible wait on the just-attempted
  fork continues that chain. Use the printed fork ref to inspect it. Never follows a different
  prompt, delegated Agent, task occurrence or unknown dispatch.
- Progress goes to stderr, without streaming answers. Exit 0 includes
  no work due; a refusal, failure or incomplete Turn is nonzero.
  Ctrl-C exits 130; leaving a timer doesn't stop the saved wait.

## Limit chat starts in a saved Session

```toml
[[chat_budget]]
scope = "session"
attempts = 8
period = "daily"

[[chat_budget]]
scope = "workspace"
attempts = 100
period = "monthly"
```

The stock CLI supports **`attempts` only**, with an exclusive SQLite owner.
Count each journaled chat start, not each Turn or Queue entry. Later model
rounds, retries, failures, interruptions and even proven non-dispatch count.
Queuing text doesn't spend a start. A bound delivery reserves a slot
when it claims the Input. Run admission holds one slot until the first
start or settlement without one. This isn't a cap on auxiliary
calls or paid Tools.

The example limits each Session per UTC day and each Workspace per UTC
month. All matching hard ceilings apply together; zero blocks immediately.
For `scope = "project"`, use the saved absolute working directory as `id`,
not the Tool root. Accounting ignores redundant separators and `.` but
rejects `..` and doesn't resolve symlinks.

Mailbox inspection (`/pending`) requires Session ownership and Agent View.
Budget status also requires Submit. Check there or in standalone `/status`
for blocks and renewal. Only the execution owner sees starts used, held and available per
matching cap or default. A waiting Queue driver can recheck admission on
release or renewal. Neither resumes a partial Turn. See
[budget scope and limits](STATE.md#chat-attempt-budgets).

Each rule has one integer unit. Hard `tokens` or `usd_micros` (millionths
of a US dollar) limits require a [bounded SDK executor](SDK.md#bound-chat-spend-in-sqlite)
that can enforce and reserve a maximum per invocation. The CLI refuses
those rules rather than treating estimates or output caps as guarantees.

## Local tool grants and scheduling

`--tools-mode off|read-only|rw|full` sets the ceiling (default `off`).
Use `rw` instead of `workspace` and `full` instead of `trusted` in new
commands. The saved child mode labels have not changed. `--tools-allow`
narrows access; `--tools-root` sets the local root. See the
[tool catalog](TOOLS.md#current-native-tool-surface--shared-awdotlink-semantics)
and [filesystem argument changes](TOOLS.md#filesystem-conventions).

    aw --tools-mode read-only --tools-allow find,grep,read --output-print "Inspect"
    aw --tools-mode rw --tools-allow read,edit --output-print "Revise the title"
    aw --tools-mode full --tools-bash /absolute/path/bash --tools-parallel off --output-print "Run checks serially"

`--tools-parallel model` (default) allows explicit `parallel:true` on independent
direct reads and permitted shell calls. Writes remain barriers. Resource limits
never grant access. `--tools-bash` and `--tools-powershell` select trusted
executables, not sandboxes. On Unix, Agent Bash uses `--tools-bash`, `AW_BASH`, the packaged default, then `/bin/bash`, `/usr/bin/bash` or `/run/current-system/sw/bin/bash`. An invalid pin fails preflight; AW does not search the project, `PATH` or the user's interactive shell.

### Run Bash in a Linux sandbox

The full Linux CLI accepts an operator-selected Bash sandbox for interactive Agent and native Workspace sessions, a one-shot Turn, a local `aw agent` owner or standalone `aw web`. Give the profile an absolute path outside the workspace and mounted runtimes. Its file and parent directory must be private to the invoking user.

```sh
aw --ui-mode workspace --tools-mode full --tools-allow bash \
  --tools-root "$PWD" --tools-bash-sandbox "$PROFILE"

aw --output-print --tools-mode full --tools-allow bash \
  --tools-root "$PWD" --tools-bash-sandbox "$PROFILE" \
  "Run the repository check and put its output under build/"

aw web --web-allow-tools --tools-mode full --tools-allow bash \
  --tools-root "$PWD" --tools-bash-sandbox "$PROFILE"
```

Native [session terminals](TERMINALS.md#ownership-and-explicit-launch) follow that profile. Human host terminals require explicit confirmation to leave it. For a paired owner, use `aw agent --web-serve` with the same web and tool flags. The owner prepares the profile at startup and reuses it across Turns in that workspace. Private child Agents keep their other selected tools. A browser terminal requires its own grant and uses the host shell. Add `--web-approve-bash` to review each direct command on a private SQLite-backed web Turn. [Command review](BROWSER-WORKSPACE.md#approve-a-bash-command)

The JSON profile selects the native Bubblewrap launcher on the host, the Bash executable inside the sandbox, and the read-only runtime mounts. For example, the following layout assumes the operator has provided a runtime directory containing Bash and its dependencies. Add explicit mount entries for the loader and libraries at the paths the executable expects.

```json
{
  "launcher": "/srv/aw/bin/bwrap",
  "bash": "/runtime/bin/bash",
  "runtime": [{"source": "/srv/aw/runtime", "destination": "/runtime"}],
  "writable": ["build"]
}
```

Bash starts at `/workspace` with networking disabled. Writable entries name existing directories relative to the tool root. Omit `writable` for a read-only workspace. An explicit `"."` grants writes to the whole workspace. The profile takes precedence over the ambient `AW_BASH` default. Grant `batch` alongside `bash` to run Bash nodes under that same policy. Other granted tools retain their own permissions. [Rust host API and Linux checks](TOOLS.md#local-shell-containment)

#### Pin an isolated repository worker's initial checkout

On a full workspace-enabled Linux build, the same private Bash profile
can include `"initial_git_base": "<full commit object ID>"`. Provision a
canonical private standalone checkout at that detached commit before
starting the owner. AW verifies the local object store, exact index and
Git-normalized physical tree using the source restore verifier. Wrong
bases, linked worktrees, alternate/replacement objects, submodules,
hidden index entries and extra files (including ignored ones) are
refused. Use specific writable source/build directories; a writable
root or Git administration directory is refused. No checkout, fetch,
grant, or provider call is performed by this verification.

This is an initial operator bootstrap check, not a durable source
grant or a fence against external writers. The operator supplies an
independent checkout and trusted runtimes, excludes external writers
and hard-link/mount aliases, and selects all other tool permissions.
Only the selected Bash profile enforces these OS mounts. Other tools
retain their existing authority. The ordinary Agent owner retains
the prepared profile across its Turns; the check does not require a
clean tree after every edit.

Keep the original Session, Agent and request identities outside the
worker's writable roots. Reopen a dirty completed checkout with the
original Session under separately authorized inspection-only grants,
not by pretending it is a fresh clean worker. Recover the original
Turn and its journaled tool results, and compare the reobserved Git
Review digest. An interrupted execution requiring reconciliation
must not be resubmitted. See the [isolated repository fixture](../../examples/sdk-client/test_hosted_task.py).

Use `--tools-parallel`, `--tools-parallel-limit`, `--tools-parallel-read-limit` and `--tools-parallel-bash-limit` to configure concurrency. Optional specific ceilings inherit the shared limit; none can raise it. MCP, extension and subagent flags retain their own integration-specific namespaces. A model cannot enable disabled tools, gain credential/root authority, or turn a Bash Process effect into Read merely by requesting parallel:true.


---

Every read wave durably journals all intents before effects, rechecks account/source permission before dispatch and before output disclosure, holds results until completion and writes ToolFinished receipts in model proposal order. Failed/canceled waves disclose no partial results to the next model invocation and never auto-retry; completed but rejected writes/unknowns still require inspection. There are no detached Tokio tasks or implicit background workers.

## R7 versioned process extensions (2026-10-09)

Standard full and JSONL-minimal builds expose one typed CLI for independently compiled external extension tools/hooks, separate from MCP. A child process never starts from help, project files, inactive config or model text; explicit absolute host selection is mandatory.

    aw extension --extension-process box=/ABS/PATH/extension --output-json
    aw extension --extension-process box=/ABS/PATH/extension render box hello name=Alex
    aw --provider-profile llama --model-id MODEL --extension-process box=/ABS/PATH/extension --extension-allow box:echo --extension-hook box:prompt --output-print "Run extension"

To require a specific manifest, use the advertised name as the process ID: `--extension-process rust-hello=/ABS/PATH/extension --extension-pin rust-hello=v1`. Discovery, rendering and Agent attachment all refuse a different name or revision after `describe`, before using the offer. Without a pin, `box` remains a local alias. A pin checks the selected child’s metadata; it neither authenticates the executable nor grants a tool or hook.

AW rejects malformed Tool approvals, colliding selected model names, and malformed render arguments before starting the child. When attaching to an Agent, AW also checks selected Tool and Hook names against existing registrations and remaining capacity before starting any child in the batch. Only `describe` can establish what the child offers: an unadvertised selection or invalid manifest still fails after startup.

Each ABI 2 JSONL frame can use at most 256 KiB including its newline. Within a `describe` reply, the manifest itself can use at most 128 KiB of UTF-8 as sent, including whitespace inside the object. Envelope bytes count toward the frame limit, not the manifest limit.

For a peer implementing the separate ABI 3 definition manifest, `aw extension --extension-abi 3 --extension-process review=/ABS/PEER --extension-pin review=demo.1 --output-json` sends one `describe`. The selected ID must match even without a revision pin. The host checks every input and result schema offline, reports the offers, and releases the Process. This still starts trusted code. No definition is published; requested ports are data, not grants. The stock CLI does not render or attach ABI 3 members. An explicit Rust host can separately [bind Tools, gates and Views](SDK.md#bind-abi-3-tools-agent-gates-and-views-from-a-rust-host), Actions, Handler sets and typed declarations. For example, `event-counts.mts` advertises `events_read`; CLI discovery does not read a Store page. Likewise, `registered-tools.mts` advertises `tools_inspect` without inspecting any Agent’s Tools. This command does not install, invoke, activate or ACK definitions. There is no probe or retry using another ABI.

For a Node-hosted child, select the absolute Node executable and pass the script with `--extension-arg box=/ABS/PATH/hello.mts`. See the [TypeScript/JavaScript SDK and examples](../../examples/process-extension-ts/README.md), including `notes.mts` for inspecting a mixed Event, State and Handler offer under ABI 3. No State value or Handler receipt is created by inspection.

The C11, Rust and TypeScript examples use process protocol v2 over newline-delimited JSON on stdin/stdout. Each `--extension-arg box=LITERAL` supplies one literal argument to the child. Process startup clears environment and child stderr. The C11 and Rust executable SDK examples run independently of aw's linked APIs. Discovery lists metadata but creates **no** tool or hook grant. Host --extension-allow approves an exact advertised ext__box__TOOL with SourceKind::Extension Unknown effect; --extension-hook separately approves advertised `prompt`, `tool.call` or `tool.result` gates. Both use the current Agent and its journal-before-effect/no-replay safety. Hook vetoes and process crashes fail closed. The executable has the OS user's rights unless independently sandboxed; aw does **not** claim process OS confinement, arbitrary extension provider adapters or full aw plugin parity.

## R6 explicit MCP data commands (2026-10-09)

Both standard full and JSONL-minimal native binaries add typed commands for currently selected MCP endpoints. The prompts listing exposes required/optional argument names in JSON and plain terminal output. No server is started or contacted without --mcp-stdio/--mcp-http/--mcp-sse; --output-json belongs before the selected MCP data subcommand.

    aw mcp --mcp-http box=http://127.0.0.1:8000/mcp prompts --help
    aw mcp --mcp-http box=http://127.0.0.1:8000/mcp --output-json resources
    aw mcp --mcp-http box=http://127.0.0.1:8000/mcp templates
    aw mcp --mcp-http box=http://127.0.0.1:8000/mcp prompt box review path=src/lib.rs
    aw mcp --mcp-http box=http://127.0.0.1:8000/mcp read box test://docs/report
    aw mcp --mcp-http box=http://127.0.0.1:8000/mcp read-template box entry id=report
    aw mcp --mcp-http box=http://127.0.0.1:8000/mcp watch box --mcp-resource test://docs/report --mcp-seconds 3

Only a current host-selected --mcp-resource-allow box:test://docs/report registers the model tool mcp__box__resource_read; this uses R5 SourceKind::Mcp exact grants and Unknown-effect journal. Merely listing a resource or prompting the Agent to look it up grants no authority. Changed resource/tool revisions invalidate tool uses until reconnect/regrant. All remote text remains untrusted data, never an implicit instruction or context. No passive background watch or model action from notifications (only an explicitly granted active Agent keeps its negotiated source change stream), templates level-1 only, and no binary resource decoding.

## Feature cuts

One typed Clap tree owns root/nested help, feature-gated roles and dispatch. Consult `aw cli schema` or command-specific `--help` for the exact supported options; copied historical spellings do not imply aliases.



## Lightweight local build

The local, Rust-idiomatic minimal feature is a separate compile-time closure. It retains the shared Agent loop, provider/TUI/tool code and uses the existing single-owner JSONL SessionCursor/TurnJournal instead of SQLite:

```sh
cargo build --locked --no-default-features --features minimal -p aw-cli --bin aw
aw --model-id MODEL --provider-profile PROFILE --output-print "prompt"  # after building this binary
aw --session-list
aw --session-resume
aw --session-id js_EXACT_ID
aw --state-memory-only                              # deliberately memory-only
```

Bare `--no-default-features` remains memory-only. The full default remains unchanged. Cargo features are additive, so `--no-default-features` is required alongside `--features minimal` to omit the full product. In the lightweight build, `--state-dir` changes the JSONL root; `/new` creates a new file-backed Session, `/resume ID` switches after compatibility checks, `/sessions` lists, `/title TITLE` changes title, and `/acknowledge INSPECTION_NOTE` records explicit inspection of unresolved effects. `--state-memory-only` cannot be combined with saved-Session selection.

Both minimal and full (`--state-backend jsonl`) check other logs owned by
the same caller before creating or activating a JSONL Session. Unresolved
work at the same tool root blocks a sibling. Select the original Session
by ID to inspect the effect or apply a settled summary without paying again.
Listing a Session does not clear it for execution.

Reduced builds omit full-product services; they still use the same Agent and current provider/tool protocols. An API-key adapter does not imply consumer subscription sign-in. Further parity or platform claims require their own tests.

### Choose a provider

- `aw --provider-list-profiles` lists saved profiles and built-in endpoints offline.
  Choose a [preset and key reference](../../crates/aw-providers/README.md#choose-a-provider)
  in first-run setup, [Connections](#manage-connections) or local web Settings.
  The full build accepts a masked key directly. Use a model ID available to that account.
- `aw --provider-profile moonshot --model-id MODEL --tools-mode read-only "Explain this repository"`
  uses Chat Completions. Choose `moonshot-anthropic` for Messages.
  A model name never selects another API, plan, endpoint or key.
- `aw --provider-kind azure --provider-base-url https://RESOURCE.openai.azure.com --auth-api-key-env AZURE_API_KEY --model-id DEPLOYMENT --output-print "Hello"`
  uses the deployment name directly. No shared resource default or automatic deployment listing.
- Changing API kind or specifying a base URL clears inherited credentials.
  Only pass an environment-variable name to `--auth-api-key-env`.
  With the same API kind, a new URL keeps the dialect and
  [unmanaged generation defaults](../../crates/aw-providers/README.md#choose-a-request-dialect),
  not the previous model list or its per-model rules. Specify `--model-id`.
  `zerogravity`, `hyperbolic`, `mira` and `perplexity` require `--tools-mode off` and no tool history.

### Native Anthropic API key setup (R3a)

A built-in `anthropic` profile selects the native Anthropic Messages API. Paste the API key in Connections (full build), set `ANTHROPIC_API_KEY` in the executor environment or use a versioned provider account. Then run `aw --provider-profile anthropic --model-id MODEL --output-print "Hello"`. The first-run wizard also offers Claude API (Anthropic). Explicit `--provider-base-url` override clears the default credential reference for safety; supply `--auth-api-key-env ANTHROPIC_API_KEY` again to retain the intended account. Use adaptive effort or an explicit [manual thinking budget](../../crates/aw-providers/README.md#choose-a-request-dialect) on a model that supports it. Subscription OAuth is separate. Tool grants are still explicitly controlled with `--tools-mode` and optional `--tools-allow`, and no implicit model/account reroute is performed.

### Native Gemini API key and model-scoped request path (R3b)

For Google AI Studio, paste a key in Connections (full build) or set the `gemini` preset’s `GEMINI_API_KEY` environment variable; full-build `aw provider-account create --provider-kind gemini` may instead use the existing versioned SecretStore. Use `aw --provider-profile gemini --model-id gemini-3.8-flash --output-print "Hello"` to call native `/v1beta/models/<model>:streamGenerateContent?alt=sse` with `x-goog-api-key` (never Bearer or URL key). Deliberate `--provider-base-url` changes clear a default key reference: provide `--auth-api-key-env GEMINI_API_KEY` again only after confirming the new destination. The first-run wizard offers Gemini API (Google). Tool outputs require explicit current `--tools-mode` and optional `--tools-allow`; signed Gemini function-call continuation is deliberately not stored in ordinary Session JSONL. See [Gemini 2.5 thinking budgets](../../crates/aw-providers/README.md#choose-a-request-dialect). Interactions API, Vertex credentials, production account compatibility and billing are outside R3b.

### Model policy and discovery scopes

**No policy is required.** Use your provider as usual. To set one personal
preference, add `model_policy.user.all.defaults.max_tokens = 2048` at the
top of your [config file](../../examples/config.toml), before any tables.
For Session defaults use `--model-max-tokens 1024` or `--model-policy` below.

The [resolver](../../crates/aw-providers/README.md#layer-model-settings)
uses the current principal and exact working directory. SQLite also
resolves the selected Domain and Workspace to IDs. Model inspection accepts
`--model-organization ID`, `--model-workspace ID` and `--model-project DIR`
to preview a scope without activating it or granting membership.

```sh
aw model list --provider-profile work --model-policy '{"include":["writer"]}'
aw model show writer --provider-profile work --model-workspace ID --output-json
aw --provider-profile work --model-policy '{"max_tokens":1024}'
aw --provider-profile work --state-memory-only --output-print \
  --model-request '{"max_tokens":768}' 'Explain this change'
```

In Full and lightweight builds, `--model-request` applies to one local memory-only prompt and
its tool follow-ups. It takes [generation settings](SDK.md#override-one-request)
only. It cannot change the model, account, grants or compaction. A writer
list must allow `request`; allowing `session` alone is insufficient.
A known local context limit applies even without discovery. For example,
with `context_tokens = 512`, a request for 513 fails before dispatch.
A cached limit of 256 applies only if you select that snapshot.
Local `--state-memory-only --output-print` also checks the selected
model without `--model-request`. An invalid Gemini path such as
`models/models/writer` fails before a Turn starts. In JSONL the error
is `invalid_configuration` with `needs_inspection: false`.

The profile and Session policy must be valid before a request can
override them. For example, Flash-Lite rejects a Session thinking
budget of 128 even if the request asks for 512. With local memory-only
print and `--output-format jsonl`, a profile selection or model policy
failure returns exit 2 and one `error` frame. Invalid saved settings
and a missing model fail before activation with `needs_inspection: false`.
Listing one ID under `models` does not select it. A policy exclusion or
incompatible account or Agent selection returns `denied`. Errors after
activation can still require inspection. Argument syntax errors remain
CLI diagnostics.

Add `--model-require-snapshot` with or without `--model-request` to require
a fresh [cached observation](SDK.md#require-a-model-snapshot) for this exact
model and credential. Select the profile and model as usual. The flag never
refreshes, changes a limit or selects a fallback. If the entry is missing
or stale, inspect the connection before explicitly requesting a refresh.

```sh
aw model refresh --provider-profile work              # explicit catalog request
aw --provider-profile work --model-id writer --state-memory-only --output-print \
  --model-require-snapshot --model-request '{"max_tokens":768}' 'Explain this change'
```

In the local Agent:

- `/models` lists in-scope candidates offline. Setup, listings and
  completion skip IDs that do not fit a Gemini model path or Azure
  deployment name. `/models refresh` explicitly requests this provider's
  catalog, if supported and allowed.
- `/model-policy` and `aw model show` explain sources, limits, permitted
  writers and inactive personal preferences. Saved preferences are not
  deleted when unavailable; an explicit disallowed override fails.
- `/model-policy {"temperature":0.2}` **replaces** the live override.
  For just one model use `/model-policy {"models":{"writer":{"temperature":0.2}}}`.
  Use either settings shorthand or a complete policy, not a mixture.
  `/model-policy default` clears the override and restores inherited values.
  `/think` edits the current model's Session preference. Use `/model` to
  explicitly select a different model. Local and Workspace `/model`
  check the exact ID against policy and model-specific settings before
  switching. Memory-only RPC `set_model` also requires the ID to be
  listed by the selected profile. Listing alone does not authorize use.
  If a server account replaces the profile's same-named personal account,
  `/model` must use its grants. It cannot restore the personal provider.
- Changes do not spend, rewrite the profile or edit a frozen harness.
  A local runtime rebuild keeps public history, not private continuation
  items. If the memory-only Agent is bound to its Job runtime, a
  rebuild that would transfer that history is refused. The original
  Agent and Job owner stay active. Overrides end with this Session.
  No remote RPC policy editor.

### R4 shared provider/model catalog (2026-10-09)

Both std full and std JSONL-minimal builds expose the same typed aw model namespace:

```sh
aw model list --provider-profile gemini               # offline; no API call
aw model show gemini-3.8-flash --provider-profile gemini
aw model refresh --provider-profile anthropic         # explicit network
aw model endpoints AUTHOR/MODEL --provider-profile openrouter --output-json  # public variants
aw model list --provider-profile gemini --model-refresh      # explicit network
aw model price set gemini-3.8-flash --provider-profile gemini --model-input-usd-per-mtok 0.5 --model-output-usd-per-mtok 3
aw model price estimate gemini-3.8-flash --provider-profile gemini --model-input-tokens 1000 --model-output-tokens 1000 --model-reported-usd 0.0036 --output-json
aw model price remove gemini-3.8-flash --provider-profile gemini
```

- [Dialects and native options](../../crates/aw-providers/README.md#choose-a-request-dialect)
  are connection settings. Use `model_options."<id>"` for exact overrides.
  When overriding the provider URL to a different destination, select
  `--model-id` and any required key reference again. Settings shows the
  saved default model's local limits; **Inspect cached
  model** verifies matching local metadata without contacting the provider.
- `model show --output-json` exposes `selection.info` (source facts),
  `local` (request settings and local ceilings), `projected` (corrected
  capabilities under ceilings), `policy_sources`, `pricing`, `fetched_at` and
  `fresh` (null without a discovery observation). Model cache v2 uses
  a separate file. Refresh explicitly; old prices keep their scope.
- Refresh saves validated provider observations **before** applying
  local settings to the list. If a configuration error says
  `model catalog saved`, the list failed but the new limits are
  available. Use `aw model show MODEL` to inspect one compatible
  model offline. Invalid discovery data does not replace the cache.
- `model endpoints` is an independent public lookup, not part of refresh.
  It accepts one OpenRouter author/model, sends no inference key, and
  neither caches nor selects the advertised serving variants.

`--model-price-scope connection` (default) writes only the selected name.
Lookup: named override → shared endpoint override → reported model rate.
Each rate replaces the whole card; a missing cache price is not borrowed.
Existing overrides keep their original endpoint and credential scope.
Use `--model-price-scope endpoint` to inspect or change that layer across
names. Removing a named override reveals lower layers, not necessarily
an unknown price. Renaming a connection does not move its rates.

A manual `catalog` hides discovery metadata and reported prices, not
saved overrides. With `model show`, `selection.fresh` describes the
model observation. With `model price estimate`, `fresh` describes the
selected quote and is null for user prices.

For an allowed, unlisted ID with a saved rate, `model price show`
can display that rate even when the connection's generation defaults
are incompatible. Check `selection.pricing` and `selection.info.origin`
(`unlisted`). In this price-only result, `local`, `projected`,
`policy_sources`, observation time, freshness and `policy` are null.
The price does not add the ID to `model show` or enable generation.

For `model price estimate`, supply **disjoint** quantities for one request:

- Exclude reads, writes and reasoning from ordinary input/output. Supply
  `--model-cache-read-tokens`, `--model-cache-write-tokens`,
  `--model-cache-write-1h-tokens` (additional, not part of ordinary writes)
  and `--model-reasoning-tokens` separately. Use `--model-input-images`
  for a count of images, not image tokens, and `--model-web-searches`
  for billed searches, not tool calls. Optional counts default to zero.
- The example above estimates 3,500 microUSD at the supplied rates.
  `--model-reported-usd` is a caller-supplied amount, not an invoice lookup.
  The signed difference (supplied minus estimated) is the decimal string
  `comparison.reported_minus_estimated_pico_usd` in trillionths of USD.
- Inspect `coverage.lines`, `coverage.gaps` and `coverage.subtotal_pico_usd`.
  Missing or inapplicable prices, stale discovery and unsupported terms
  leave `estimated_micro_usd` and `comparison` null. Explicit zero is valid.
  AW sums exact trillionths of USD before rounding. On `overflow`,
  representable line amounts remain visible but the subtotal,
  estimate and comparison are null.
  Conditional prices use the current evaluation time, not a historical bill.

[Per-connection and per-model declarations](../../examples/config.toml)
constrain tools, prompt modalities and explicit requests for active thinking.
Context limits are descriptive. Editing a declaration cannot grant a model,
enable a missing encoder or make the provider accept a request. A cached
claim is informational; it does not change an active Agent.

Bundled reference IDs are informational and only shown on their official built-in endpoints. Configured models, discovered model metadata and user-priced overrides have explicit source labels. Listing a model does not authorize account/model execution or verify model availability, price, quota or invoice. Provider discovery is bounded and accepts no model-provider fallback: Anthropic after_id, Gemini pageToken, and OpenAI/Ollama native endpoints share one cache source with first-run onboarding. A fresh cache expires after 24h; stale/offline catalog remains readable, only explicit refresh updates the model cache. Metadata and user price cache files are private, salt-credential-scoped, endpoint-bound and atomically written. Changed/missing selected API keys cannot inherit cached models or rates; no unsalted API-key hash or raw credential is persisted. Full OAuth plan discovery remains through its separate supported account authority. No background polling or hidden key refresh occurs.

### R5a explicit MCP tools (2026-10-09)

Both standard full and JSONL-minimal aw binaries now support MCP tool calls through the single Agent executor and the official rmcp Rust SDK. MCP servers are **never** started or discovered without explicit flags. Preview advertised names with aw mcp first, without a model, grant or tool call:

    aw mcp --mcp-stdio files=/absolute/path/to/server --mcp-arg files=/absolute/path/to/script
    aw mcp --mcp-http files=https://mcp.example.com/mcp --mcp-auth-env files=FILES_MCP_TOKEN

Then explicitly grant one server tool when starting a native single-user Agent:

    aw --provider-profile ollama --model-id MODEL --mcp-stdio files=/absolute/path/to/server --mcp-allow files:read --output-print "Read that resource"
    aw --provider-profile llama --model-id MODEL --mcp-http files=http://127.0.0.1:8000/mcp --mcp-allow files:read --output-print "Read"

Names are namespaced as mcp__files__read, never inherited from built-in read grants. --mcp-arg files=ARG is a repeatable literal argument, not a shell; --mcp-pass-env files=ENV_NAME forwards an explicitly allowed environment variable to the child. The child starts with a clear environment. --mcp-auth-env and --mcp-ca-file reference explicit HTTP bearer and optional bounded HTTPS PEM trust bundle, respectively. External URL userinfo/query/fragment, remote HTTP without TLS, unknown grants and incomplete JSON Schema are refused. All remote effect hints are untrusted/Unknown, and tool arguments are validated locally before dispatch. No automatic restart/tool replay on uncertain external effects.

The source/client supports modern MCP 2026-07-28, initialized Streamable HTTP MCP 2025-11-25 and explicit legacy HTTP+SSE. On a Linux owner, add `--server-control-child-mcp CREATE_KEY` with the `agents.create` socket write to offer the explicitly granted MCP tools to that private child. The parent and other children keep their own grants. The owner opens the transport at startup and retires it when the original Session binding ends. [Select the tools through Rust or MCP](../../examples/sdk-client/README.md#give-one-child-an-external-mcp-tool)

### R5b opt-in legacy MCP 2024 HTTP+SSE (2026-10-09)

Both full and std JSONL-minimal native binaries now support the deprecated MCP 2024-11-05 two-endpoint SSE transport. It is an explicit choice with --mcp-sse, not an automatic fallback from --mcp-http. The user supplies the SSE GET URL; the server must announce a same-origin POST URL in its first endpoint event. MCP discovery, exact grants, bounded JSON Schema and tool effects use the R5a official rmcp client and one Agent/journal.

    aw mcp --mcp-sse old=http://127.0.0.1:8000/sse
    aw --provider-profile ollama --model-id MODEL --mcp-sse old=http://127.0.0.1:8000/sse --mcp-allow old:read --output-print "Read via legacy MCP"

Remote servers require verified HTTPS; --mcp-auth-env old=ENV_NAME references an explicit bearer, and --mcp-ca-file old=/ABS/CA.pem supplies an optional bounded HTTPS trust bundle. The selected bearer reaches only the original SSE origin and a POST endpoint passing exact scheme/hostname/port matching. Server readOnlyHint creates no permission. Malformed/missing endpoints and stream failures return errors, with no reconnect/uncertain-effect replay. No no_std dependency is added.

## Current native mode grammar (Phase 54 foundation + post-Phase59 command hardening)

### Native terminal modes

Application mode and Agent presentation are independent:

```text
aw [--ui-mode agent|workspace] [--tui-mode fullscreen|compat] [RUN OPTIONS] [PROMPT...]

aw workspace                 # open full native Workspace
aw w                         # alias for aw workspace
aw workspace open NAME       # explicit named Workspace
aw workspace list|create|show|archive|writer-* ...
```

`--ui-mode` defaults to `agent`. The Agent presentation defaults to `[ui].tui_mode`
(`fullscreen` if absent). An explicit CLI mode overrides that choice at startup.

- **Fullscreen** uses the alternate buffer. `PgUp`/`PgDn` or the wheel read the
  transcript. `End` returns to live output when scrolled up. Resize keeps the
  reading position and draft. `/` opens completion; `F1` opens the palette.
  Long command output opens in a transient reader: `/` to find, `n`/`N` to
  move between matches, `Esc` to close. It is not added to the conversation.
- **Compat** is line-oriented, without an alternate screen, cursor-position
  queries or a redrawable transcript. Enter submits, Backspace edits, Ctrl+U
  or Ctrl+C clears the line and Ctrl+D on an empty line exits. Use `/model`,
  `/profile`, `/resume ID` or `/tui fullscreen` rather than graphical pickers.
- `/tui` shows the Agent mode. `/tui fullscreen` and `/tui compat` change it.
  Saved `inline` and `scrollback` modes and explicit CLI or `/tui` selections
  still work as legacy modes. They are not auto-migrated or in the Settings cycle.
  Both reserve space on the primary screen without painting over shell history.
- In graphical composers, `/` lists commands for the current view. `↑` and `↓`
  scroll and wrap through all matches; `Tab` completes the highlighted command.
  `[ui].autocomplete_max_visible` limits visible rows, not matches. A counter
  shows the selection’s position when the list overflows and space permits.
- Type a space after a command to see its choices. For example, `/mo` then
  `Tab` opens `/model `; type part of an ID to narrow it. `/think ` lists
  effort levels. `Tab` or a Workspace click fills the draft. `↑`/`↓` then
  `Enter` submits a selected value. Otherwise Enter keeps your typed argument.
- `/model ` uses the current profile’s offline catalog. Listing models makes
  no provider request; `/models refresh` is explicit. Profiles, themes, TUI
  modes, compaction methods, saved Sessions, branches and approved project
  resources are suggested where supported and available. Free-form text,
  paths and JSON remain manual.
- `/help` and `/keymap` use the UI palette for commands and shortcuts.
  `aw --help` highlights sections, options and arguments. Redirected help is
  plain text; set `NO_COLOR=1` to disable automatic coloring.
- `/workspace` or `/tui workspace` opens [Workspace](WORKSPACE.md) on the same
  Host. Use `/files`, `/git`, `/activity` or `/dashboard` for a specific view.
  `/minimal` returns to Agent. Minimal builds have no Workspace.
- `/sessions` opens the SQLite session tree; JSONL keeps its file listing.
  In Workspace, `Alt+E` focuses the sidebar. Select a title to fold it, a
  branch to open it, or `t` for List. `F1 → Archive` opens the separate archive.
- `/center` or Workspace `Ctrl+K C` opens Command Center (List, Board, Watch).
  `/automations` opens schedule rules and tagged session history;
  `/machines` groups available views by target. `Tab` switches pages,
  `←/→` switches views, and `Esc` returns to the workspace.
- To browse before choosing a model, run `aw w` in a directory. **Enter**
  previews a file; `Alt+E` focuses the sidebar and `Alt+W` the main view.
  Browsing and an empty `/resume` do not create a Session database. Sending
  without a configured model opens Connections. The draft stays unsent until
  you explicitly submit it again. Workspace and `--output-print` cannot be
  combined.

On a clean final exit after a foreground prompt, `AW_TUI_RETURN` controls what
is appended to the invoking shell:

- `summary` (local default): outcome, optionally a whole short answer and an
  exact resume command if available and it fits. At most four rows at exit
  width. No extra inference. Compat doesn't repeat its answer. Custom state
  or configuration paths suppress the suggested command.
- `status` (default with `SSH_CONNECTION`): no answer or Session identifiers.
- `silent`: nothing. Use for private work. Short answers can contain sensitive
  information; summary filtering is not a redaction guarantee.

Opening and closing without a prompt, switching views, resizing and unwinding
an error do not produce a receipt. Print, JSONL and RPC output are separate.

## Phase 61 / 66 skill registry and portable bundles

The persistent local catalog is managed through one typed resource surface:

```text
aw skill list
aw skill show NAME
aw skill add NAME PATH [--skill-description TEXT] [--skill-replace]
aw skill remove NAME
aw skill export NAME OUTPUT [--skill-replace]
aw skill verify BUNDLE
aw skill install BUNDLE [--skill-replace]    # `import` alias
aw skill update BUNDLE
```

Registry/install presence never activates a skill. Runtime activation remains explicit with `--agent-skill NAME` for a registered entry or `--agent-skill NAME=PATH` for a one-run source. Phase-66 bundles contain UTF-8 instruction text only, carry a deterministic SHA-256 integrity digest, install to content-addressed managed local files, and do not contain scripts/WASM/tool grants/provider credentials. The digest is integrity metadata, not a publisher signature. Post-Phase68 hardening resolves relative explicit config paths once before managed installation and serializes no-replace bundle export. All native/web/skill config mutations now share one locked three-way merge authority: unrelated concurrent changes are preserved and stale same-field edits conflict instead of being silently overwritten.

## Phase 67 governed schedules

In native Workspace, `/automations` → **Rules** → **Enter** reviews a pause
or resume. **Y** applies that change only; **Esc** cancels. The rule definition
is immutable. This does not run due occurrences or cancel existing work.

In the native UI, find conversations started by your scheduled Agent tasks
with [`#automation`](WORKSPACE.md#finding-automated-work) in F1 or the resume
picker. Use `aw schedule occurrences` for trigger history, including occurrences
that never started a conversation.

```text
aw schedule define NAME --schedule-binding BINDING --schedule-every-seconds N \
                 [--schedule-delay-seconds N] [--schedule-overlap serial|skip] [INPUT...]
aw schedule list
aw schedule show SCHEDULE
aw schedule pause SCHEDULE --schedule-expected-generation N
aw schedule resume SCHEDULE --schedule-expected-generation N
aw schedule occurrences SCHEDULE
aw schedule run-due [--schedule-limit N] [normal provider/tool/target options]
```

Schedules are bounded interval triggers over an already-authorized **active caller-owned user-scoped task pipeline binding**. `run-due` drives one occurrence by default. Use `--schedule-limit 1..64` for up to one occurrence per distinct schedule at a fixed cutoff. A verified pre-intent limit yields to independent work, then returns the limit. The command prints each pipeline result separately, holding SQLite's exclusive `owner.lock` from claim through settlement. Claims use durable store-process identities, survive owner restart, and reconcile an already-committed run by the reserved deterministic `sched:<schedule>:<occurrence>` request ID. Manual pipeline runs cannot use the `sched:` namespace. Pause prevents an unadmitted orphan claim from running; resume restarts cadence when its due time was missed. Long active downtime coalesces to at most one catch-up occurrence, so there is no silent burst backfill. No cron parser, arbitrary scheduled prompt, shell/webhook trigger, model-authored schedule, Session-scoped schedule or hidden scheduler/provider loop exists.

If `aw schedule occurrences SCHEDULE` shows `admitted` with reason
`limit before first Agent intent`, address the limit and invoke
`aw schedule run-due` again. An [eligible run](STATE.md#scheduled-pipeline-handoff)
keeps its occurrence, completed checks and transforms, and cadence.
An earlier claim or another schedule already due when this run stopped
can go first. If the run expires, the driver can close it as failed at
the next interval; it never restarts that occurrence. A bare `admitted`
row, owner loss, hold or cancellation doesn't authorize another dispatch.
Neither reopening nor budget renewal runs it.

## Phase 60 explicit named skills

Skills are explicit named UTF-8 instruction resources, not tools or executable plugins. Select them per run with repeatable `--agent-skill NAME=PATH`. aw loads only the exact paths named by the user, permits at most 16 skills, bounds each file to 64 KiB, rejects duplicate names/exact paths, and keeps the existing 128 KiB combined system/instructions/skills ceiling. No `SKILL.md`, project, config-directory or render-time discovery occurs.

The provider-bound system envelope contains the selected **skill name and contents**, but never the local source path. The local `[Skills]` header shows `NAME · PATH · N B` provenance through the shared Phase-59 resource summary. Selecting a skill changes system instructions, so an existing saved Session will reject a changed skill set under the existing “saved system instructions differ; start a new session” binding rule.

## Phase 55 terminal exit semantics

Fullscreen and the legacy interactive Agent modes use a bounded idle double-Ctrl+C contract. With an idle/empty editor, the first Ctrl+C arms a one-second quit window and shows `Ctrl+C again to quit`; the second press inside that window exits cleanly through the typed run-loop outcome. A delayed second press re-arms instead of exiting. Ctrl+C while a model/tool turn is live remains cooperative cancellation, and embedded Workspace terminal Ctrl+C remains owned by the child PTY.

`/quit`, double Ctrl+C, normal errors, Rust panic unwinding and catchable Unix SIGHUP/SIGTERM/SIGQUIT all use the shared native terminal restore seam. This restores raw mode/cursor/paste/mouse/alternate-screen state best-effort before returning control. SIGKILL/power-loss restoration is not claimable.

Workspace keeps Alt+1..9 positional selection but no longer renders numbered tab/navigator prefixes or an `Explorer` pane title.

## Legacy Agent flow and Scrollback exit

`--tui-mode=inline` and `--tui-mode=scrollback` now use natural vertical flow: short Agent content is followed immediately by status/transient rows and the composer, with unused terminal rows below; after content fills the terminal the composer remains bottom-pinned while history scrolls above. Fullscreen retains full-screen ownership. The stock Agent status row is below the composer; custom layouts remain configurable.

In Scrollback mode `/quit` is committed visibly before the transient inline viewport is collapsed, so the invoking shell resumes immediately after aw's final committed line. Idle double Ctrl+C still exits without inventing a prompt. All terminal-mode restoration continues through the shared Phase-55 terminal lifecycle.

## 1. CLI principle

The CLI follows one rule:

> **The top level runs work. Resource nouns manage durable objects. Flags refine execution.**

The executable is always a single binary: `aw`.

### 1.1 Phase-36 parser architecture

The public CLI is one typed Clap tree. `Cli` owns the root run path plus `TopCommand`; resource modules expose reusable typed `Subcommand` enums and receive already parsed values. `attach`, `team`, and `device` are also root-tree nodes rather than separate argv reparsers.

Role-specific parser groups (`ProviderCliArgs`, `ToolCliArgs`, target/web/owner/open groups) compose into one internal `RunArgs`, so help stays relevant without forking runtime semantics. There is no `nested_argv`, `parse_canonical_args`, or manual `std::env::args_os()` command dispatch.

Help/parsing is side-effect free: it does not open the store, create/migrate state, read provider secrets, open listeners, start Git/PTY resources, or invoke a provider.

```text
aw [RUN OPTIONS] [PROMPT...]

aw workspace <VERB> ...
aw project   list ...
aw agent     list|get ...
aw session   <VERB> ...
aw domain    <VERB> ...
aw machine   <VERB> ...
aw fleet     <VERB> ...
aw identity  <VERB> ...
aw context   <VERB> ...
aw auth      <VERB> ...
aw provider-account <VERB> ...
aw net       <VERB> ...

aw attach    [OPTIONS]
aw team      <VERB> ...
aw device    <VERB> ...        # advanced personal-inference operations
aw agent     [OPTIONS]
aw web       [OPTIONS]
```

Do not encode first-class resource operations as mode flags. For example:

```text
canonical:   aw workspace open aw-dev
not:         aw --workspace          # historical UI-mode spelling only
```

At the same time, `--workspace-id NAME` remains a valid **run-selection flag** for the default top-level agent action:

```text
aw --workspace-id aw-dev "fix the failing parser test"
```

That means “run this prompt in Workspace `aw-dev`”; it does not mean “open the Workspace UI.”

## 2. The default command is an immediate agent run

The most important path stays minimal:

```bash
aw
```

opens/continues the ordinary interactive agent using defaults.

Supplying positional text immediately creates/continues the applicable durable Session and submits it:

```bash
aw "fix the failing parser test"
aw fix the failing parser test
```

All remaining positional words are treated as the prompt after global/run-option parsing. If a prompt starts with a reserved subcommand or `-`, use conventional `--`:

```bash
aw -- workspace allocation is leaking memory
aw -- "-O3 causes this test to fail"
```

### 2.1 Default resolution

With no overrides, an immediate run resolves approximately:

```text
Domain       current/default Domain
Workspace    local
On           Workspace default/local Machine
Profile      user/default execution profile
Session      create or continue according to normal interactive behavior
Persistence  durable unless explicitly memory-only
```

`local` is the reserved default HostedWorkspace on every AwNode.

## 3. Run-selection flags

The canonical run flags are:

| Flag | Meaning |
|---|---|
| `-w, --workspace-id NAME` | Select the Workspace that owns the Session/run. |
| `--domain-id NAME` | Select a Domain when needed for disambiguation or deliberate context change. |
| `--workspace-target TARGET` | Select an implemented execution/view target. Remote targets still require their explicit current Machine/Domain/AwNet authority. |
| `-p, --provider-profile NAME` | Apply a saved execution profile. |
| `-m, --model-id MODEL` | Override the selected profile/default model. |
| `-a, --account-id ACCOUNT` | Override the permitted provider account. |
| `--tools-mode MODE` | Override the local filesystem/shell tool grant/profile for this run. |
| `--subagent-enabled` | Explicitly permit bounded durable child-Agent inference through the canonical `agent` tool. Separate from local file-tool grants. |
| `--subagent-execution MODE` | With `--subagent-enabled` on the native SQLite CLI, grant a [placement](#session-execution). First value is the default; repeat to expose only granted choices to the model. |
| `--subagent-tools MODE` | Host-selected child file tools: `off` (default), `read-only`, or `rw`; non-off requires `--subagent-enabled` and an isolated clean Git worktree. `full` is rejected for children. |
| `--subagent-max-created N` | Root-turn child-allocation cap; default 32, hard max 32. |
| `--subagent-max-active N` | Root-turn concurrent child cap; default 4, hard max 4 and cannot exceed max-created. |
| `--subagent-max-model-attempts N` | Root-turn child provider-attempt cap; default 64, hard max 256. |
| `--subagent-max-depth N` | Recursive child depth; default 1 preserves non-recursive behavior, hard max 4. Descendants share the same root envelope. |
| `--subagent-route ROUTE` | Optional actor-owned immutable routing strategy for child workers; strategy role must be `worker`. No flag preserves exact parent-model inheritance. |
| `--subagent-route-revision REV` | Optional exact immutable child-route revision; requires `--subagent-route`. |
| `--subagent-deadline-secs N` | Root delegation deadline from first child allocation; default 3600, hard max 86400. |
| `--agent-ref AGENT_REF` | [Start one existing local SQLite Agent](#start-a-local-agent-by-ref) in the full binary. |
| `--agent-recover-due` | [Try one due retry at startup](#try-one-due-retry-at-startup) with `--agent-ref` and explicit `--tools-mode off`. May incur a charge. |
| `--session-id ID` | Select saved history by ID for JSONL or private recovery. |
| `--session-branch ID_OR_NAME` | Select a branch within an existing Session. |
| `--output-print` | Run non-interactively and print the result. |
| `--output-json` | Request machine-readable output/events where supported. |
| `--state-memory-only` | Explicit memory-only compatibility/development mode; never the default. |

Examples:

```bash
aw --workspace-id aw-dev "fix the failing tests"
aw -w aw-dev --workspace-target pvl-x2 "inspect the ROCm failure"
aw -p coding "implement the parser"
aw -p coding -m qwen3.5 "implement the parser"
aw --agent-ref AGENT_REF "continue with the implementation"
aw --subagent-enabled "delegate bounded research when useful"
aw --subagent-enabled --subagent-tools rw "delegate an isolated edit when useful"
aw --subagent-enabled --subagent-route worker-route "delegate to permitted worker targets"
```

### 3.1 Profile semantics

A **profile** names one provider connection. Give each listener or account
its own name in `$XDG_CONFIG_HOME/abird/aw/config.toml` (default
`~/.config/abird/aw/config.toml`) or the file selected by `--config-file`.
For example, two Ollama servers can offer exactly the same model:

```toml
[profiles.desk]
kind = "ollama"
base_url = "http://127.0.0.1:11434"
model = "qwen3.5"

[profiles.lab]
kind = "ollama"
base_url = "http://127.0.0.1:11435"
model = "qwen3.5"
```

`aw --provider-profile lab --tools-mode off --output-print "Hello"` selects
port 11435. For a new local session, `--provider-profile` overrides
`default_profile`; the built-in fallback name is `ollama`. A saved name
takes precedence over a preset. Resuming a saved Agent respects its binding.
A profile is not an identity or a grant. See [local and cloud connections](../../crates/aw-providers/README.md#connect-local-runtimes).

Provider account, payer, credential custody and inference executor remain independent of Workspace/Machine selection. `--workspace-target pvl-x2` never silently changes the model account or payer.

### 3.2 Durable shared provider accounts

`--account-id ID` remains explicit selection. If `ID` names a durable Phase-31 `provider-account`, aw requires the current stable user grant plus exact provider kind/model/executor/endpoint/credential version and resolves the secret through SecretStore immediately before dispatch. Failure is fail-closed; it does **not** fall back to a profile/environment account with the same textual ID.

Local Workspace prompts honor the explicit selection. A failed lookup
preserves the draft instead of sending it to the default account.
For a same-user SQLite Actor, the selected account and model must match
the bound Agent before Input submission. Participant grants are separate.

For a fresh native SQLite prompt, `--route-id` and saved main-route
bindings must agree with the bound Agent's account, model and destination.
Fixed routes and matching route-once preferences check the selected
target. Before a new classifier request, **every** possible working target
must match. A mixed strategy is refused, not silently narrowed.
The working request keeps the live grant and Session settings. A
classifier on that account needs an already granted model. A separately
configured classifier account does not become the working account.

Native SQLite `/retry` checks the last visible Turn's own Run. It
does not pick an older offer, even for identical prompt text. A denied,
exhausted or consumed retry cannot fall through to a new submission.
Without a recovery hint, a retryable prompt (for example, a tool-free
incomplete answer) can still be submitted as a **new operation**.
A Tool proposal or execution rules out replaying the opening prompt,
even after inspecting its effects.

In both CLI builds, `/retry` rechecks project approval and uses the
saved prompt without applying the default template again. A failed
`/retry` never turns subsequent typing into a retry. An ordinary
prompt uses the current template, even if the text is identical.

After a process interruption, an Actor Input can remain unsettled
even when the Run has recovered and offers `retry_available`. This
blocks new Inputs across the Session. Native SQLite checks it before
routing, forking a retry or authorizing another attempt. Reopening,
`/history` and acknowledging journal hazards do not settle that Input.

For a claimed or accepted Queue item, first check [pre-Run recovery](#recover-an-interrupted-queue-delivery)
without switching owners. For a direct Input, use [bound Actor RPC](SDK.md#inspect-a-bound-actor-receipt)
on the original branch (`aw rpc --agent-stdio --agent-actor-owner`, tools off).
Query the exact request ID with `actor_query` → `query_input`. For
direct text, a trusted host can derive it with
`Service::bound_text_request_id` from the original Session, branch,
Turn and rendered text. After review, an authorized owner can issue
`actor_op` → `inspect_input` with that ID and an inspection note.
This records a disposition, not success or consent to retry. It
does not call the provider.

Inspection does not free a request ID. If the owner stopped **before**
a Run advanced the Turn, resubmitting the same rendered text on the
same branch would reuse that ID. Fresh routing checks for this conflict
and for held Agent admission before recording a decision, setting a
route-once preference or calling a classifier. Different text at that
Turn or the same text at a later Turn has a different ID.

Reconcile any uncertain effects before retrying. An admitted retry
creates a **new attempt** from the original head and may incur another
charge. Earlier unknown usage stays unknown. The bound Actor, account
and its owner, payer, credential custody, executor and model must
still match. Explicit retries allow a fresh grant or credential version;
[automatic startup](#try-one-due-retry-at-startup) requires an exact match.

A routed retry also requires the original destination. It uses the
consumed decision and current Session settings, not a new classification.
Changing models or moving the endpoint does not retarget that decision,
even with `--context-allow-transfer`. Restore a compatible selection
before retrying.

Shared credentials are administered under `aw provider-account`; native rotating login/refresh state is administered under `aw auth`. Raw provider keys and refresh bearers are private-file material, not ordinary CLI-string arguments.

### 3.3 Explicit materialized-fact context

`aw context materialized-project` takes exact already-materialized fact IDs plus the current exact Session branch target and creates an immutable, non-generative candidate. It does not invoke a provider and does not mutate the target branch. `aw context apply` is a separate operation using existing write/disclosure/head/revision/writer-CAS rules.

Materialized remote facts are rendered as User-role derived context data, not privileged instructions. Their exact fact provenance and context-authorization policy ID/revision are inherited by descendants and revalidated immediately before provider use. Revocation blocks new use without deleting immutable prior history.

## 4. Resource commands use noun → verb → arguments

### 4.0 Implemented Phase 36 command surface

The current binary implements these primary resource verbs (use each namespace's `--help` for arguments/options):

```text
workspace  list create show archive writer-show writer-events writer-failover
project    list
agent      list get history
session    list show tree
            # `aw session open ID` is a canonical top-level compatibility path

domain     list create show
           authority-show authority-configure authority-bundle authority-accept
           authority-grants authority-revoke-grant
           authority-election-begin authority-election-show authority-election-activate
           authority-replica-show authority-promotion-begin authority-promotion-show
           authority-promotion-activate authority-promote
           federate federations lease lease-check revoke-lease revoke-federation
           sync-export sync-import sync-inbox
           materialization-policy-create materialization-policies
           revoke-materialization-policy materialize materialized-facts

machine    list show register
fleet      list create show add plan runs dispatch-member run-update
identity   show device-create device-register device-revoke
           oidc-link oidc-revoke continuity-accept continuity-grants
           continuity-revoke bindings
           remote-view-grants remote-view-show remote-view-revoke
auth       issue verify rotate revoke list
provider-account create list rotate grant grants revoke-grant versions revoke
oidc-provider create list rotate-secret revoke
oidc       login link
oauth-connector create list authorize refresh rotate-secret revoke
context    target materialized-project artifact apply pending discard-pending
net        status peers pair candidates room rendezvous punch relay serve connect
           machine-serve machine-connect
           authority-* identity-* workspace-* federation-* remote-session-*
```

`aw workspace open NAME`, `aw session open ID`, `aw attach`, `aw team`, `aw device`, `aw agent`, and `aw web` are first-class entries in the same root Clap tree. They do not reparse `std::env::args_os()` through private mini-parsers.

The examples below describe the desired shallow grammar. Where an example names an ergonomic verb not listed above (for example `workspace rename`, `machine labels`, `fleet remove`, or managed-AwNet `join`/`leave`), treat it as a **planned alias/product surface**, not as a currently shipped command.

Administrative/resource operations use explicit verbs. Do not overload arbitrary resource names as verbs.

### 4.1 Workspaces

```bash
aw workspace open NAME
aw workspace list
aw workspace ls                 # short alias for list
aw workspace create NAME
aw workspace show NAME
aw workspace rename OLD NEW
aw workspace archive NAME
aw workspace delete NAME        # only where lifecycle policy permits
```

`aw workspace open NAME` means **open the native/full Workspace UI** for that Workspace. It is deliberately distinct from:

```bash
aw --workspace-id NAME "prompt"
```

which runs work in that Workspace without implying the full Workspace UI.

Target selection composes with opening:

```bash
aw workspace open aw-dev --workspace-target pvl-x2
aw workspace open gpu-dev --workspace-target fleet
```

For a FleetWorkspace, changing `--workspace-target` changes the workspace lens/target without moving the Workspace authority itself.

Owner-admitted native remote Files, Git and Agent views (durable SQLite,
workspace/net/surfaces features):

```bash
aw workspace open local --workspace-remote-target OWNER_PRIVATE_JSON
```

The repeatable flag uses the existing `--web-remote-target` private
admission configuration. In `/machines`, use ↑/↓ to select a target,
←/→ to choose a view and Enter to open it. You can also search the
command palette for Remote Files, Remote Git or Remote Agents. Agents
lists authorized read-only views for explicit selection. These are
readers, not execution-target switches. Git Changes, Worktrees and Branches
use exact remote inventory/item IDs; selecting a worktree binds a new
Git context. Pinned Reviews retain their original context and immutable
snapshot; refresh verifies that exact Review rather than reading a
new patch. Remote Git stage/unstage, Review feedback into the Local
Agent and remote-context terminal launch are refused. A saved layout
or remote scope ID grants no authority; remote scopes cannot reconnect
as Local. Existing local Agent and PTYs stay independently selectable.
A failed remote read retires the affected scope; reopen explicitly.
In `/machines`, the selected target shows grant time left, permissions
and the latest check or read per view in this process. Select a failed
view with ←/→ for a recovery hint. Browsing does not test reachability,
retry a read or renew a grant. Choose a **↩** shortcut to focus a fresh
navigator or tab instead of opening another reader. Press ← from the first
view to reach the last shortcut. A saved layout alone supplies no shortcuts.

Click **Remote view ▾** in the native header to inspect the focused view
in Machines. **Agent tools** identifies the configured execution site, not
the provider or the machine being browsed. Changing focus never changes
that binding.

### SSH terminals for a remote execution site

On Unix, `--workspace-ssh-terminal /absolute/private/profile.json` adds a
human PTY route for one explicitly configured `--mcp-execution-site`. Use it
on the native root command or `aw workspace open NAME`. It neither connects at
startup nor changes the Agent’s grants. Example for an existing site:

```sh
aw --ui-mode workspace --mcp-http tools=https://builder.example/mcp \
  --mcp-auth-env tools=BUILDER_TOKEN --mcp-execution-site builder=tools \
  --workspace-ssh-terminal "$HOME/.config/abird/aw/builder-terminal.json"
```

Select **+ Terminal ▾** and check the SSH account, target and directory before
confirming. The [private profile and server requirements](TERMINALS.md#ssh-terminals)
are separate from the read-only `--workspace-remote-target` admission above.

### Discover local Agents

With the full binary and an existing private SQLite directory:

```bash
aw project list --state-dir STATE
aw agent list --state-dir STATE --agent-project PROJECT_REF
aw agent get --state-dir STATE AGENT_REF
```

- Choose a Project's `ref`, then an Agent's `ref`. Project discovery lists
  the local caller's active namespaces without creating a default. A known
  shared Project ref can also be supplied directly. Only Agents you may
  View appear. An empty list doesn't establish that a Project exists.
- Outputs are JSON. Lists default to 64 rows (1–256). Pass `next_cursor`
  to `--project-cursor` or `--agent-cursor` in the same scope. Set the
  corresponding `--project-limit` or `--agent-limit`. A full last page
  may need one more request. If access changes, restart from the first page.
- Offline reads use the regular exclusive Store open, including startup
  recovery. They never start a provider or Agent. No implicit Project,
  current Agent (`.`), Session ID or Turn suffix. Don't mix owner flags
  with a read. Bare `aw agent` and `aw serve` still start the owner.
- In a local SQLite Agent UI, `/agent-list [CURSOR]` reads the selected
  Project and `/agent-get [AGENT_REF]` defaults to the selected Agent.
  Neither switches targets. `/status` shows the canonical ref, title and
  revision. Use these reads for SQLite discovery instead of the old text
  listings. Interactive `/sessions` now opens the Workspace tree in full
  builds. JSONL keeps its own navigation.

<a id="inspect-an-attached-agents-history"></a>

### Inspect an Agent's history

Use the exact `ref` from [Agent discovery](#discover-local-agents):

```bash
aw agent history --state-dir STATE AGENT_REF
aw attach --server-socket PATH --attach-inspect AGENT_REF
```

The offline command needs exclusive access to the existing private SQLite
Store. On a running private owner, use attach or `/inspect AGENT_REF`.
Both require Agent View and backing history disclosure, and refuse a target
with an active or unreconciled Run. Neither selects an Agent or starts work.
The result omits backing Session/branch locators, invocation metadata and
provider-context messages. Use `session show` for JSONL or an exact saved
locator. On older running owners, use the legacy Session selector with
`--session-branch BRANCH`; do not combine it with an Agent ref.

To change the shared foreground Agent explicitly, use `/open AGENT_REF`
with the private SQLite owner. The owner must be idle at your last viewed
revision and able to start that exact Agent with its existing configuration.
No prompt is sent. Other attachments see the new selection. Older owners
still accept the explicit `/open SESSION [BRANCH]` form.

### Start a local Agent by ref

Use the exact `ref` from [Agent discovery](#discover-local-agents).
Supply the existing private SQLite directory by absolute canonical path
and the original provider configuration. For example:

```bash
aw --state-dir STATE --agent-ref AGENT_REF
aw rpc --agent-stdio --state-dir STATE --agent-ref AGENT_REF
aw agent --state-dir STATE --agent-ref AGENT_REF
```

- The full binary selects that branch, even when it isn't `main`.
  A missing or unavailable Agent fails; nothing is created in its place.
  The last command starts the local owner (`serve` is its alias).
- You must own the Agent and its saved history, with a local execution
  target, active Project and current local writer. View alone doesn't
  suffice. Restore archived history or reconcile unresolved work first.
  An Agent with a selected native harness needs its prepared executor.
- Ordinary startup needs open admission and the saved layout, system
  instructions and destination. A ref grants no tools, Actor operations
  or source access. For Actor RPC add `--agent-actor-owner` with tools off,
  or follow the [approved Git procedure](#run-a-foreground-graph-on-approved-git-sources).
  Only the latter can explicitly open held admission at startup.
- Don't combine the ref with Session, branch, resume, Workspace, Domain,
  target, transfer or management options. For inspection without starting
  a runtime use `aw agent get`. JSONL and private recovery keep their own
  selectors. [Migrate the saved locator](LOCAL-PROTOCOL.md#migrate-a-saved-prompt-locator-for-lookup)
  against the original receipt, never the currently selected Agent. On a
  supporting owner, use it for [exact observation](LOCAL-PROTOCOL.md#observe-through-the-saved-locator)
  or [explicit resume](LOCAL-PROTOCOL.md#explicit-recovery-of-an-unstarted-saved-text-input).
  Older owners still need the original Session/branch pair.

### Serve an existing Agent over MCP

Use the [local startup requirements](#start-a-local-agent-by-ref) and
choose a profile explicitly with `--agent-ref`:

```bash
aw mcp serve --stdio --state-dir STATE --agent-ref AGENT_REF --mcp-profile inspect
aw mcp serve --stdio --state-dir STATE --agent-ref AGENT_REF --mcp-profile work
```

- **Inspect** reads the original Agent and receipts without registering
  a live Actor, starting a Queue driver or configuring an executor.
  No local tool grants or account selection. Read `aw://origin/agent`
  to confirm the origin. This still opens the exclusive SQLite owner;
  use `aw agent get` for metadata on a held or closed Agent.
- **Work**, **Harness**, **Authoring** and **Tasks** start the selected
  Agent's driver. Connecting and looking up a receipt don't submit a
  Turn. A fresh Send can wake work and incur charges. Retain the same
  caller, Store, origin and operation key when reconnecting.
- Without `--agent-ref`, standalone serving still defaults to Work and
  can create a Session if no history is selected. For an already running
  Linux owner, use [MCP attachment](../../crates/aw-mcp/README.md#inspect-a-running-linux-owner-over-stdio)
  with its saved origin instead. Attachment defaults to Inspect.

### Inspect staged Inputs and work

Use `aw agent get --agent-summaries --state-dir STATE AGENT_REF` or
`/agent-get --summaries [AGENT_REF]` in the local SQLite UI. The exact
read adds two fields to the usual JSON:

- `inputs`: staged draft count (`staged`) and separate plan revision
  (`inputs_rev`). No draft text or IDs.
- `work`: Job `state`, branch `queued` count and `current_turn`. The
  last two are decimal strings. When idle, the Turn coordinate is the
  next allocation, not a running Turn.

`work: null` means unavailable, not idle. Agent access alone doesn't
reveal the owner's Queue. If the active Turn's source is unreadable,
both plain and [detailed](SDK.md#inspect-staged-inputs-and-work) exact
Agent reads hide `active_turn`. Neither command submits or starts work.

### Edit staged Agent Inputs

Use an [existing SQLite Store](#discover-local-agents) with no other
owner. List first. With View, you get `agent_ref`, `inputs_rev` and the
ordered IDs and intents. The local SQLite UI offers the same metadata
with `/agent-inputs-list [AGENT_REF]` (default: the selected Agent).
Add `--agent-include-text` to the CLI list only if it's safe to print
**all** staged text, creator and last editor.

```bash
aw agent inputs list --state-dir STATE AGENT_REF --output-json
aw agent inputs add --state-dir STATE AGENT_REF \
  --agent-inputs-rev REV --agent-operation-key ADD_KEY < batch.json
aw agent inputs edit --state-dir STATE AGENT_REF INPUT_ID \
  --agent-inputs-rev REV --agent-operation-key EDIT_KEY < edit.json
aw agent inputs delete --state-dir STATE AGENT_REF ID1 ID2 \
  --agent-inputs-rev REV --agent-operation-key DELETE_KEY
```

- Supply private JSON on stdin (192 KiB maximum). Example batch:
  `[{"text":"Check the tests","intent":{"kind":"followup"}}]`.
  Each text is 1–65,536 UTF-8 bytes. A plan holds up to 256 drafts.
- An edit can replace text or intent, reorder, or combine them:
  `{"text":"Check the failing tests","before":"q:OTHER"}`. Use at
  most one of `before` or `after` with another staged ID. Delete takes
  one or more distinct IDs. Each command applies all changes or none.
- Follow-ups require Contribute. Steer and interrupt require Control.
  To stage either control, name the exact active Turn, for example
  `{"kind":"steer","turn":7}`. An edit checks both old and new intent
  permissions. Editing or deleting another user's draft also requires
  Manage. A hold allows edits; closing freezes the plan.
- Use the latest **plan** revision for each new change and a fresh
  Host operation key (1–64 ASCII letters, digits or `._-:`). On a lost
  reply repeat the exact command, revision, key and input. The
  [original receipt](SDK.md#stage-inputs-without-a-runtime) includes
  `input_ids` and `resulting_revision`, not a current plan. List again
  before the next edit. Lost access doesn't mean the change failed.

There is no offline Send. Staging neither starts a Turn nor edits
already admitted Queue work.

### Inspect an Agent's audience

`aw agent access list --state-dir STATE AGENT_REF` requires Agent Manage.
In the local SQLite UI use `/agent-access-list [AGENT_REF]` to inspect
the selected Agent or an explicit target without switching.

- The result includes the owner, direct grants to users and groups, your
  effective permissions, Agent and ACL revisions and your access generation.
- `audience.principals` counts the owner and distinct View principals,
  not group members. `audience.active_viewers` counts active users once,
  even across overlapping grants. It is `null` when the complete count is
  [unavailable](SDK.md#inspect-an-agents-audience), not zero.
- No roster, member counts per group or draft content. Group changes can
  alter access without changing the Agent revision.

### Change admission or access offline

Use an [existing SQLite Store](#discover-local-agents) with no other owner.
Read the exact Agent `ref` and `rev` first. These commands require Manage
and the local Workspace writer, not permission to start the Agent.

```bash
aw agent admission --state-dir STATE AGENT_REF --agent-state held \
  --agent-rev REV --agent-request-id HOLD_ID
aw agent access set --state-dir STATE AGENT_REF --agent-principal PRINCIPAL_REF \
  --agent-permissions '["view","submit"]' --agent-rev REV --agent-request-id GRANT_ID
```

- Use the current **Agent** revision for each new change, not `acl_rev`.
  Choose a fresh request ID (1–64 ASCII letters, digits or `._-:`).
  On a lost reply, repeat the same command with the original ID and
  revision. A retry returns the current visible Agent or
  `{"status":"prior_invocation"}` if disclosure was lost, including
  after removing your own access. Don't retry with a new ID.
- `held` blocks future Turns. `open` permits admission subject to the
  other gates. Neither runs or cancels work, consumes pending Inputs,
  releases a legacy pause or reopens a closing or closed Agent.
  Source-backed reopening still needs approved execution.
- Use an [existing user or group](#inspect-principals-and-groups) in
  the Agent's Domain. The JSON array **replaces** that one direct grant.
  Include `view` explicitly and any of `contribute`, `submit`, `control`,
  `derive`, `share`, `manage` once each. To remove it use
  `--agent-permissions null`, not `[]`. Other grants and group membership
  still apply. The owner is implicit. Expanding the audience still
  requires [disclosure checks](SDK.md#change-an-agent-offline).

### Inspect Domains and Projects

Use the existing private SQLite Store and the same offline owner checks
as [Agent discovery](#discover-local-agents):

```bash
aw domain discover --state-dir STATE
aw domain get --state-dir STATE DOMAIN_REF
aw project list --state-dir STATE [--project-principal PRINCIPAL_REF]
aw project get --state-dir STATE PROJECT_REF
```

- Results contain only `ref` and `name`. Copy a canonical `/d:DOMAIN`
  or `/d:DOMAIN/i:PRINCIPAL/p:PROJECT` ref into `get`, not a name or bare ID.
- Domain pages list current active memberships. Project pages cover your
  own namespaces; `--project-principal` narrows them to your user ref in
  one Domain. A shared Agent doesn't grant Project metadata access.
- Use `--domain-limit` or `--project-limit` (1–256, default 64). Resume
  with `next_cursor` as `--domain-cursor` or `--project-cursor` in the
  same scope. Each page rechecks access. Restart if the anchor disappears.
- These reads never enroll you or create defaults. The administrative
  `aw domain list` / `ls` array and `aw domain show NAME` retain their
  existing default provisioning and selector behavior.

### Inspect Principals and groups

Use the same [offline Store](#discover-local-agents). Supply the opaque
Domain ID (the part after `/d:` in a Project ref), not a display name.
Both kinds of Principal use `/d:DOMAIN/i:PRINCIPAL`.

```bash
aw principal list --state-dir STATE --domain-id DOMAIN
aw principal get --state-dir STATE PRINCIPAL_REF
aw group list --state-dir STATE --domain-id DOMAIN
aw group get --state-dir STATE GROUP_REF
```

- Active Domain members can read Principal `ref`, `kind` and `name`.
  Group membership and Agent View alone don't grant Domain access.
- `group list` returns `ref`, `name` and `rev` only for groups you own
  or administer. `group get` adds `members` as canonical user refs.
- Lists return JSON `items` and `next_cursor`. Set `--principal-limit`
  or `--group-limit` (1–256, default 64). Pass the last ref to
  `--principal-cursor` or `--group-cursor` in the same Domain. A full
  last page can be followed by an empty page. Restart if an anchor
  disappears or access changes. No name lookup or enrollment.

### Manage local groups

Use an [existing SQLite Store](#discover-local-agents) with no other owner.
Create as a Domain owner or admin. To edit or delete, you must be an active
Domain member and own the group or administer the Domain.

```bash
aw group create --state-dir STATE --domain-id DOMAIN --group-name Reviewers \
  --group-members '["/d:DOMAIN/i:USER"]' --group-request-id CREATE_ID
aw group edit --state-dir STATE GROUP_REF --group-rev REV \
  --group-name Editors --group-members '[]' --group-request-id EDIT_ID
aw group delete --state-dir STATE GROUP_REF --group-rev REV --group-request-id DELETE_ID
```

- Use the opaque Domain ID for creation and the returned `/d:DOMAIN/i:GROUP`
  ref thereafter. A rename never changes it. Before each new edit or
  deletion, read the **group** revision with [`aw group get`](#inspect-principals-and-groups).
- Supply a name, a complete replacement roster or both on edit. Omit
  `--group-members` to preserve the roster; `[]` clears it. Creation
  defaults to empty. Supply up to 512 existing active user refs in that
  Domain. No nested groups or automatic enrollment.
- Choose a new request ID per change (1–64 ASCII letters, digits or
  `._-:`). On a lost reply, repeat the same command, ID and revision.
  With `--output-json`, the [receipt](SDK.md#recover-a-group-after-a-lost-reply)
  gives the original `ref` and `rev`, not a current snapshot, or
  `{"status":"prior_invocation"}` if no longer visible.
- Deletion permanently retires the handle. Remove live references first.
  A retained Agent's current HistoryGrant can still block deletion after
  the direct ACL entry is removed.

### Rename a local Agent

Read `ref` and `rev` with `aw agent get`, then use the same private Store:

```bash
aw agent edit --state-dir STATE AGENT_REF --agent-rev REV --agent-title "Readable title"
```

- Requires current Manage, the local writer and the observed Agent
  revision. The offline command takes the exclusive Store, not a live
  owner's connection. It returns the updated Agent snapshot.
- In the full inline UI or Workspace, `/title` shows the selected Agent
  title and `/title TITLE` edits it without a model call. Neither changes
  sibling Agents or the private saved-history label. A new Agent starts
  with its creation label (by default a bounded prompt prefix).
- `/title-generate` is an explicit, potentially billable, tool-free request
  on a selected SQLite Agent. It uses the current authorized account and
  model. A stale result cannot overwrite a later edit. Read the current
  title and inspect the original attempt before requesting another.
- SQLite rejects `aw session title`. JSONL keeps file-local titles.

### 4.2 Saved history and recovery

```bash
aw session open SESSION_ID
aw session list
aw session ls
aw session show SESSION_ID
aw session title --state-backend jsonl SESSION_ID "Readable title"
aw session tree SESSION_ID
aw session recovery SESSION_ID
```

Use these private locators for resume, branch recovery, import/export
and JSONL navigation. `session show` includes history, not just status.
An Agent ref is not a substitute for a saved Session/branch pair.

Full (`durable` + `session-interop`) can import one branch of a Pi v2/v3
JSONL session. List candidate leaves in file order without opening a Store.
The list shows only entry IDs, one-based line numbers and the default
selection. Import checks the chosen ancestry. Use the entry ID, not the
Session ID:

```sh
aw session pi-leaves history.jsonl --output-json
aw session import history.jsonl --session-pi-leaf ENTRY_ID -C ./checkout --output-json
```

Omit the selector to follow the last recorded entry. Other branches are
omitted with a warning. Unknown IDs and entries with children are refused.
Review the imported history and warnings before use. The import binds to
your chosen local directory, not a path in the file. It grants no tools,
does not install system instructions and never replays recorded calls.

Phase-42 child execution resources are managed separately:

```bash
aw subagent list
aw subagent show SUBAGENT_ID
aw subagent inspect SUBAGENT_ID --state-dir STATE
aw subagent budget SESSION_OR_CHILD_SESSION
aw subagent cleanup SUBAGENT_OR_BINDING_ID
aw subagent cleanup SUBAGENT_OR_BINDING_ID --subagent-discard
```

`inspect` requires the original owner's existing Store and an interrupted
delegation. It reports the original allocation, last budgeted Turn and
attachment, unresolved (Turn, invocation) pairs and outstanding Input
receipts. No answer or queued text is printed. A saved result may be
partial. Check the original execution and any effects; this command never
acknowledges Inputs, restores a worker or reissues a grant.

Cleanup is owner-only, never a model tool. Closing the child does not release
a worker's layout. Cleanup checks the checkout root and the child's tool root
and working directory for live Agents and unresolved custody. Close any
other Sandbox inside the checkout and release its sources first. Git must
also report a single unlocked registration at the original path, with no
overlapping checkout in the same repository. `--subagent-discard` permits
removing dirty work, not bypassing these checks. An index lock or leftover
AW private index in the worktree administration directory blocks both modes.
Reconcile it with its original owner before retrying.

If Git cannot verify removal, inspect the checkout and its registration
before taking further action. Pending or uncertain removal blocks new
layouts inside the checkout. Cleanup never deletes child Session history.

Phase-46 immutable team-template management:

```bash
aw team-template define FILE
aw team-template list
aw team-template show TEAM [--team-revision REV]
```

Durable retry/recovery should normally surface through interactive hints rather than require users to manipulate attempt IDs manually.

### 4.3 Domains

For nonprovisioning reads use [Domain discovery](#inspect-domains-and-projects).
Administrative commands:

```bash
aw domain list
aw domain ls
aw domain create NAME
aw domain show NAME
aw domain link ...
aw domain unlink ...
```

Domains are ownership/administration/security authorities, not network tunnels. Domain federation relationships may use whatever authenticated AwNet route is currently available.

### 4.4 Machines

```bash
aw machine list
aw machine ls
aw machine show NAME_OR_ID
aw machine rename OLD NEW
aw machine labels NAME_OR_ID ...
```

Routine remote usage does **not** require a `machine connect` command. AwNet supplies connectivity and the Workspace `On:` target selects where views/execution run.

### 4.5 Fleets

```bash
aw fleet list
aw fleet ls
aw fleet create NAME
aw fleet show NAME
aw fleet add FLEET MACHINE
aw fleet remove FLEET MACHINE
```

A Fleet groups Machines. A FleetWorkspace is still a Workspace, so create/manage it under `workspace`, for example conceptually:

```bash
aw workspace create gpu-dev --fleet-id gpu-lab
```

Do not turn `fleet` into a second Workspace namespace.

## 5. Presentation/runtime commands

### 5.1 `aw web`

With no saved defaults:

```bash
aw web                                  # 127.0.0.1:8787, auto
aw web --web-mode auto                   # same as omitting --web-mode
aw web --web-mode local                  # owner access without pairing on the chosen bind
aw web --web-mode paired                 # require pairing even on loopback
aw web --web-listen :0                  # loopback, OS-assigned port
aw web --web-listen 0.0.0.0             # all IPv4 interfaces, port 8787
aw web --web-listen 0.0.0.0:0           # all IPv4 interfaces, OS-assigned port
aw web --web-listen 192.168.1.42:14000  # a specific local interface
aw web --web-listen '[::]:0'            # IPv6 wildcard, OS-assigned port
```

Choose access with `--web-mode` and the bind address with `--web-listen`.
The mode applies to the whole listener, not the connecting device or hostname.

| Mode | Loopback bind | Network or wildcard bind |
| --- | --- | --- |
| `auto` (default) | Local Settings, no code | Paired browser |
| `local` | Local Settings, no code | Local Settings, no code |
| `paired` | Paired browser | Paired browser |
| `trusted` | HTTPS owner pairing | HTTPS owner pairing |

- **Local mode has no client authentication.** On a network or wildcard bind,
  anyone who can reach the listener can use the owner's Settings, sessions
  and enabled tools. AW warns at startup. Host and Origin checks do not
  restrict which clients can connect.
- Supply a local IP, `localhost`, or `:PORT`. Omit the port for 8787. Use
  brackets around IPv6 with a port. Port `0` goes directly to the OS at bind
  time. AW prints the actual URL; occupied fixed ports fail rather than moving.
- For an HTTP wildcard bind, open the printed loopback link locally. On another
  device use `http://<server-IP>:<printed-port>`, **not** `0.0.0.0`.
  A network listener also accepts the machine's OS hostname and, on Unix,
  trusted `/etc/hosts` names for the destination IP. `localhost` works on
  loopback connections. No DNS lookups or Tailscale service are required.
- Repeat `--web-browser-origin` to allow only the given HTTP origins. Include
  `auto` to keep the defaults too. `:0` substitutes the actual bound port;
  omitting the port means HTTP port 80. Each name has its own browser session.
  A loopback SSH forward can use a different exact local origin, e.g.
  `http://127.0.0.1:18787`. Origins never change the bind address.

  ```sh
  # Keep automatic names and add a DNS-only alias (use your own MagicDNS name).
  aw web --web-listen 0.0.0.0 --web-browser-origin auto \
    --web-browser-origin http://dev.example.ts.net:0
  # Only these two names, no numeric URL.
  aw web --web-listen 0.0.0.0 --web-browser-origin http://dev.lan:0 \
    --web-browser-origin http://dev.example.ts.net:0
  ```
- Paired mode requires the one-use code printed at startup, even from the
  same machine. Standalone paired browsers do not inherit local Settings
  or Unix histories. Select a provider/model on the host before serving;
  add `--web-workspace` to explicitly grant the Files/Git view.
- **HTTP is unencrypted.** Use trusted networks only. For untrusted networks,
  keep the bind on loopback and use a secure tunnel. Pairing is not TLS.
  `aw agent --web-serve` always pairs, even with `auto` on loopback, and
  rejects `local` and `trusted`. Its code grants the [Unix owner role](LOCAL-OWNER.md).
  Team listeners are separate.

#### Saved web defaults

Save on the host, then start separately:

```sh
aw web --web-ignore-defaults --web-mode trusted --web-tailscale-cert \
  --web-workspace --web-save-defaults
aw web
```

- `--web-save-defaults` writes the effective standalone settings to `[web]` in
  `$XDG_CONFIG_HOME/abird/aw/config.toml` (default `~/.config/abird/aw/config.toml`)
  or `--config-file`. It doesn't bind, open a session, invoke Tailscale or
  request a certificate. **Starting** with saved Tailscale HTTPS can publish
  the node name; see below.
- `aw web` and `--web-open` read these defaults. CLI values override them.
  `--web-ignore-defaults` skips this section for one launch. To restore built-in
  defaults, run `aw web --web-ignore-defaults --web-save-defaults`. This does
  not revoke browser trust. Shared and team listeners don't inherit this policy.
- Saved fields: `mode`, `listen`, `browser_origins`, `tailscale_cert` or absolute
  `tls_cert` and `tls_key` **paths**, `workspace`, `allow_terminals`. Explicit
  origins replace the list; an explicit TLS source replaces the previous one.
  Changing mode drops inherited TLS, origins and grants, **not** the saved bind.
  Changing the bind drops saved Files/Git and terminal grants. Normal local
  mode still enables Files/Git by default.
- Use `--web-workspace=false` or `--web-allow-terminals=false` to turn access
  off. Terminals are **unsandboxed** and require the workspace. Saved grants
  apply to the root selected at launch; the directory, tool grants, sites,
  browser credentials and `--web-reset-trust` are not saved here.

#### Trusted browser (standalone HTTPS)

For your own private browser profiles with **owner access**, including compatible
Unix histories and **Settings → Connections**. Use a dedicated hostname and a
certificate trusted by your browser. Other HTTPS services on the same host
can receive its cookies, even on different ports.

```sh
# Use the Tailscale node's IP, DNS name and certificate.
aw web --web-mode trusted --web-tailscale-cert

# Or provide the certificate and key yourself, without AW invoking Tailscale.
aw web --web-mode trusted --web-listen "$(tailscale ip -4):8787" \
  --web-browser-origin https://dev.example.ts.net:0 \
  --web-tls-cert /path/to/fullchain.pem --web-tls-key /path/to/private.key
```

- Requires durable SQLite state. No HTTP fallback. Use a fixed port for
  the same origin across restarts.
- **Tailscale:** enable MagicDNS and HTTPS certificates on the tailnet.
  The user running AW must be allowed to run `tailscale cert`. Issuance
  publishes the node's DNS name in public certificate transparency logs.
  AW reads the local node's status and requests the certificate at startup,
  not on browser visits. Restart to pick up renewed certificates. No PEM
  files are written by AW. If necessary, set `AW_TAILSCALE` to the absolute
  path to the trusted CLI.
- With `--web-tailscale-cert`, AW defaults to the node's Tailscale IPv4
  address (IPv6 if IPv4 is absent) on port 8787. Open the **printed HTTPS
  name**, not the IP or short hostname. Explicit `--web-listen` still wins:
  wildcards expose all interfaces, and port 0 requests a free port.
  A pinned HTTPS origin must use the same node name.
- **Manual PEM:** use both `--web-tls-cert` and `--web-tls-key` instead.
  Keep the owner-only key (e.g. mode 0600) outside workspaces and tool roots.
  Pin one exact HTTPS origin, not `auto`. Without a pin the certificate must
  cover the bound IP; wildcards require a pin.
- Open the printed HTTPS URL, enter the five-minute code, optionally name
  the browser and confirm trust. Each profile has a fixed 30-day lifetime.
  Files/Git require `--web-workspace`; tool and terminal grants remain explicit.
  OAuth callbacks still run on the owner host.
- **Settings → Devices & Access** shows names, last activity and expiry.
  Choose **Pair another browser** for a one-use code. Open the same URL on
  the other device and enter it within five minutes. Keep the panel open.
  Up to four profiles share one owner's access, not separate accounts.
- **Revoke** signs out that profile's tabs; **Forget this browser** signs out
  yours. Other profiles keep working. After forgetting the last one, restart
  to pair again. If all cookies are lost or you changed origin or launch
  scope, restart once with `--web-reset-trust` to revoke **all** profiles.
  Omit the flag on subsequent starts. Switching modes alone does not revoke.

#### Background web service (Linux)

Use the systemd **user** manager, not sudo. Save [web defaults](#saved-web-defaults)
first. Stop any foreground owner using the same private state or port.

```sh
# From the directory you want the web server to use:
aw web service install
aw web service start
aw web service status   # serving URL, automatic startup and user lingering
aw web service pair     # only when first pairing is required
aw web service enable   # optional: start with the user manager (normally at login)
```

- `install` writes `aw-web.service` under `$XDG_CONFIG_HOME/systemd/user`
  (default `~/.config/systemd/user`) and reloads the manager. It neither
  enables nor starts the unit. It records the current executable and working
  directory. Use a stable installed binary; reinstall if its path changes.
  Optionally select `-C DIR`, `--config-file FILE`, `--state-dir DIR` on install.
- Each start reads the saved `[web]` settings. Missing settings fail startup
  instead of falling back to an unpaired listener. Use the same directory,
  config and state as before for remembered trust. The service uses the
  manager's environment, not a copy of your shell. Ensure dependencies such
  as Tailscale and any required provider environment are available there.
- `start` waits for listener readiness. `status` reports the primary URL;
  for wildcard HTTP use the server IP and the reported port from other machines.
  Use `journalctl --user -u aw-web.service` for startup errors. Repeated
  failures are rate limited. Use `restart` to pick up changed settings.
- `pair` issues a fresh one-use code on the host, valid for five minutes from
  **request**, not startup. A second request replaces the code. Local mode
  needs no code. For an already trusted profile, use **Devices & Access**
  instead. If all trusted cookies are lost, stop the unit, run foreground
  `aw web --web-reset-trust` in the same scope, pair, then stop it and start
  the service. Never put the reset flag in the unit.
- `stop` requests graceful shutdown. `enable` and `disable` change automatic
  startup for AW only. Closing one terminal doesn't stop the service.
- `aw web service uninstall` stops, disables and removes the managed unit,
  not your configuration, history or browser trust. Revoke separately.

**Before login and after the last logout:** use `enable-boot` instead of
`enable` if you want the user manager to run without a login session.

```sh
aw web service enable-boot
aw web service status
```

- This enables the installed unit and, if needed, asks `loginctl` to enable
  lingering for **your entire account**. Other enabled user services can also
  start at boot and remain running after logout. No sudo or other user target.
  Use `start` separately to run AW now.
- `status` reports boot startup only when it can verify both persistent unit
  enablement and lingering. It reports unknown policy when checks fail. If
  logind denies the change, the unit can still be enabled at login. Check
  host policy before retrying. Your home, workspace, configuration and any
  Tailscale connection must be available without an interactive login.
- Neither `disable` nor `uninstall` turns off lingering. To undo that account-wide
  change, first check other services, then use `loginctl disable-linger` only if
  you intend to change the policy for all of them.

### 5.2 `aw agent`

```bash
aw agent
```

runs this installation as a long-lived AwNode/Machine Agent. It owns/serves its durable local Workspaces/Sessions/resources and participates in direct-peer/AwNet connections as configured.

Use `aw agent` for the long-lived owner role.

`aw agent` is still the **same binary and same native agent/runtime implementation**; it does not introduce another LLM engine or daemon package.

### 5.3 `aw attach`

```bash
aw attach
```

attaches another CLI/TUI presentation to an already-running local `aw agent`. It does not open the SQLite store independently or construct another canonical runtime.

Routine remote Machine browsing is performed through Workspace/AwNet targeting, not by teaching users to manually attach to remote sockets.

## 6. AwNet commands

All networking remains under one shallow `net` namespace. The current Phase 30 binary includes pairing, candidate/rendezvous/punch/relay/connect helpers, typed MachineLink operations, authority/Workspace/identity transport, federation sync and remote Session control:

```bash
aw net pair [CODE]
aw net status
aw net peers
aw net rendezvous ...
aw net serve ...
aw net relay ...
aw net connect ...
aw net remote-session-status ...
aw net workspace-handoff-sync ...
aw net identity-auth ...
```

Meaning:

- `pair` — create persistent direct AwNode identity trust; pairing alone grants no Workspace/Domain/user authority;
- `rendezvous` / `punch` / `relay` / `connect` — connectivity only, never policy authority;
- `machine-*`, `authority-*`, `workspace-*`, `identity-*`, `federation-*`, and `remote-session-*` — typed capability-specific operations whose authorization lives above transport;
- `serve` — run reusable self-hosted AwNet coordination; it does not become Domain authority;
- `status` / `peers` — inspect connectivity/peer identity without changing authority.

Managed-control convenience commands such as conceptual `aw net join` / `leave` remain planned product-surface aliases rather than current Phase 30 verbs.

These are roles of the same `aw` executable. There is no separate `awnetd`, relay binary or WireGuard daemon requirement.

### Exact persisted remote-view grants

On the target Machine's private Store:

```sh
aw identity remote-view-grants WORKSPACE_ID --state-dir "$TARGET_STATE"
aw identity remote-view-show GRANT_ID --state-dir "$TARGET_STATE"
aw identity remote-view-revoke GRANT_ID --state-dir "$TARGET_STATE"
```

List returns up to 128 recent visible grants, active/unexpired first.
Use exact IDs for inspection/revocation, not Workspace names or browser
target IDs. The grantee, current Domain owner/admin and exact local
portable-identity continuity accepter can manage matching grants. This
does not mint read permission or Domain roles. Inspect persisted row
state independently of live authorization. Revoke is one exact durable
transition; a repeated revoke conflicts, and show observes its result.
To use a CLI while a resident Machine service owns the target Store,
stop the selected owner first; restart it afterward. Exclusive custody
is enforced. The old requester cannot resume a revoked grant; new
authorization requires explicit fresh device proof and target admission.
No new automatic management listener or browser credential disclosure.
See [remote-device trust contract](../plans/workspace-views/REMOTE-DEVICE-TRUST.md#14-exact-persisted-grant-management--2026-12-10).

### Protected remote Agent reader

An identity-auth serve instance may explicitly grant `agents` using
`--net-remote-view-grant agents` and a bounded
`--net-remote-view-max-ttl`. The selected resident Machine service
must bind the same exact hosted Workspace via
`--net-remote-view-workspace WORKSPACE_ID` and allow both
`--net-grant identity-authenticate` and `--net-grant agent-view-read`.
The requester private admission config explicitly includes
`"permissions": ["agents"]`; Files/Git/legacy SessionRead do not imply
this grant. Exact Agent branch View ACL still applies for the
authenticated stable principal. The existing target API supports
`agents` discovery and `agent` reads with exact Store/Session/branch
IDs inside the admitted source/scope. This is a bounded committed
history view, never execution, live transcript or a new owner.

For private [remote prompt filters](BROWSER-WORKSPACE.md#find-and-reuse-a-prompt)
add `--net-remote-view-grant agent-prompt-history` at identity authorization,
`--net-grant agent-prompt-history-read` at the Machine service and
`"permissions": ["agents", "agent_prompt_history"]` at the requesting
target. The three-permission ceiling still applies. Only the original
stable user on a private Agent may search the exact visible window.
All grants are explicit. Neither a Unix identity nor Agent View alone suffices.

Native Workspace: choose Remote Agents in the palette, then an exact
read-only Agent document. Browser: choose the admitted target in Remote
Agents within Activity/Sessions, independently of Files/Git. Pinned
views retain the original exact reader; source replacement requires
explicit rediscovery. Remote Agent documents cannot launch a terminal
or delegate Local Agent access.
See [§18](../plans/workspace-views/REMOTE-DEVICE-TRUST.md#18-protected-remote-agentmember-reader--2026-12-10).

## 6.1 Phase 37 first-run/native Settings onboarding

Bare interactive `aw` may start with no configured model. On a TTY, when there is no effective model and no immediate prompt/management action, Phase 37 opens a small Pi-like provider/model chooser before any model-bound Session is created.

- Choose a [provider preset](../../crates/aw-providers/README.md#choose-a-provider),
  custom Chat Completions or Responses, Azure OpenAI, ChatGPT subscription or skip.
- Name the connection. Confirm the URL for custom or local inference servers.
  Ollama Cloud is a separate preset from Ollama local.
- **ChatGPT subscription** opens a dedicated sign-in screen. Click **Open
  ChatGPT in your browser** or press `Enter` to reopen it. If the browser
  is unavailable, `L` shows the private one-time link; Shift+drag to select it.
  `L` hides it again. `Esc` cancels the wait. Return after approval to pick a model.
- For API providers, choose **Save API key** or **Environment variable** by
  clicking, using ↑/↓ or pressing `Tab`. Switching clears an unsaved key.
  The full build masks direct input and encrypts the key in the local
  SecretStore; the master key lives alongside it. For external custody,
  enter only a variable **name**. Populated preset variables start selected.
  Reduced builds support environment variables only. Local servers can
  leave optional credentials blank.
- Enter at the first-run key step can contact the selected catalog. Pick a
  model or type its ID. Azure takes a deployment name without discovery.
  Saving sets the default and allows only the confirmed model.

Native Ollama and Ollama Cloud profiles default ordinary turns to `think=false` when `think` is omitted so reasoning-capable models return visible assistant content. `think=true` is an explicit opt-in only; provider-private `message.thinking` remains non-transcript continuation data and a thinking-only response with no visible content fails as a protocol error instead of settling a blank Chat turn.

Ordinary profile editing always requires an explicit model and never sends a provider request merely to save configuration. ChatGPT subscription setup is different only after the user explicitly chooses it: aw persists a stable installation host ID, performs dynamic OAuth registration with PKCE/nonce on loopback, stores access/refresh/ID tokens only in SecretStore, retrieves that account's permitted model catalog, and saves the selected model through the same `ProfileUpdate` / `apply_profile_update` authority.

### Manage connections

In Agent or Workspace, open `/connections`, search for it with `F1`, or select
**Connections…** in `/settings`. In compat mode, switch to `/tui fullscreen` first.
The list shows saved profiles, not every preset. Select one and press `Enter`
for actions. `Esc` backs out.

- **A · Add** searches presets and custom APIs. **E · Edit** changes the
  endpoint, credential and model. Paste a replacement key or leave the
  masked field blank to keep a saved key. `Ctrl+U` clears the draft.
  `Tab` switches to an environment variable; leave its name empty to remove
  authentication where optional. Changing servers clears the credential,
  model settings and custom CA. Enter a model ID or use `Ctrl+R` to load
  models. For Azure enter the deployment name. Saving makes no request.
- **T · Test** requests a fresh catalog after confirmation. Success does not
  prove inference access or billing status. **M · Discover models** refreshes
  the catalog and lets you search and save a model. Neither sends a prompt.
- **D · Make default** selects the startup profile. Neither this nor editing
  changes a running Agent. **U · Use connection** starts a fresh context after
  confirmation. Saved history stays on disk and is not sent to the new endpoint.
- **R · Remove** deletes the saved profile and clears its default if set.
  It removes a stored key locally, not at the provider. Switch away from a
  bound Session first. Removing a preset override reveals
  the original preset; it does not delete environment variables or history.

**Key storage.** The full build writes an opaque `api_key_id` to config and
uses the owner-only encrypted SecretStore under
`$XDG_STATE_HOME/abird/aw/connections` (default `~/.local/state/abird/aw/connections`).
This is personal configuration, independent of a Session’s `--state-dir` or
memory-only history. Protect the directory: the master key lives alongside
the encrypted items. Stored keys require HTTPS or loopback, and are bound to
the connection name, API, address and CA path. Replacement retires the old
generation; reselect the connection for a fresh context. Reduced builds use
environment-variable names and never fall back from an inaccessible key.

[Local web Connections](BROWSER-WORKSPACE.md#choose-a-provider) shares
profile validation, default selection and removal. ChatGPT sign-in uses the dedicated OAuth flow. Tokens stay in
SecretStore; config holds opaque connector and host references. For ChatGPT,
`E` picks from saved models and `R` disconnects the account. AW reports if it
cannot confirm remote revocation.

ChatGPT-plan Responses omits saved output-token and temperature preferences.
Do not rely on these as caps. AW refuses numeric constraints, values with
restricted writers and explicit Session values (including `--model-max-tokens`)
for those settings before refresh.

The Chat Completions adapter remains separate. ChatGPT-subscription OAuth is **never** passed through that adapter: it uses the dedicated Responses adapter with `store:false`, provider-private reasoning hidden from UI/journal, and same-provider opaque encrypted continuation only where needed inside an active tool loop.

## 7. Advanced personal-device inference

Keep the existing advanced namespace:

```bash
aw device key ...
aw device grant ...
aw device run ...
aw device receipts ...
```

This exists for the separately trusted personal-inference executor and credential-custody boundary. Normal users should eventually configure accounts/devices through higher-level UI/settings rather than manually operate these commands.

## 8. Help organization

`aw --help` should remain compact:

```text
aw — agentic workspace

Usage:
  aw [OPTIONS] [PROMPT...]
  aw <COMMAND>

Everyday:
  workspace    Open and manage Workspaces
  web          Open the browser Workspace
  attach       Attach to a running local aw Agent
  agent        Run this Machine as an AwNode

Resources:
  domain       Domains and federation
  session      Durable Sessions
  machine      Machines
  fleet        Fleets

Network:
  net          Pair, join and operate AwNet

Advanced:
  device       Personal inference executor and grants
```

Subcommand help stays similarly shallow:

```text
aw workspace --help
  open
  list (ls)
  create
  show
  rename
  archive
  delete

aw net --help
  pair
  join
  leave
  status
  peers
  serve
  relay
```

## 9. Design invariants

1. Bare `aw` remains the lowest-friction path.
2. Immediate prompt execution is a top-level default action, not hidden under `run`.
3. Resource management follows noun → verb → arguments.
4. A first-class resource is not represented primarily by a boolean mode flag.
5. `--workspace-id` selects a Workspace for a run; it does not open Workspace UI.
6. `aw workspace open` opens Workspace UI and does not itself imply a model call.
7. Explicit CLI flags override profile/workspace/domain defaults.
8. Workspace/Machine/Fleet selection never silently changes account, payer or credential custody.
9. `aw agent` and all AwNet roles remain part of the single `aw` binary.
10. The CLI exposes simple common actions first and keeps durable IDs/policy machinery available without requiring them for ordinary use.


### Saved Agent selection in fullscreen

`/resume SESSION [BRANCH]`, Session-tree clicks and command-palette Session selection reactivate the selected durable Agent in its own saved working directory/tool root/profile/model binding. They do not reinterpret that Session under the currently active Agent's root. Real binding changes still require an explicit new/import/transfer flow; ordinary caller-supplied resume under a different root continues to fail closed.


### Inspect historical workflows

Use `aw review list` and `aw review show REVIEW` to inspect recorded review state and decisions. Use `aw team-template list` and `aw team-template show TEAM` for previously saved templates. The caller must still have the required Store access. Existing pending model reviews remain closed to approval and evidence release.

For new workflows, create Agents through the ordinary `agent` constructor or the attached `agents.create` operation. Supply their purpose in the selected harness and task. The calling application owns member selection, ordering, approvals and result interpretation. [SDK guide](SDK.md#select-a-new-agents-first-revision)
