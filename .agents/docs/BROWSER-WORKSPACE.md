# Browser workspace

## Read-only Agent tabs

The shipping Solid shell can open an explicit **Read-only view** beside a saved
Session branch. Selecting the branch itself still activates the current Agent
through the existing idle, draft and reconciliation guards. A read-only tab
never creates or activates a Session, calls a model/tool, or changes the current
Agent, composer draft or caret.

Private drafts stay with their branch:
- **Resume** or **New Agent** sets aside a saved private branch's unsent
  text, selection, scroll position and selected files or answer schema.
  This happens only after the owner confirms the switch. No prompt is sent.
- Find the **Draft** badge in Sessions or open **Command Center → Drafts**.
  **Resume** restores that branch's draft. **Inspect** leaves it untouched.
  The account/model selector is separate; check it before sending.
- Up to 16 inactive drafts of 128 KiB text each, in this tab's memory only.
  If full, resume a branch with a draft to swap. Reloading or losing access
  clears the affected drafts. Shared drafts and unsaved or folder-bound
  messages aren't stored this way. Moving or clearing them requires consent.
- An external switch keeps the current composer intact and blocks Send
  and publication to the new target. **Use draft here** explicitly rebinds
  it without sending. If this branch already has a stored draft, clear the
  composer to **Restore draft**, or explicitly **Discard stored draft**.
  The browser never merges them.

Each tab names an exact Store, owner lifetime, Session and branch. Titles are
labels. The owner retains one SQLite Store for unsaved browsing and subsequent
Session creation; a read does not reopen State or initialize persistence.
Authenticated requests independently check the trusted actor's current access
and exact branch identity. Native and browser readers share the public transcript
projection, which removes invocation receipts and provider-private context.

Tabs are memory-only, with independent Find, viewport and selection. At most
eight tabs retain at most 4 MiB each and 8 MiB together. Refresh rechecks access
even when the head is unchanged; denial, logout, source replacement and expiry
clear protected content and derived state. Closed tabs reject delayed replies.
Ordinary refresh runs every five seconds, with freshness bounded to fifteen
seconds from request start. Browser paths and cached descriptors grant no local
folder or execution authority. Files/Git containers are described below; docking
remains in the [workspace plan](../plans/workspace-views/TODO.md).

## Independent Files/Git views

Files and Git keep the same Explorer categories. Their view selector and
**New Files view** / **New Git view** controls open independent navigators;
closing a view removes its preview but keeps independent pinned tabs.
There are at most eight Files/Git containers and 32 total document tabs,
including the permanent Agent and its read-only tabs. Limits fail visibly and
preserve already-open views. Navigator state is memory-only. See the separate
cross-window handoff rules below.

Files stays under the explicitly granted startup directory. Git navigators may
independently select existing verified worktrees through opaque inventory
handles. Selecting a Git worktree changes that navigator only; it gives no
Files-root grant and does not retarget another view or the Agent. Browser paths
and display labels cannot open another server folder.

In the **Files** and **Git** tabs, select a file or change to preview it in
place. **Break out** (↗) keeps it in a standalone tab. The Explorer sidebar
and file search in **F1** open standalone tabs directly, leaving the full
preview intact. Opening the same pinned resource again focuses its tab;
staged and unstaged changes stay separate. Closing an active tab returns to
its originating tab if still open, including a Conversation dashboard.

Each navigator retains its own tree/list, query, expansion and Git mode/context.
Files List opens one directory at a time. Use **↑** to return to its parent.
Each File/Diff document retains its own Find, viewport and selection when
switching tabs. The exact read is an explicit snapshot; **Refresh document**
revalidates that same binding. An unchanged refresh retains the editor state.
If a local file disappears, the denied read clears its contents. Reselect the
file to retry its preview or exact pin through the original reader. Repeated
selections share a pending read. A name alone never
restores the old contents or attributes the new bytes to an Agent.
A delayed open fills only its original pending tab and cannot steal later focus.
Diffs stay with their original immutable Review after another worktree is
selected. Read-only documents never gain a composer.

Git diffs label **Before** and **After** with the original Git line numbers.
**⋯** separates excerpts, not consecutive source lines. Use **Previous hunk**
and **Next hunk**, or **[** and **]** with focus in the diff. Both sides
jump to the selected hunk where present. **+ / −** count displayed additions
and removals. **Partial** indicates a bounded excerpt, not the full patch.

**Reviewed** is a local marker on the open snapshot. It follows that document
between Git, the Code review dashboard and a standalone tab. An unchanged
refresh retains it. Closing the document, losing access or replacing its
content clears it. The marker never stages changes, approves a tool, or
sends feedback to the Agent.

**Reveal** in a preview or document selects its exact row, clears the filter
and opens the necessary folds. A deep search hit may read its parent once
and use List instead of crawling unloaded ancestors. Git requires the
original inventory and item. Missing, expired or ambiguous views are not
reopened by path. **Back to Document** returns to the still-open document
without resetting Find or scrolling. Tabs with matching names show extra
location details only while their read results remain available.

**Escape** from a contained preview returns focus to its row in the same tab.
On a narrow screen, the preview’s Back button also returns to the list.
Unlike Reveal, this keeps filters and the sidebar in place without a new read.

Independently pinned or delegated documents cannot be reparented into a
follower view. Compatible unpinned documents can move between views without
changing their original source, scope or immutable Review.

The owner retains the original Files capability and directory identity rather
than reopening its pathname. Every scoped read carries exact source and scope
IDs, with independent inventory IDs for Git opens. Closed views reject delayed
replies; logout and source replacement clear all protected view state. Confirmed
scope denial clears its documents, navigator data and derived editor state;
one unreadable file affects only that resource. Four physically outstanding
Files/Git reads, a 4 MiB reply limit and an 8 MiB Files/Git snapshot cache bound
work and retention. Hidden views retain editor state; closed or denied editors explicitly
scrub it before destruction.

## Choose a provider

In [local or trusted HTTPS mode](CLI.md#51-aw-web), open **Settings → Connections**.

1. Choose a saved connection or preset. Expand **ChatGPT subscription, Azure
   or a custom API** for other sign-in and endpoint choices.
2. Confirm the address. Choose **API key** and paste a key in the masked
   field, **Environment variable** and enter a variable name on the host,
   or **No authentication** for a local server that needs none.
3. **Test connection & load models** contacts the catalog without sending
   a prompt. Public catalogs may not verify the key. Choose a returned model
   or enter its ID manually. Check **Make default** if desired, then **Save
   profile**. Saving alone does not contact the provider.
4. Leave **Replace API key** blank to keep a stored key. Saving a replacement,
   switching authentication or removing the profile retires the previous key
   locally. Revoke at the provider separately if needed.

Temporarily paired browsers can select shared models but cannot manage keys.
On a remote host, use [trusted HTTPS](CLI.md#trusted-browser-standalone-https)
for owner Settings, or use `/connections` over SSH. Restart a temporary paired
listener to pick up changes.

On trusted HTTPS, **Settings → Devices & Access** lists browser profiles
with owner access, last activity and expiry. Choose **Pair another browser**,
then open the same address in your other browser and enter the one-use code.
Keep the panel open until paired. **Revoke** signs out the selected profile,
not the others. Only the host can change [launch defaults](CLI.md#saved-web-defaults).

Changing the API or base URL clears the key reference, model choices and
non-loopback HTTP permission. Editing the same connection keeps file-only
settings such as custom CA and token limits. Azure OpenAI uses a resource
origin and deployment name. [Profiles and limits](../../crates/aw-providers/README.md#choose-a-provider).

For a second server or account, select a profile and click **Add another connection**.
Only the API, dialect and address carry over. Give it a distinct name, confirm the
inference URL and choose its model and optional key reference. Leave the
default unchecked to keep your current selection. See [runtime URLs and limits](../../crates/aw-providers/README.md#connect-local-runtimes).

**Request dialect** controls wire behavior independently of credentials.
For a saved HTTP profile with a default model, review the local limits or
choose **Inspect cached model** to include matching observations and rate
source. This may verify the selected key locally. It does not refresh the
catalog or change an active Agent. Use [the model CLI](CLI.md) for explicit
refresh and serving variants.

## Use AW for daily coding

**Keep a separate Full build.** From the AW checkout on Linux, run
[build-daily.py](../../scripts/build-daily.py) in the development shell.
Skip the build step if the daily executable is already present and you
don't intend to replace it.

```sh
nix develop --no-write-lock-file -f dev.nix default -c python3 scripts/build-daily.py
export AW_BIN="$PWD/target/aw-daily/aw"
export PATH="${AW_BIN%/*}:$PATH"
aw --version
```

This is a local development build, not an installation. Ordinary Cargo
builds don't change it. Rebuild explicitly to update it, including after
a clean. Existing owners keep running their previous executable until
reopened. The exports affect only this shell.

If you already installed a Full copy, use its absolute path instead.
For example, to keep [v81 State](STATE.md) separate from earlier builds:

```sh
export AW_BIN="$HOME/.local/bin/aw"
export PATH="$HOME/.local/bin:$PATH"
export AW_BASH="$(command -v bash)" AW_GIT="$(command -v git)"
case ${XDG_STATE_HOME:-} in
  /*) export AW_STATE_DIR="$XDG_STATE_HOME/abird/aw/daily-v81" ;;
  *)  export AW_STATE_DIR="${HOME:?}/.local/state/abird/aw/daily-v81" ;;
esac
```

Use an empty private directory for the first launch, then the same
directory to reopen work. Never point v81 at an older Store.
In the intended project, use `aw w` for the terminal workspace or
`aw web --web-mode paired --web-listen 127.0.0.1:0` for the standalone
browser. Pick the repository, model and permissions before sending.
The paired Agent with per-write and command approvals below is a
different launch, not an implicit grant from browsing.

After a clean terminal exit, keep the same State and project directory.
`aw --session-resume` selects the most recently updated accessible Session
there. Use `aw --session-id ID` when you need a specific one. Review the
Session and model before sending another prompt.

**Try it offline first.** From the AW checkout with Python 3, Bash, Git,
Node, Xvfb and Chrome:

```sh
python3 -B examples/sdk-client/test_web_approval.py --aw "$AW_BIN" --chrome "$(command -v google-chrome)"
```

This runs the shipping UI on a disposable Git repository with a scripted
loopback provider. It finds a broken addition function, shows the failing
test, keeps its output open through a steer and follow-up, answers a question,
approves one fix, reconnects, retests and checks the dashboard against its source
turn. It creates and renames a dashboard, generates a separate tool-free
summary, drops the acceptance reply, switches views and recovers the
result without a second call or changing the draft. It reviews the diff
and declines a revert. From Minimal it opens Command Center, checks the
watched branch's read-only report and switches between private drafts,
including a backward selection. It reopens the original Session, stops a
required question and restarts again to inspect the hold. Declining the
confirmation leaves the hold in place. Confirming sends nothing. A new
explicit prompt gets a reply on the same Session without a second edit.
On Linux it also opens a fresh
standalone owner in a plain folder and a dirty subdirectory. Files stays
within the launch folder; Git requires an explicit checkout root. At that
root it reviews a linked worktree without moving Files. Browsing leaves
the owner Store empty of conversations. With a file pinned, it cancels
Settings, saves a loopback profile and sends the original draft. It checks
the saved roots, individual reads in a mixed Batch, Git comparisons and
file history across external edits, restoration, rename, replacement and
deletion. After that owner exits, native Activity opens the saved write
with tools off. Restarting the
browser owner does not reconstruct observations: even identical bytes
appear under **Other changes** when Git sees changes but no live owner
can attribute them. A paired Agent browser has no standalone file history.
The fixture does not use your repository or test a real model.

**Use your own repository only with an authorized provider.** Set `repo`
to its absolute path, `MODEL_URL` to the selected local OpenAI-compatible
base (including `/v1`), and `MODEL_ID` to a tool-capable model.
This example uses the `llama` profile, not automatic model selection.
The provider receives code and tool results. Each Bash command needs
approval but runs with **host user privileges**, not in a sandbox.
A shell command can write files independently of native write approval.

```bash
export AW_BASH="$(type -P bash)" AW_GIT="$(type -P git)"
case ${XDG_STATE_HOME:-} in
  /*) state=$XDG_STATE_HOME/abird/aw/daily-v81 ;;
  *)  state=${HOME:?}/.local/state/abird/aw/daily-v81 ;;
esac
run=${XDG_RUNTIME_DIR:?}/abird/aw/daily
(umask 077; mkdir -p "$run" "$state")
daily() {
  "$AW_BIN" agent --web-serve --web-listen 127.0.0.1:0 \
    --server-control --server-control-turns --server-control-writes none \
    --server-socket "$run/owner.sock" --state-dir "$state" \
    --workspace-directory "${repo:?}" --tools-root "$repo" --web-workspace \
    --web-allow-tools --tools-mode full --tools-allow ls,find,grep,read,write,bash,ask_user \
    --web-approve-write --web-approve-bash \
    --provider-profile llama --provider-base-url "${MODEL_URL:?}" --model-id "${MODEL_ID:?}" "$@"
}
daily
```

- Keep both private directories outside the repository. Use one owner.
  Open the printed loopback URL, enter the one-time pairing code from
  the terminal, then select **Agent**. Inspect **Command output** under a
  Bash result (bounded, plain text). Review each command and proposed
  replacement; check **Git → Changes → Unstaged** after the retest.
- Reconnect at the same URL while the owner runs. Before switching
  Agents or stopping this owner, save the Session ID. In another terminal
  on the same account, run:
  `"$AW_BIN" attach --server-socket "$XDG_RUNTIME_DIR/abird/aw/daily/owner.sock" --attach-snapshot | python3 -c 'import json,sys; print(json.load(sys.stdin)["saved"]["session_id"])'`.
- Switching Agents retires the original control socket. Returning to
  a tab does not restore its authority to answer questions or approve
  Tools. Once idle, stop the owner. In the launch shell run
  `daily --session-id "$saved_session_id"` with the saved ID and pair
  again. Inspect unknown effects. Do not resend an uncertain approval.

## Find and reuse a prompt

In a saved, idle, single-owner Conversation, open **Find → Prompts**.
Choose **Human messages**, **My messages**, **All-human Turns**, another
origin or a namespaced tag such as `plugin:ralph`. Enter optional text and
select **Search**. Matching is literal and case-sensitive. The newest 64
matching inputs are available through **Previous** and **Next**.

- **Show Turn** focuses the original exchange. **Use as draft** copies
  only the selected text into an empty private composer. It never sends,
  replaces a draft or reattaches files.
- Human messages include human steers in mixed Turns. All-human Turns
  excludes a Turn with even one unknown or automated update. A fresh
  private browser submission, incorporated answer, steer or unedited
  queued follow-up carries its source through restart. Replaying a receipt
  can't relabel a Unix submission or previously staged draft.
- Search uses the exact displayed saved history and current permissions.
  Results clear on a view change. Team and shared views don't offer
  private origin search. Ordinary Find searches the displayed conversation.
- A verified private local SQLite owner also advertises `prompt-history`
  on its native socket. `aw attach --attach-command` can issue
  `prompt_history` with the same instance, revision, Session, branch,
  filter and search. It returns positions and origins, not prompt text.
  This is not a grant to remote or team clients.
- For a pinned [authorized remote Agent](CLI.md#protected-remote-agent-reader),
  **Find → Prompts** sends the filter and search text to the remote owner.
  Only visible opening prompts in the exact committed window qualify.
  Previous, Next and Show Turn use returned positions, not a second
  transcript. No hidden steers, private labels or draft transfer. Refresh
  after a changed view; expiry or lost access clears the results.

## Recover a prompt, steer it, queue a follow-up or stop its run

For ordinary private prompts the composer saves one opaque request UUID in tab storage before sending. If acceptance is uncertain, **Check receipt** looks up the original under the current actor's access to its Session. A settled receipt can open its original Session and branch from a different active Agent. Opening the original is explicit. A lookup does not run the model.

A receipt miss describes what the owner can see at lookup time. Explicit retry uses the original in-memory body only while its owner, actor, target and revision still match. Editing a different draft while checking the receipt preserves that draft on the page. Reload restores only the UUID. If tab storage is unavailable, recovery remains on the open page.

**Stop** in Conversation addresses the run ID and owner instance observed together. A changed instance requires a fresh snapshot. Conversation shows the pending prompt, streamed answer and tool records for the current run. [Qualification and remaining live interactions](../plans/live-programmable-harness-2026-11-28/CODEX_PARITY.md#l5-implementation-checkpoint)

The single-user `aw web` workspace can use its owned disk Session. A paired `aw agent --web-serve` started with a Unix socket can use its shared foreground Actor. For an eligible private prompt on either Linux owner, Conversation offers **Steer** beside **Stop**. Type the change in the composer and click **Steer** while the original Turn is running. The owner stages that text for the exact Turn and applies it at an eligible boundary. **Check status** distinguishes acceptance from application. A lost response can be looked up after reload by the original prompt and gesture IDs. An explicit retry uses the original text and plan revision while they remain in the tab. A different draft stays in the composer.

**Queue follow-up** sends the draft to the same Agent as a separate Input
without interrupting the current Turn. Once the owner confirms the Input
is pending, you can queue another. After success, the live owner can start
that Turn’s unchanged follow-ups in order, even if the browser disconnects
while access remains valid. Conversation shows the follow-up Turn’s busy
state and result, but not live **Steer** or **Stop** controls for it.

Each tab keeps the latest follow-up and steering keys separately.
**Check status** reads the original receipt. It reports a Turn number only
when the journal links that exact Input to a Run without an intervening
move or edit.

A settled delivery does not imply a successful answer. Status uses the
exact visible Session, branch and Turn, never the most recent reply.
Cancelled, incomplete and failed Turns are distinct. Without matching Turn
evidence, the result stays unconfirmed. A failed Turn or one requiring
inspection does not automatically consume the next queued Input.

**Stop** leaves pending follow-ups queued. After an owner restart, reopen
the original saved Session and branch. Review any outstanding file, process
and other effects across the Session before choosing **Acknowledge inspected
effects**. This can close the preceding Actor Input only when the journal
proves its terminal outcome. It never starts a successor. A failed Actor
owner also requires a restart and a fresh check. The receipt’s **Resume
follow-up** can run only the original pending revision (1). Even a move
rules out Resume, not inspection. [Stock queue check](../../examples/sdk-client/test_web_followup.py)

This path uses the Agent’s bound account and model. A paired HTTP-only owner without an attached Actor, memory-only Sessions, alternate accounts or models, imported Sessions, prompts above the 64 KiB Actor limit and retry operations keep their existing submit behavior. On restart, a receipt for an Actor-backed prompt identifies its original Input. It gains a Turn ID once the journal starts that Turn. A stopped pre-dispatch Input is interrupted and the branch can accept a new explicit prompt. Execution whose effects might have begun requires inspection. [Stock owner qualification](../../examples/sdk-client/test_web_steer.py)

### Manage pending browser follow-ups

In an authenticated browser, choose **Open Queue** beside the composer
on the current saved, idle private Agent. It lists pending follow-ups and
any outstanding delivery registered through that Agent’s private browser composer. [Native pending
controls](CLI.md#manage-a-pending-follow-up) can’t change these Turn-bound items.

- **Hold** blocks future Turns for this Agent, including new prompts and
  queued follow-ups. You can still edit, move, copy or drop pending items.
  **Resume** under **Future Agent Turns** reopens admission without sending
  anything. This is distinct from resuming a specific follow-up. Refresh
  the list if the Agent changed or a reply was lost.
- **Check limits and retries** shows any budget hold for the next ordinary
  Turn, the failed head’s recovery notice where available, and up to 16
  retry waits with their current ceilings. Private Session and Agent rows
  show used, held and remaining amounts and renewal times when known.
  Shared or mixed usage is not disclosed. Times are local. A due time is not permission
  to run. The check neither claims work nor reveals shared balances.
  **Stop retry** disarms that Turn’s wait, not a running Turn or the Queue.
  If the reply is lost, check again instead of resending the change.
  A verified private socket can offer the same limits through `queue_status`
  and separately offer `queue_control` for Hold, Resume and Stop retry.
  [Local delivery recovery](../../crates/aw-client/README.md) uses the
  original prompt and gesture, not a browser editor registration.
- Select a row by original Turn and revision to preview its text. Opening
  the list alone does not fetch the text.
- **Move up** / **Move down** change the order. **Edit → Save** replaces
  the queued text, not your draft. Both advance the item’s revision.
- **Copy to draft** fills an empty private composer without sending or
  removing the follow-up. Confirm **Drop…** to remove it without changing
  your draft.
- **Next** marks the actual mailbox head. If another Input blocks delivery,
  even the first visible row won’t have this label. Preview **Next** and
  choose **Run next** to request just that revision, including after a move
  or edit. Like **Resume follow-up**, it requires the original account and
  model, current permissions and no unresolved effects.

**Unsettled follow-up** appears separately, even after a reload:

- **Preview unstarted text** requires proof that the Run never started.
  **Move to draft** asks for confirmation and copies to an empty private
  composer before asking the owner to retire that revision. If the reply
  is lost, refresh before sending. Preview alone leaves custody unchanged.
- **Check and close delivery** checks an accepted Input against its own
  attached Run. Closing a recorded failure isn't an answer. Neither action
  resends the prompt or runs the next follow-up. If the evidence is
  ambiguous, inspect the original Turn instead of resubmitting.

If the original request was interrupted, the preview identifies that Turn.
Check its outcome before reusing the text. You can still manage the item,
but neither **Resume** nor **Run next** clears the interruption.

After a local restart, use **Run next** rather than **Resume follow-up**
if the same personal profile was registered in a different order. It can't
transfer the prompt to a different account or model.

If the Run reply is lost, use **Open Queue → Check delivery** while the
page stays open. It checks the revision you selected, even if the row has
left the Queue. **Show Turn** requires a journal link to the original Turn
in this conversation. Neither checking nor running one item drains the rest.
Refresh after a lost edit, move or drop reply; don't repeat it blindly.

## Attach media to a private prompt

In Conversation on an eligible Linux owner, choose **Attach media** or paste a file into the composer. In a fresh `aw web` workspace, select a personal account and model in Settings. The first submission creates the Session with that selection. Send files on their own or add a caption. The model receives the caption first, followed by the files in the order shown. Remove a file from the draft to change the selection. The bound adapter and model determine which formats they accept. [Supported formats and limits](CLI.md#r12--machine-readable-stdout-and-stdio-rpc)

The owner stores the originals and their ordered digests with the keyed Actor Input. **Check receipt** recovers the same Input and Turn after a disconnect or owner restart. Select **Download** on a receipt attachment to retrieve its original bytes under current Session access. Filenames stay in the browser. The transcript and later Turns contain the caption and MIME labels. Send the file again to give a later Turn access. An interrupted Turn whose effects are uncertain stays available for inspection. [Stock browser-owner check](../../examples/sdk-client/test_web_attachments.py)

## Request a structured final answer

In Conversation, select **Choose answer schema**, pick a JSON Schema file of up to 64 KiB and send the prompt. You can include a screenshot on the same submission. Use a compatible OpenAI Responses configuration. The strict schema subset requires an object at the root, every property listed in `required`, and `additionalProperties: false` on objects. The owner checks the schema and the selected adapter before admitting the Input. [Schema validator](../../crates/aw-agent-core/src/output_schema.rs)

The receipt shows the validated JSON, a refusal, incomplete output or a validation failure. Token totals cover every recorded model round in the Turn, including rounds around tool calls. **Check receipt** recovers the original result after a dropped response, tab reload or owner restart. The HTTP submission accepts `output_schema` as a JSON object. Save the original `request_id` to recover through `POST /api/prompts/receipt` or the attached Rust client. [SDK](SDK.md#submit-ordered-text-and-media-in-rust)

## Answer a question during an active Turn

On a private Actor-backed web Turn, an application can grant the native `ask_user` tool. For example, `--tools-mode full --tools-allow ask_user,bash` selects questions and the shell for a paired owner with `--web-allow-tools`. The application supplies the question and any suggested answers. An optional call returns immediately so the Agent can start another read or command. A required call names the decision waiting for the reply. A background Job that has already started can keep working during the wait.

In Conversation, choose a suggestion or type a free-text reply in the question card and select **Send answer**. The main composer keeps its own draft. Reconnecting recovers open questions from the original Turn. The owner binds one answer to each tool call and delivers it at the next eligible steering boundary. An unanswered optional question closes when that Turn ends. A reply carries text and grants no permission to execute an action. [Stock coding workflow](../../examples/sdk-client/test_web_question.py)

For a required question, **Send answer** releases the waiting call. The next model decision receives the reply before selecting a dependent tool. **Skip and end Turn** stops that continuation. **Stop** also ends the Turn. While the required question is waiting, **Queue follow-up** and **Stop** remain available and the browser holds other steering drafts. A failed or cancelled Turn can still require effect inspection. The owner records the interrupted question as a Control call and retains any earlier Process records. By default the stock owner gives a tool up to 30 seconds, or the remaining Turn time if shorter. Refreshing the browser reconnects to the same live wait. After restart, use the original request and call IDs to check the outcome.

If **Stop** interrupted the question, restart the owner on that same
Session when prompted. Review the interrupted call and all earlier effects
before choosing **Acknowledge inspected effects**. This records inspection
for the whole Session. It does not answer the question, send your draft or
resume the Queue. Start a new prompt explicitly if more work is needed.

## Approve a native file write

On a private Linux web owner with SQLite, add `--web-approve-write` at launch and grant the tools the application needs. For a paired owner restricted to text writes, use `aw agent --web-serve --server-control --server-control-turns --web-allow-tools --tools-mode rw --tools-allow write --web-approve-write` with the usual provider and Session options.

Conversation shows the original workspace root, relative path and complete proposed replacement text before the native `write` starts. Select **Show escaped text** to inspect line endings and whitespace. **Approve once** releases just this proposal. **Decline** ends this Turn before the write starts. The proposal can wait for up to five minutes, bounded by the remaining Turn time and paired browser session lifetime. Reloading the tab or losing the decision response lets you check the original receipt. A consumed receipt records permission. The Turn's tool result records what happened on disk. After owner restart, an authorized client can inspect the outcome using the original request ID, call ID and proposal digest. The browser tab retains these identifiers for its original web origin.

The model supplies only `path` and `content`. With `--web-workspace`, if Files can read the original UTF-8 text under the same root when the proposal is made, the owner binds its length and SHA-256 to this approval. **Changes** compares that original with the replacement. A changed file blocks approval in the refreshed card. **Check file again** never changes the original condition. The native tool checks the bytes again at staging and publication, so even a stale decision from another tab cannot authorize different contents.

Without that initial read (including a missing file, a different root, a busy reader or a file outside the read limits), this is an ordinary replacement, **not** create-only. **Proposed contents** alone does not prove the destination is absent or unchanged. Decline if you require a comparison and cannot verify it.

After a successful repair, open **Git → Changes** and select the file under **Unstaged** to review the index-to-working-tree diff. If the list still shows its earlier state, select **Refresh Git**. That Git Review keeps its original lines on the same running owner, even if the file changes again. If there were earlier unstaged edits to that file, the Git diff includes them too. The approval receipt remains available across owner restart.

The launch flag applies to the stock local text `write` tool. Other granted tools, including `edit`, `patch`, binary writes and shell commands, retain their own authority. With approval enabled, a Graph cannot submit a nested `write`. Choose the tool list accordingly. [Owner workflow](../../examples/sdk-client/test_web_approval.py)

## Approve a Bash command

Start a private Linux web owner with SQLite and add `--web-approve-bash` to its Bash grant. This example uses the sandbox profile selected by the operator.

```sh
aw web --web-allow-tools --tools-mode full --tools-allow bash \
  --tools-root "$PWD" --tools-bash-sandbox "$PROFILE" --web-approve-bash
```

Conversation shows the command, working directory, and all supplied arguments, including initial stdin. The card identifies trusted host Bash or the selected Linux sandbox. **Approve once** releases that call. **Decline** ends the Turn before that command starts. A new command in the same Turn needs its own decision. After a lost response or restart, inspect the original receipt for the decision and the Turn’s Bash result for the execution outcome.

The option applies to direct Bash calls, including background Jobs. While review is enabled, Bash is unavailable inside `batch` and accepts only the stdin supplied with the proposal. Other tools keep their own grants. Use `--web-approve-write` as well to review native text writes. [Linux sandbox profile](CLI.md#run-bash-in-a-linux-sandbox)

## Ask a side question while a Turn works

In Conversation on a private Linux web Actor, select **Side question** or enter `/btw QUESTION` while the foreground Turn is running. The button opens a separate draft. The side request uses the original provider and receives the committed public conversation plus the foreground prompt text. Media bytes and in-progress tool output stay with the foreground Turn. The side question has its own recorded model attempt, and its answer stays in the side panel. The original command keeps running.

One side question can run at a time. A reload on the same live owner can recover the latest question and answer while the original Turn is active. Asking again replaces the previous side result. **Cancel side question** targets that question. The main **Stop** control ends the foreground Turn. When the Turn ends, the owner closes the side panel’s access to the result and settles any outstanding side attempt. The SQLite auxiliary journal retains the outcome, output digest when available, and reported usage. [Stock workflow](../../examples/sdk-client/test_web_side.py)

## Read-only File and immutable Git Review cross-window handoff

The active read-only **File** toolbar now has a **Move File to a new window**
action when the current File is loaded and its original scope is available.
It opens a separate browser page under the **same** human-owned AW HTTP
origin. The original File tab and its unsent Agent draft remain unchanged
until that receiver independently authenticates, reloads the retained File
through the scoped workspace read API, renders it and acknowledges the
short-lived handoff. Only then can the original owner approve release
of the sender's File tab. The receiver may continue read-only browsing and
refreshing after the original browser page closes.

The owner-side handoff is memory-only, with a 90-second ticket, a separately
registered receiving window and 24-window/24-ticket ceilings. The URL
fragment is removed immediately when the receiver starts. It carries
**only a correlation ticket**—never File contents, a root capability,
provider credentials, PTY leases or saved Sessions. The owner revalidates
actual paired/local browser authorization, exact source/scope/instance,
original physical File access and a single receiver before allowing
release. Denial/timeout/explicit receiver decline leaves the original
view intact. A lost acknowledgment is **unknown**, not confirmation;
an existing authorized read-only receiver view remains inspectable
without replaying effects or silently transferring additional authority.

After a lost Release response, use **Check handoff status** in the
original tab. It asks about that handoff only, never resends Release or
closes the source. Check the receiver before closing either tab. **Dismiss**
forgets the check, not the transfer. The proof lives only in the current
page and expires; replacing the original document invalidates it.

The same **Move Review to a new window** control is available for a
loaded, retained **immutable Git Review**. The owner rechecks its exact
Git source, worktree scope and Review ID on prepare, inspection,
receiver admission and original-tab release. The receiver creates a
read-only Review document by fetching that existing immutable ID,
not by replaying a Git inventory item, transferring diff text or
registering the original worktree as a new Files/Git navigator grant.
Existing linked-worktree scopes are supported by the owner, but do not
change the receiving navigator's launch-root permission. A stale or
evicted Review, replaced worktree directory or lost authorization
fails without silently moving anything.

Read-only Files and Git Reviews now also preserve **bounded
cross-window editor presentation**. The sender captures its Find query,
selected match, per-pane CodeMirror selection/viewport and keyboard focus
intent. The short-lived authenticated handoff carries this metadata and
a SHA-256 content fingerprint, **not** the document snapshot, DOM, browser
credential or root capability. The receiver independently loads the exact
authorized document, checks the fingerprint and restores Find/selection/
scroll/focus before accepting; the original File content is also checked
by the Rust owner before release. Changed/denied content keeps the source
view open. A confirmed rejection clears the receiving view before the
best-effort decline request. An interrupted Accept is not a confirmed
rejection or a successful transfer. Read-only CodeMirror content can receive
keyboard focus but remains non-editable. Scroll is clamped when the receiving layout differs,
and the two Git Diff panes may synchronize their offsets. Find queries
may contain private user-entered text, so they remain inside the existing
authenticated handoff, not in the URL fragment, browser storage or logs.

After the receiving File/Review is independently loaded and rendered, its
**Accept** response is not by itself a release receipt. The origin must
request a fresh confirmation, and the same accepted receiver must answer
using its original registered window proof. A heartbeat already in flight at
the owner before that challenge cannot answer it. The three-second ACK window
starts when the owner begins handling the heartbeat, not when a slow body or
permission check finishes. A pagehide attempts a same-origin keepalive retirement
to block reuse of the window identity; a missed retirement is not treated
as liveness. Receiver browser reload cannot silently reuse the stripped
ticket/old proof or restore an old view automatically. On missed/unknown
confirmation, the original File/Review remains available, rather than
claiming a completed move. This is a recent acknowledgment, **not** a
guarantee that a browser cannot crash immediately after sending it.

An explicitly paired browser can now choose **Pair another browser**,
display a one-use code valid for up to five minutes, and Copy or
**Cancel invitation** (which revokes the unused code on the owner).
The recipient separately pairs at the normal screen, receiving its
own random HttpOnly SameSite=Strict cookie. Both profiles share exactly
the **same owner principal, source/tool/account grants and expiry**, with
at most four paired browsers. Logging out from any browser revokes all.

A read-only File/Review also offers **Move to another paired browser**,
showing a temporary correlation-only `#aw-dock=` link. The receiving
browser removes the fragment, authenticates itself, and independently
reads/restores the exact authorized resource before the owner confirms
release. No pairing code, cookies, document bytes, provider secret or
execution grant enters the URL. Two real distinct-profile Chrome 155
File/Review runs passed, including cancelled-invite denial, separate
cookies, global logout, unchanged Git HEAD/index and zero execution
runs/receipts.

Pairing is a **same-owner presentation action**. A separately configured
[Team delegation](../plans/workspace-views/DELEGATED-BROWSER-AUTHORITY.md)
uses a different ticket and an exact recipient grant. Refreshing a delegated
File or Review after revocation (403) or ticket loss/expiry (404) removes
that reader’s cached content, including its Reviewed state. Other grants and
ordinary pins stay independent. A temporary transport failure is not a
denial. This check happens on read, not on an idle browser timer.

A recent ACK cannot guarantee continued liveness. See the
[crash and partition checks](../plans/workspace-views/TODO.md#handoff-checks--2026-12-27)
for same-owner behavior. Native PTY custody and individually revocable
paired profiles are separate concerns. No SQLite, JSONL or
native-layout migration, original Agent retargeting, Git write, provider
credential or model/tool admission is introduced.
See [Workspace views](../plans/workspace-views/README.md) for the
remaining gates and failure semantics.

## Current Phase 62/63 Solid Agent parity and rich rendering

The active root remains the compiled SolidJS application. Phase 62 carries the server-authored loaded `[Context]` / `[Skills]` resource projection and typed status/session information into the Solid Agent surface without letting browser state invent provider/tool/filesystem authority. Browser-only projection metadata is never copied into prompt submission.

Phase 63 keeps Markdown rendering safe while adding tables, nested/task lists and strikethrough. Markdown image syntax is deliberately rendered as an **inert media reference** with an explicit user-clickable safe link rather than an `<img>` element, so rendering never auto-fetches remote media. Raw HTML remains disabled and unsafe destinations remain literal/non-clickable.

The post-Phase59 CodeMirror generation/document/theme fencing remains authoritative. A newly opened file starts at the top left; switching existing scoped views preserves their independent editor state.

## Workspace navigation

With [automatic access](CLI.md#51-aw-web), a network bind requires pairing
even for a browser on the host. Explicit `--web-mode local` gives all
reachable clients owner access without pairing on any bind. LAN HTTP
may lack `crypto.randomUUID()`; client and request IDs use the same UUIDv4
format with `crypto.getRandomValues()` in that case.

Both modes serve the same **SolidJS 2** application. The current Agent opens
first. Switching views preserves its draft and does not change execution.
Without an account and model, **Send** opens local setup or asks a paired
user to contact the owner. The draft stays unsent; setup never submits it.
Before the first saved session, **New Agent** returns to the empty conversation
without discarding a draft or requesting a reset.

- An empty conversation shows the welcome screen with provider setup and
  browsing shortcuts as available. **Browse files** and **View changes**
  open the corresponding browser without adding anything to the draft.
- Before the first message, **Start here** in Files or Git Changes focuses the
  existing draft and shows the owner’s launch folder. **Back to …** returns to
  the open tab. Browsing elsewhere neither moves the draft nor attaches files.
  Only the live folder already bound for execution is eligible. Other
  worktrees, branch snapshots and remote views are for browsing. **Send**
  checks the destination again before creating a Session.
- In a local file preview or tab, select text and choose **Ask about…**.
  With no selection, review the **entire file**. Check the relative path,
  version, bytes, recipient and working folder. Edit the question, then
  choose **Send with selection** or **Send with file**. Cancel leaves the
  original draft untouched. Setup never sends; reopen the review when ready.
- The question and previewed text become one private message (64 KiB total)
  in the conversation, not a live link. Existing context and tool permissions
  still apply. An edit anywhere in the file requires another review. Remote,
  delegated and shared views cannot send source this way.
- The header opens **Command Center**. The connection indicator
  opens **Machines**. In Explorer, **Sessions** or **Recents** stays above
  **Activity**, **Files** or **Git**. Recents revisits open tabs, not
  closed sessions. Collapse either section or drag the divider between
  them (keyboard: ↑/↓).
- **Minimal** hides the header, Explorer and document tabs. **Workspace** at the
  bottom or **F2** returns to the previous tab. The draft stays in place.
  Use **List open tabs** (⌄) to reach tabs beyond the edge of the screen.
  Same-named read-only tabs show the shortest distinguishing folder suffix,
  or a number for identical copies. Search the full local folder in **List
  open tabs** or **Open views**. Only a current local branch match supplies a
  folder; remote and delegated tabs never inherit one.
- **Settings** separates **Connections** and **Presentation**.
  Changing sections preserves unsaved form values.
- **Command Center** (header or **F1 → Show Command Center**, also in
  Minimal) brings together Sessions, open views, Automations and Machines.
  **List** and **Board** show up to 40 branches per page. Only the current
  Agent supplies live status. Its card previews the latest completed Agent
  report with the source turn and checklist progress. **Last turn complete**
  describes a reply, not the whole project. **Dashboard** on the card opens
  the current Agent even when a read-only tab is selected.
  **Run recorded** identifies a catalog entry, not proof of live work.
- In Command Center → Sessions, **Filter** switches between local sessions
  with open views and the recent branches of one authorized machine.
  The filter appears in List and Board with an Agents reader. It doesn't
  change the Workspace target, select a writer or move a terminal. **Refresh**
  rechecks that source. Unavailable or expired is not an empty inventory.
  **Inspect** opens a read-only tab; **Back to local draft** or **Esc**
  returns to the original composer only if its owner and branch still match.
- **Automations → Rules** (also **F1 → Show Automations**) groups the
  standalone owner's schedules by upcoming and paused. Search by rule,
  pipeline or binding. Expand a rule for overlap and binding details;
  **Refresh** reads the catalog again. Use native `/automations` to review
  pause or resume. Browsing rules neither starts a scheduler nor runs work.
- **Automations → History** or **F1 → Automation history** lists sessions
  started by automated work, not every schedule occurrence. In Sessions
  or F1, start a search with `#automation` to include only those sessions,
  e.g. `#automation daily`. Ordinary session searches omit them. Watch
  keeps explicitly watched branches from either list.
- **Open views** in List and Board shows read-only tabs with their source
  and any reported checklist progress. Search by machine, title, folder or branch.
  **Go to view** and **Dashboard** use that exact tab without switching the
  writing Agent or its draft. Unavailable tabs have no preview; open the
  tab to check access. Search stays in place while switching between
  pages and clears when you close Command Center.
- In **Sessions**, **Command Center** or **F1 → # Sessions**, combine words
  from the title, folder and branch in any order, e.g. `orbit review api`.
  Each result must match all words on one branch and its session. Open
  read-only views in Command Center also match their machine label.
- Explorer pages by session in Tree (20) and by branch in List (40).
  Expand a session to see branches, nested forks and delegated sessions.
  Matches whose parents are filtered out stay visible at the top level.
  **Current** reveals the writing Agent’s branch, using `#automation` if
  needed, without reopening it. **Esc** in the search field clears a nonempty
  query first. Collapsing matches leaves the unfiltered tree unchanged.
- Command Palette shows 60 results per page. Use **Prev** / **Next** or
  **Page Up** / **Page Down**, then arrow to a result and press **Enter**.
  Paging alone never selects a branch.
- **View** in Explorer and **Inspect** in Command Center open a read-only
  tab. **Go to tab** revisits the same branch without opening another copy,
  including while it loads. Find and scroll stay with the tab. Remote Agents
  also match the exact machine, scope and grant lifetime. A stale tab needs
  a fresh authorized read; delegated views stay separate.
- **Back to results** (or **Esc** on the selected tab) restores the most
  recent Explorer or Command Center search, view mode and reading position
  used to inspect that branch. It follows the branch across pages, focusing
  search instead if the action is no longer available. The tab stays open.
  Closing it discards its return point.
  **Resume** requests the exact branch under the owner's normal checks.
  Opening a workspace view from Minimal reveals the workspace.
- **Watch** in the browser remembers up to 128 private branches in this
  tab only. Reloading, losing access or changing stores clears the affected
  entries. A renamed branch stays on Watch by ID; a same-name replacement
  does not inherit it. Watch neither starts work nor refreshes transcripts.
- **Conversation → Dashboard** or **F1 → Dashboard · Overview** keeps the
  conversation and draft visible. **Now** opens Activity. **Summary** and
  **To-do** show the current branch's latest [Agent report](WORKSPACE.md#agent-progress).
  Select its turn number for the original reply. **List → Remaining only**
  hides checked items. **Board** groups items by To do and Done.
  **Related branches** opens read-only views of the delegating branch or
  children of this branch. **Back to Dashboard** returns to that row.
  Reports are read-only. They follow completed replies,
  not partial streams or tool events. **Esc** inside the panel closes it.
  On a pinned local or remote Agent, Dashboard uses only that pin's
  visible history. There are no draft, model or disclosure controls.
- **+ New** creates a [named dashboard](#named-dashboards) with its own
  prompt, model preference and checklist layout for the current branch.
- **How to update this dashboard → Draft an update request** is available
  with an empty, idle private composer. Edit the example and send it as a
  normal message. No model runs just because the dashboard is open.
- **Summarize with a model…** opens a [separate branch summary](#branch-summaries).
  It uses its own account, model and prompt, not the composer.
- The **Activity** tab shows the current Agent’s work and up to 64 recent
  turns / 128 recorded tools. **Problems** includes turns that completed
  after a failed, interrupted or denied tool. Select a turn to inspect its
  prompt or a recorded tool to focus that call in the conversation.
  **Back to Activity** or **Esc** on the target returns to the filtered row.
  The live list prioritizes running and failed calls in its 16 slots.
  A call follows settlement only when the same Turn and call still match.
  **Dashboard** shows reported checklist progress. **Now** prioritizes
  reconciliation, approvals and questions ahead of running tools. With tool
  details enabled it names a single running tool and its execution site, or
  counts simultaneous calls. Opening the conversation decides nothing.
  The status button opens Activity in Explorer. On a pinned Agent this
  shows only the pin’s read-only history. An unavailable pin never
  redirects the jump to the writer.
- In **Activity**, use **This Agent**, **With descendants** or **Entire
  family** to scope [recorded delegations](#activity-and-session-metrics).
  **Inspect** opens a read-only branch. **Back to Activity** or **Esc**
  returns to the same family scope and branch without activating it.
- Conversation follows new output until you scroll up. **Jump to latest**
  resumes follow. The dashboard uses the same transcript and composer.
- **Find in conversation** (magnifier, palette or **Ctrl/⌘+F**) searches
  displayed text, including inline Markdown but not collapsed tool output.
  **Enter** / **Shift+Enter** cycle forward / backward. **Esc** closes
  Find and returns focus. The count shows **+** beyond 4,096 matches.
  Conversation and pinned views keep independent searches. A live update
  refreshes matches without jumping; changing the current branch clears
  its query. Focus a diff to search code instead. Search text stays local.
- **Files** and **Git** pair a navigator with a preview. Explorer can show
  the same view, sharing its selection and filter, or a different one.
- **Dashboard → Code review** arranges Conversation beside the selected Git
  preview. Open it directly from that preview or **F1 → Dashboard · Code
  review**. Use **Overview** to return to the report. On narrow screens,
  choose one pane at a time. No separate Review tab or second draft.
- With the owner's terminal grant, Code review also shows a local terminal
  pane. **Open local terminals** in the tab bar or **F1 → $** opens a
  closable grid of existing terminals. Neither view starts a shell.
  **Start terminal** runs on the local owner, not a remote Files/Git target.
- In a standalone local Linux owner view, **Files** starts on **All files**.
  Pairing to an Agent doesn't grant this owner's file history. Once
  work starts, **Touched** shows the last observed `ls`, `read`, `edit` or
  `write` per path. A listing counts only the directory. Successful local
  Batch nodes count individually, even in a mixed result. No human browsing,
  shell tracing, late background work or reconstructed history. Observations
  stay in memory until the selection changes, resets or the owner exits.
- **Changed** checks current text against observed edits, not Git HEAD.
  Restoring the starting version removes the edit from Changed, not Touched.
  **Edited · difference unavailable** means a version could not be verified.
  **Other changes** includes unrelated Git paths and mixed or superseded
  edits. A staged and unstaged path appears once here; **Git → Changes**
  still has both entries. Refresh to check external edits. Filtering keeps
  the document open; **Reveal in All files** returns to its location.
- File previews and standalone files in that view share three perspectives:
  - **Source** keeps the opened snapshot, Find and scroll position. Refresh
    explicitly to reread it. The other views flag a newer or different file.
  - **Changes** shows one observed edit at a time. Only direct edits can
    supply exact old/new fragments; these are not whole-file diffs. Batch
    edits show version endpoints, not guessed replacements. Use **Check Git**
    for independent staged and unstaged comparisons.
  - **Activity** shows up to 32 observations per path (128 paths), newest
    first. **View edit** selects that observation. Batch rows include the Job
    and one-based node. A linked turn jumps to the exact direct or parent
    tool row in Conversation. Unmatched calls have no link.
- **Machines** shows admitted capabilities, expiry and shortcuts to
  open documents and read-only Agent tabs on each machine.
  Browsing a target never redirects the Agent, authorizes a new
  directory or starts a shell. Remote Agent discovery is a separate action.
  The bottom bar identifies the Agent location, not the browsed checkout.
  Numbered labels distinguish same-name targets. Only **@ Files** sends a
  palette search to the selected remote folder.
- In Explorer, ↑/↓ and Home/End move between rows. ←/→ collapse or expand
  a folder or group; Enter activates the focused row.
- Resize Explorer by dragging its divider or focusing it and using ←/→
  (Home/End for minimum/maximum). The width is browser-local.
  On narrow screens, open Explorer from the menu and dismiss it with Escape.
  The conversation remains mounted.

Sessions are a real searchable branch tree/list: each saved Session can expand to its durable branches/forks and selecting a branch changes the current view through the existing revision-checked API. Files is a lazy rooted tree/list with bounded server-side filename/path search; `.git`, build caches and dependency directories are hidden from the ordinary tree rather than overwhelming the explorer. Git exposes clean segmented Changes / Worktrees / Branches controls, foldable change groups, and a Tree/List switch; Changes Tree is a real collapsible path hierarchy inside each change group. Human worktree selection changes only the Git inspection context; it does not move the Agent, Files root, provider, tools or model context.

Local single-user web still does **not** require pairing and may start with **zero configured models**. Settings exposes guided provider/model setup for **ChatGPT subscription**, **Ollama Cloud**, custom OpenAI-compatible **Chat Completions**, and custom OpenAI-compatible **Responses API**. The active Solid Settings surface also edits the canonical extension-owned `ui.status_lines` model (add/remove/reorder rows, above/below/fullscreen placement, row items) plus **theme** (`System` / `Light` / `Dark`), performance/TPS, TTFT, waterfall, thinking/tool visibility, TUI mode, padding and autocomplete. `System` is the default and follows `prefers-color-scheme` live; explicit Light/Dark overrides are persisted through the same `[ui]` configuration and reflected immediately without remounting the application. Ordinary profile saves make no provider request. Keys entered directly go to the [local SecretStore](CLI.md#manage-connections); profile metadata contains only a reference. ChatGPT subscription setup is the explicit exception because the user deliberately starts an OAuth login: it uses the supported Sign in with ChatGPT dynamic-registration + PKCE flow, stores tokens only in the local SecretStore, lists models only after authorization, and activates the selected model only after explicit confirmation.

The ChatGPT subscription route uses the dedicated Responses adapter; it is never routed through the Chat Completions adapter. Requests are stateless (`store:false`) and provider-private reasoning remains private. Opaque encrypted continuation items may be retained only inside the same in-flight provider tool loop and are not rendered or journaled. Changing endpoint/model never silently projects the old model-private context into the new endpoint.

The Solid root consumes the existing authenticated server APIs; it does not move filesystem/provider authority into JavaScript. Browser fields still cannot choose arbitrary roots, provider secrets, actor/payer identities, executables, environment variables, or generic fetch targets. Team/shared browser modes retain their explicit authentication/pairing boundaries.

Browser first paint is theme-safe and deliberately minimal. The HTML loads same-origin `/theme-bootstrap.css` and `/theme-bootstrap.js` **before** the Vite application, under strict same-origin script policy and the response-local stylesheet nonce described below. The bootstrap applies a cached presentation-only theme hint immediately, reconciles it with `/api/settings` when that local settings endpoint is available, follows system appearance changes while `theme=system`, and keeps `#root` hidden behind a **logo-only transparent Round Trip mark** until the theme promise settles. The app then cross-fades in with reduced-motion respected. Theme state in `localStorage` is only a non-secret paint hint to avoid first-frame flicker; provider/OAuth credentials and authority never enter browser storage. CodeMirror/Shiki listens to the same effective-theme event so already-open code and diff views recolor without reload.

Each root HTML response receives a fresh OS-random 256-bit style nonce, shared only by that response's `aw-style-nonce` metadata and `style-src` policy. CodeMirror supplies it through `EditorView.cspNonce`; Shiki emits class rules into a nonced stylesheet using validated theme colors and supported font-style flags. Code text cannot supply arbitrary CSS. Responses remain `Cache-Control: no-store`; static assets and API responses receive no style nonce. `script-src 'self'` is unchanged, and this change adds no blanket inline-style or style-attribute permission. The existing explicit workspace-surfaces `style-src-attr 'unsafe-inline'` exception for calculated geometry remains scoped to that opt-in mode.

The Solid shell uses the shared context request helpers. It does not mount
the old multi-group shell or its full context-transfer wizard.


### Post-Phase59 CodeMirror file-visibility hardening

The rooted browser `file` action was revalidated and already returns the complete UTF-8 text unchanged; the user-reported “line numbers only” failure was therefore a presentation/lifecycle bug in the active Solid CodeMirror surface, not a file-read/data-loss bug. `CodeFile` now gives `.cm-content` an explicit `var(--fg)` plain-text foreground, clears old Shiki decorations before async syntax work, generation-fences every highlight request, and applies a result only while the exact document and effective theme still match. A grammar/highlighter failure leaves readable undecorated text. When one mounted CodeMirror surface switches file identity, it scrolls to document start and explicitly resets horizontal scroll to zero, preventing a retained offset from leaving only the fixed line-number gutter visible. The tracked lazy `web/dist/chunk-code-surface.js` is rebuilt from this source.

## Enable only what the owner intends

```sh
aw web -C /absolute/checkout --provider-profile ollama --model-id INSTALLED_MODEL --web-workspace
# A second deliberate grant exposes unsandboxed owner-machine shell capability:
aw web -C /absolute/checkout --provider-profile llama --model-id SERVER_MODEL \
  --web-workspace --web-allow-terminals
# Add a known embeddable site; no arbitrary site URL is accepted from the browser:
aw web -C /absolute/checkout --provider-profile llama --model-id SERVER_MODEL \
  --web-workspace --web-site 'Docs=https://docs.example.org/'
```

These commands require a compiled aw. `--web-workspace` grants human Files reads under the explicit startup root and Git views of that checkout and its verified existing worktrees. It does **not** grant model tools. Browser terminal startup needs the additional owner flag and an interactive confirmation. The UI remains a numeric-loopback owner under its LocalWeb or paired/shared authentication boundary; neither this flag nor a reverse proxy supplies remote multi-user authentication.

Historical Phase-6 behavior required explicit **Open workspace**. Current local-single-user `aw web` mounts the workspace automatically; paired/shared modes may still use explicit capability-gated entry. No terminal or model is started by loading the shell. Surface SDK construction records trusted root/program/site capabilities but does not launch a process. Files/Git/session lists are fetched lazily by the mounted side panes and refreshed on demand; that human browsing still does not dispatch inference.

## Layout and usable content

The **current Solid root** deliberately uses one Explorer plus one primary content surface rather than reproducing the historical four-group desktop workbench. Browser geometry is presentation-local and responsive; it never selects another model/account/root. Agent refers to the **one current owner conversation/Session**; internal `chat` identifiers remain compatibility details. File and Diff tabs are read-only CodeMirror 6 surfaces, and syntax decoration is supplied by Shiki; the heavy editor/highlighter bundle is lazy-loaded only after a file/diff is opened so initial chat/workspace startup remains small. Diff uses CodeMirror MergeView over the exact cached review snapshot. Session/branch selection uses the existing idle/draft/reconciliation guards and is not a per-tab concurrent agent manager.

The older browser-local v1 reducer still models up to four content groups and 24 tab views for compatibility/reference use by retained advanced surface modules. That reducer is not the active Solid root layout. Native and browser layouts remain separate view-only schemas; no shared layout importer or cross-client layout synchronization is claimed, and the server does not receive a whole browser layout blob.

## Human file/Git reads

Files uses the explicit owner startup root, bounded read-only directory and UTF-8 file services. Navigating or reading does not advertise a model tool or inject source into model context. Symlink/traversal/hardlink restrictions are inherited from the Linux file implementation; this remains a trusted same-OS-user application, not a tenant sandbox.

Git has exclusive **Changes / Worktrees / Branches** subviews and **List / Tree** changed-file projection. The browser sends opaque inventory handles for open operations, not arbitrary Git commands, shell arguments or filesystem roots. Staged/unstaged records of the same path keep different identities. Worktree selection changes human Git scope and the initial directory of a newly created terminal only. It does not move the agent, its Files root, tools, provider or account.

The web adapter is **read-only for Git** in this slice. The native Phase 5 whole-file index update commands remain available, but are not exposed through the new HTTP action schema. Branch Enter still compares; it does not check out a branch. No browser fetch/push/commit/checkout/worktree creation/deletion occurs.

In the local owner's **Git → Branches**, **View files** opens the selected
branch's commit in a new read-only tab. **Browse HEAD** also works on detached
HEAD. Choose a recent ancestor or enter a full commit ID from that history
to open another tab. **Refresh** checks the ref without replacing the pinned
tree; **View latest** opens a new one. These tabs have their own file list
and Find. No Ask, Start here, terminal target or Agent context. Closing the
tab or replacing the Workspace source discards the view.

**Find files** searches regular files across the entire pinned tree, even
when you're inside a folder. Enter part of a filename or relative path.
Matching ignores case and treats characters like `*` literally. Use
**Previous** and **Next** for more results. Select a path to read it in
this tab; **Clear** restores the folder listing without closing the file.
This search never reads the working copy or searches file contents.

**Branch history** lists commits through this tab’s pin, 40 per page.
Use **Older** and **Newer** to browse without moving the pin. **Search**
looks through the whole pinned history for literal text in commit subjects
and bodies, or a commit ID (at least seven leading hex digits). **Clear**
returns to the latest page at the pin.

Select a row for its **Overview**, or choose **From** and **To** across
pages or searches and select **Compare files**. **To** starts at the pin.
Returning from a diff keeps the search, page and selections. **Back to
files** closes history and restores the file browser.

**Commit overview** shows the pinned commit. Use **All changed files** in
a historical change to inspect that commit instead. **Commit details** shows
the recorded author and committer, timestamps with their original offsets,
and full message. Identities are commit text, not verified accounts. Messages
over 512 KiB or not UTF-8 text are unavailable. Collapse the details for
more room to review files.

**Browse this commit** opens the full repository tree at the displayed
commit in a new read-only tab. The original tab keeps its overview,
selected diff and history. This action is not shown for two-revision comparisons.

Select a path to open its first-parent diff, even for deleted files. Moves
appear as a deletion and an addition. **Previous** and **Next** page through
100 paths at a time. Unsupported paths, symlinks and submodules have no text
diff. **Back to files** or **Back to change** restores the previous view.

**Compare revisions** compares two entire trees without selecting a file.
Choose **From** and **To** from recent commits or open tabs in this checkout.
**Other commit…** accepts a full commit ID from the original tip's history.
**Swap revisions** reverses the direction. **Compare files** lists the net
changes, not every intermediate edit or just changes since a common ancestor.
Open a path for its diff. **Back to revisions** keeps the selection; **Cancel**
returns to the pinned file browser.

**History** loads changes to the open file through the displayed commit on
demand. **Older** and **Newer** page through that exact path, without following
renames. Select **Compare** on an earlier version to compare it with the open
file. A deletion is marked absent.

**Show changes** compares the selected commit with its actual parent, not
the preceding row. Merges use the first parent; a root starts from an empty
tree. The diff distinguishes an empty file from no file and shows executable
bit changes. **Back to history** restores the page and selected action. The
open file stays pinned.

**Compare commits** keeps the displayed file as the first side. Choose a
recent commit, enter a full ID reachable from the original tip, or select a
snapshot already open on the same checkout (including another branch).
**Swap sides** reverses the diff without reading again. Both sides stay
at the selected commits. An absent path is not an empty file; there is no
rename guessing, Files read or checkout. Git-only scopes also support this.

**Working copy** reads the same relative path through Files
only when the pinned commit belongs to the granted launch scope. The two
read-only panes show the commit and a captured working file, not the index.
**Refresh working copy** reads that side again without moving the pin.
**Source** returns to the commit and drops the working copy. Missing,
unreadable and binary files are unavailable, not empty. Git-only worktrees
cannot borrow the launch folder's Files access.

A diff is a cached exact review snapshot, not a live working-file promise. The current Solid CodeMirror surface displays it read-only. The retained historical workspace module and API provide row comments that append labelled feedback to the **unsent** composer, with conversation-target checks and cross-root feedback blocked. The user submits explicitly. Review caches cap at eight; inventories and source bytes retain the Git SDK's bounds. Expired handles require refresh and inspection.

## Terminal behavior and limits

The native `aw-terminal` service owns each real PTY. The browser receives bounded serialized screen cells/styles, not raw terminal escape sequences. The HTTP action worker pool and per-host resource mutex keep blocking file/Git/PTY work off the async request/render path. Ordinary terminal input goes to the shell; it is not a prompt or an agent cancellation.

1. **New terminal** requests a confirmed launch with an idempotency ID. The host grants the known root/program; the browser cannot supply an executable or environment. A failed/ambiguous launch is not automatically retried. Check Existing terminals before another launch.
2. **Claim control** acquires a 15-second memory-scoped lease for a browser-client ID. Other tabs can observe but must wait/release before typing or resizing. This is cooperative ownership between views of one authenticated principal, not multi-user identity proof.
3. Input is sequence-numbered. The server accepts the next sequence or the exact last duplicate, and rejects a changed/old/skipped packet. The browser sends one in-flight packet, preserves an uncertain packet and offers **Retry exact input** or an explicit **Discard unconfirmed input after inspection**. Discard removes the local pending packet, not already queued/executed effects; reclaim control before typing. Acknowledgement means queued, not that a command completed or its effects were rolled back.
4. **Fit active group** explicitly resizes under the control lease. Moving/hiding a group does not force a zero-size resize or spawn another process. **Older output / Live screen** read bounded scrollback. The view does not reconstruct a shell from log lines.
5. **Close view** hides it. Existing terminals reopen the same resource. **Terminate** is a separate confirmed action. Existing terminal entries expose Forget only after the resource exits, freeing its retained slot without relaunch. Browser disconnect or Agent only leaves the owner's shell alive; logout/authority expiry and owner shutdown request termination. Escaped/disowned processes can still require manual inspection.

The host retains at most four terminals, 64 launch receipts and 1,000 scrollback rows; web dimensions are 4–160 columns by 2–60 rows. Input queue and batch sizes are bounded. A missing/expired lease requires a new claim; unconfirmed old input must not be replayed under a new lease. Terminal control state/receipts are not durable across owner restart.

Visible terminal views poll canonical screen state at a bounded cadence (about 120ms), shared by views of the same terminal. No terminal poll timer runs when none is visible or the browser document is hidden. **The owner continues draining hidden PTYs**. Screen repaint is keyed to version, dimensions and scrollback, not every poll. This is deliberately a small screen-projection renderer, not xterm.js or a claim of complete terminal protocol/font/IME parity.

**A terminal is unsandboxed owner-OS authority**, regardless of model tools being off. Sanitizing environment/startup files does not prevent access to other files, sockets, network or credentials allowed to that OS user. Treat browser terminal grants with the same seriousness as a local shell; do not expose this development owner to remote users.

## Websites are bounded external content

The owner registers at most eight label/HTTPS-address pairs through `--web-site`. The initial profile rejects direct IP/localhost and common local suffixes, credentials, query strings, fragments and control characters. It permits dotted DNS names, but **does not prove their DNS resolution is public**. The trusted owner must choose appropriate destinations. No server HTTP-fetch proxy or site-control bridge exists.

Each page uses `sandbox="allow-scripts"`, without same-origin, forms, popups, top navigation, download, clipboard, camera or microphone permission. A separate aw-owned toolbar supplies the opened address, Reload, Suspend/Unload and Open in browser with `noopener noreferrer`. The CSP permits only configured frame origins; native app connections remain same-origin. Browser extension bypasses or stripping frame protection are not offered.

Many sites forbid embedding or require cookies/sandbox permissions this profile does not offer. Aw cannot reliably read a cross-origin DOM, current URL/history or detailed load failure. The status says **unverified page state**, and external-open remains available. Reload restores the configured opened address, not an unseen navigation URL. Rich Back/Forward, DOM extraction, screenshots and agent control are not implemented.

The frame DOM stays in a stable surface layer while group rectangles/tab membership change; moves do not remove/reinsert the frame or alter its source. CSS hiding keeps a live frame alive and can still cost CPU/network. Suspend/Unload and closing ask before discarding unknown form state. All pages, editor buffers and layouts are local memory in this slice; reconnect/locking disposes protected workspace views. No cookie, DOM, page history or signed URL is synchronized to teammates or a model.

This is a configured external Website surface, **not a development preview proxy/tunnel**. A local/remote app preview origin, runner mapping and mixed-content policy need a later explicit integration. A frame's localhost would mean the browser device, not the server; no attempt is made to make this silently work by proxying secrets.

## Activity and session metrics

Family scope uses the authorized session catalog. **With descendants** starts
at the current branch. **Entire family** follows the visible delegation chain
up to its root and includes siblings. Other forks of the current Agent and
its ancestors are not delegation edges. Multiple branches of a delegated
child are separate inspection targets, not separate Agents. **Refresh
family** rereads metadata, not transcripts. Only already open, authorized
local pins contribute report progress. A recorded state is not proof of
live work, a process exit or a parent waiting on its child.

The turn history and **Problems** filter stay with one Agent, regardless
of family scope. Activity filters the bounded history above, not the whole
Session. With tool calls visible, the current Agent also shows its latest
16 pending tools.
Read-only tabs list turn numbers and outcomes without duplicating prompts
or tool details in the sidebar. Activity does not fetch tool output, estimate
progress, or infer who changed a file. The older Activity Log and Session
Metrics modules are not a global audit trail or billing ledger.

Selecting these views performs no model call. External telemetry datasource adapters, chart dashboards, autonomous pipelines and metrics alerts are not part of this phase.

## Keyboard, accessibility and account continuity

**F1**, **Ctrl/Cmd+K** or **Ctrl/Cmd+Shift+P** opens Commands. **F2** toggles Minimal. Left/Right and Home/End move between document tabs. In the composer, Enter submits and Shift+Enter inserts a newline; IME composition is not treated as submit. Explorer controls are ordinary accessible buttons/selects and the mobile layout uses a drawer. Advanced embedded-terminal keyboard ownership rules remain those of the retained typed terminal surface when that surface is used; the Solid root does not invent a second terminal protocol.

The same submitter account selection and SDK journal are retained. There is no browser provider-token cache, secret-upload field, localStorage vault, or client-selected actor/payer authority. The only browser-triggered provider login is the explicit local-single-user Sign in with ChatGPT flow; OAuth access/refresh/ID tokens stay in the host SecretStore and only secret-free setup status/model metadata reaches the page. Shared layout/text/website/PTY authority is not inferred from having the same visible conversation. [Credential contract](CREDENTIAL-PLACEMENT.md).

## Validation

Run the shared product gate in [Build status](BUILD-STATUS.md), plus the
production Solid build when changing browser source (`scripts/bootstrap.sh`,
`npm --prefix web run build` with Vite 8, then rebuild `aw` for embedded
assets). Run `node --test tests/web*.test.mjs` for the browser suites covering
pure state, lifetime and rendering rules. Rust HTTP tests exercise the actual
owner against SQLite State, including transport boundaries, exact authority,
privacy, revocation and no execution effects. Real-browser acceptance must use
the shipping compiled assets and Rust owner; mocked API transport does not
establish that result. Commands, exact commits and completed acceptance belong
in the [plan TODO](../plans/workspace-views/TODO.md).

Native Windows/macOS execution, live provider/OAuth use, signing and publication
remain separate gates. [SDK](SURFACES.md) · [Web protocol](WEB-PROTOCOL.md).

## Phase 7 shared owner note

The same packaged browser workspace can also be launched through the explicit shared-owner/server modes described by the local-owner protocol. Their peer-validated native clients share one Agent/current execution view rather than creating a second SQLite owner. Those shared/paired modes retain their own authentication semantics; the separate ordinary local-single-user `aw web` path uses unpaired `LocalWeb` authority as described above. Provider secret values remain outside browser storage/config.

Browser logout revokes its access and terminates its browser surface host, but leaves the shared agent/native listener running. Closing a view does not shut down the owner. There is no shared draft or independent per-tab agent introduced by a second presentation. Existing website/terminal/surface trust limits remain.

[Local owner contract](LOCAL-OWNER.md) · [Local protocol](LOCAL-PROTOCOL.md).

## Named dashboards

- On a saved private branch, open **Dashboard → Overview → + New**. Name
  the view, choose **List** or **Board**, and edit one prompt for the summary
  and checklist. Choose a summary account/model now or at review. **Save
  dashboard** stores these settings in this tab only. It sends nothing.
- Switch between **Default** and named views in the dashboard picker.
  **Edit** changes a view; **Remove…** asks for confirmation. A view with a
  tracked request or result must first be cleared through its summary dialog.
- **How to update this dashboard → Draft dashboard prompt** puts the prompt
  into an empty private composer for you to edit and send. This uses the
  conversation's model. A completed Agent report is shared across views.
- Alternatively, use **Summarize with a model…** for a separately reviewed
  call. Changes during review apply only to that request. Each view keeps
  its own request or result for the current branch revision. Switching views
  never generates or retries a summary. Activity remains the factual record.
- Up to six named dashboards per branch and 32 per tab. Settings follow the
  branch across turns and Resume while it remains in the authorized catalog.
  Reload, loss of access or owner change clears them. Read-only pins never
  inherit a dashboard prompt, model selection or separate result.

## Branch summaries

1. On an idle, owned, saved branch with conversation history, open
   **Dashboard → Summarize with a model…**. Not available on imported
   branches, shared drafts or while reconciliation is required.
2. Choose a permitted account/model and edit the prompt (4096 UTF-8 bytes).
   The owner supplies fixed evidence-handling instructions. Use the
   [report format](WORKSPACE.md#agent-progress) for a checklist; other
   output displays as plain text.
3. **Review evidence** saves an immutable plan with the owner. Inspect
   the branch revision, prompt, evidence (including tool records), digest,
   inference executor and payer. This uses the branch's current context
   projection, not earlier pre-checkpoint history or the unsent draft.
4. **Send evidence & generate** authorizes one potentially billable call.
   No tools, chat turn, automatic retry, attachment or checkpoint. Device
   accounts may also require local approval of the displayed digest.
5. **View on dashboard** shows the result for this branch revision.
   **Show Agent report** switches back to the latest qualifying reply.
   **Remove from dashboard** clears the local preview, not the owner's
   saved result.

Keep the request ID. Closing the dialog stops status checks, not generation.
**Check summary status** inspects the original request. After reloading,
use **Look up a previous summary** with the ID on the same branch revision.
Cancellation is a request, not proof of zero usage. Inspect an uncertain
outcome before authorizing another call.

Changing branches or advancing the branch clears the separate preview.
On denied history, **Check access** refreshes without generation.
**New private Agent** confirms an explicit reset using only the owner's
recovery revision. This does not undo prior disclosures or settle effects.
See [context operations](CONTEXT-FLOW-IMPLEMENTATION.md) for the underlying
owner commands; multi-source transfer and application aren't dashboard actions.
