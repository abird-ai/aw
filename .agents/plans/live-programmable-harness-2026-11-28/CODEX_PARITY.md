# Codex-style daily coding delivery

8 December 2026. Product delivery under HP-4/5/9/10. The first target is the shipping local AW workspace and original Linux owner. Pi-style extension SDK compatibility is last. The broader [roadmap and baseline](../../docs/AW-ROADMAP-AND-CODEX-PI-PARITY-2026-12-08.md) records previously executed qualifications. **Owner priority refresh (10 December):** this product lane is paused after native unstarted-text recovery. [Current execution order](../../docs/AW-LIVE-HARNESS-FULL-COMPREHENSIVE-HANDOFF-2026-12-10.md#10-current-implementation-order--workspace-views-first) takes precedence: Toolset and shared/Linux closeouts complete; Workspace views next, then DL-200; resume this lane afterward. The next-coding notes below are retained pending work, not the current project priority.

## Order and dependencies

| Deliverable | First usable result | Dependency |
|---|---|---|
| Interactive coding | Submit, reconnect, see progress, steer, queue, ask and answer inline, approve or decline a particular action. | Start with existing owner receipts and staged Inputs. |
| Image input and structured final answers | Paste a screenshot with a prompt and receive a validated, caller-selected JSON result. Plain text remains a supported case. | Start alongside interactive coding. Both capabilities can ship independently. |
| Isolated commands | Run a real repository test in an explicitly selected Linux sandbox, with bounded filesystem and network authority. | Can begin alongside the local client. Required before running hosted repository code. |
| IDE client | Select an unsaved range, ask AW about it, review a patch and apply it against the same editor version. | Consume the shared local interaction contract. Prototype selections and review independently of the sandbox work. |
| Hosted repository tasks | Run the same Agent in a disposable checkout at a pinned revision. Reconnect, inspect test logs and diff, and explicitly publish a draft PR. | Isolated worker, recoverable Jobs and a scoped repository connector. |
| Pi-style extension SDK | An independently installed TS/JS extension can supply a tool, use an authorized host call and survive reload or withdrawal. | Last in product priority. The existing HP-6 contracts remain its technical starting point. |

## L5 implementation checkpoint

- The shipping Solid composer now retains the submission UUID for the tab. After an ambiguous POST it looks up the original receipt under current Session authority. A missing receipt is a point-in-time result. An explicit retry can use the exact request still in memory. Reload retains the UUID only. The user can open the original saved Session and branch even after switching Agents.
- Headless Chrome dropped a POST before admission, verified that a receipt miss issued no second POST, then retried explicitly with the identical key and request. Chrome discarded the accepted HTTP 202, retained an independent draft through receipt lookup, switched Agents and recovered the settled original after reload. The Turn performed one real file write and made two loopback model calls.
- Both Conversation and Review use the observed owner instance and run ID for Stop. In Chrome a stale owner returned HTTP 409 and the run stayed active. The Review button cancelled that original Turn with one provider request and zero tool effects. With browser storage disabled, same-page receipt lookup still worked. An unsent draft survives same-page recovery; a full reload restores only the saved UUID when tab storage is available.
- The stock one-shot CLI and in-memory Rust Agent can send a validated PNG and require a final answer matching a caller-selected strict schema. The loopback Responses endpoint received the exact bytes on the original user message, including the round after a real workspace file read. The final typed object contained the unpredictable file marker. An image-only call returned plain text, and a 360 KiB string fit in a typed JSONL result. A schema mismatch failed with reported usage preserved. Truncated PNG, trailing bytes and an unsupported profile caused zero provider requests. The later private browser checkpoint below covers durable attachment recovery and paste. The durable schema checkpoint below extends this path. Live vision qualification remains open. [CLI](../../docs/CLI.md#r12--machine-readable-stdout-and-stdio-rpc) · [Executable check](../../../examples/sdk-client/test_responses_input.py)
- Ordered media now uses the same in-memory Agent and one-shot CLI. The [stock workflow](../../../examples/sdk-client/test_responses_input.py) verified both images and both captions through an actual file read and checked Chat Completions WAV and Gemini WebM bytes. Separate loopback requests delivered a WebP with its caption to Anthropic and a voice-only Opus WebM to Gemini as `audio/webm`. The native provider test also refused a hook-rewritten original message. [Supported inputs](../../docs/CLI.md#r12--machine-readable-stdout-and-stdio-rpc) · [SDK](../../docs/SDK.md#submit-ordered-text-and-media-in-rust)
- A separate stock SQLite coding Turn ran a failing Python test with the trusted local shell, read the source, changed subtraction to addition with one native edit and ran the identical test again. The next provider requests contained the actual assertion failure and passing marker. Five loopback requests, one changed source line. A sixth memory-only request returned the same result bytes under the selected schema. The later durable schema check below includes a file read. Repeating the multi-step coding task with a native Process Job and the schema on that same Turn remains open.
- On an eligible private Linux owner, the original browser request and Actor Input are admitted together in SQLite. The selected provider registration belongs to the original Agent. The journal links the native Turn after it starts. Conversation and Review expose **Steer** on that Turn. The owner publishes the selected staged Input through the existing keyed `inputs.add` and `inputs.send` operations. The tab can inspect acceptance and application separately. [Web admission](../../../src/web/prompt_input.rs) · [Owner operation](../../../src/web/composer_input.rs) · [Composer](../../../web/src/steering.js)
- The [stock web check](../../../examples/sdk-client/test_web_steer.py) held one real workspace Process open, discarded the steer response, recovered the original acceptance, replayed the exact request and rejected a changed body, an old owner and a different Turn. The next model request carried the original prompt, the steering text once and the real Process output. A separate read-only MCP client observed the exact Turn running, then read its completed marker by the same Turn reference. One original prompt, one applied steer, one Turn, one Process and two loopback model requests. After the owner restarted, the original prompt receipt and applied steering status were readable. Reopening or replaying the original submission caused no second execution.
- In Chrome 158 the actual composer submitted the original prompt and steered while its Process was running. Switching to Files while the initial status read was held issued zero sends. Back in Chat, a test wrapper discarded the owner's accepted steer response and held the recovery read while the user typed a different draft. The draft survived, the UI reported application, and a reload recovered the applied state by the original IDs. The run made one steering POST, executed one Process and made two model requests.
- A SQLite reopen before dispatch retains the original Input ID, interrupts the receipt and releases the branch for a new explicit submission. Dispatching or uncertain effects retain their inspection boundary. Exact cross-process continuation of an unstarted direct prompt still needs durable payload custody and revalidation of the original provider selection. The checked steering path covers the bound default provider on an owned durable Session. Single-user web can attach its own Actor. Paired web uses the original Actor shared with the native socket. Paired HTTP-only mode keeps its existing direct execution.
- **Queue follow-up** in Conversation and Review publishes a separate Input to the original Agent. Its receipt resolves the original staged Send and encrypted mailbox entry. Once the journal links that entry to a new Turn, the same receipt exposes its Turn number. The [stock browser and MCP workflow](../../../examples/sdk-client/test_web_followup.py) disconnected during a real Process. The owner completed the first Turn and started a second Process with no client attached. MCP observed the second Turn running and recovered its answer. Two distinct markers, two Processes launched once each, four loopback model requests.
- The same workflow with `--restart` stopped the first Turn during its shell Process. The follow-up stayed pending. A different Session could inspect the original receipt. Reopening the original Session still required inspection of the stopped Process. After explicit acknowledgment, Resume checked the original Actor Input against the cancelled journaled Turn before claiming the follow-up. A stale owner or view was refused. Dropping the Resume response still produced one follow-up Process and three model requests across both Turns. The hard-crash case with an interrupted original and uncertain effects remains outside this path.
- Chrome 158 exercised the shipping composer in two runs. With the Queue response discarded, the tab kept an independent draft and recovered the second Turn after reload. One Queue Send, zero Resume actions and three loopback requests. With the first Process stopped, pairing after restart issued no work. The original view offered separate inspection and Resume controls. Declining the inspection confirmation sent zero writes. Confirming it and then clicking Resume ran the follow-up exactly once. One Queue Send, one scoped acknowledgment, one Resume and two loopback requests. The browser model suite passed all 202 tests and an independent production build reproduced the embedded assets byte for byte. The locked/offline CLI built, strict Clippy passed for the CLI and Store libraries, and all 50 Actor-owner tests passed. The web group passed 105 tests with one ignored and the existing sidebar-width assertion skipped. The native Rust/MCP Turn observer also passed discovery, missed-Turn history, cancellation and receipt recovery with five fixture calls.
- An application can explicitly grant `ask_user` on a private Linux web Actor. The ordinary native tool publishes the wording and optional choices under its own Turn and call ID. A reply uses a single keyed staged steer and carries `question_call_id` and `answer` to the next eligible model round. The [stock question workflow](../../../examples/sdk-client/test_web_question.py) asked two questions and started a real shell Process while both were unanswered. A reconnected client answered one, lost the response, recovered acceptance, replayed the same answer and received a conflict for a different one. The original Turn used the answer once and returned the Process marker. The other question closed. A fresh owner recovered both outcomes and MCP read the original result. Four loopback model requests.
- In Chrome 158, a reload restored both question cards while the shell was running. A reply read started in Review and completed after a switch to Files issued zero writes. The user selected a suggestion in Chat, lost the reply and recovered acceptance. The main composer draft and a separate draft in the other question survived. The run issued one answer write and launched one Process. The browser model suite passed 203 tests and the production bundle was reproduced byte for byte. The staged Input Store test exercised an unrelated Add between staging and Send. The exact answer remained eligible under the new plan revision, while an edited, deleted or different item was refused. Strict Clippy passed for the Store, tools adapter and CLI libraries. Stock same-Turn steering and cold queue Resume still passed.
- A granted `ask_user` call with an application-supplied `wait_for` label can hold the next decision of the original private web Turn. A reconnected client observed an independent Process finish while the report still waited. A competing browser steer was refused before staging. On acceptance, the ordinary steering boundary denied the write proposed before the reply. The model saw the answer once, then wrote the report once. The [same stock workflow](../../../examples/sdk-client/test_web_question.py) ran answer, skip, Stop and timeout against an actual owner. Answer took four loopback provider requests. Each other outcome took two and produced neither proposed file. Restart recovered all four question outcomes without another model request. The failed or cancelled Turn remains visible alongside its effect-inspection requirement.
- Chrome 158 reloaded a Turn with one optional and one required question. With the answer POST response dropped, the chosen answer arrived once and the separate composer draft survived. Dropping the Skip response still ended the Turn before another model request. Queue and Stop remained available. All 203 browser tests passed. The Rust web group passed 176 tests with two ignored and its existing sidebar-width assertion excluded. The production assets built and strict Clippy passed for the CLI, Store and tools adapter. The stock tool deadline is 30 seconds. An unanswered wait currently belongs to its live owner.
- On a live private Linux web Actor, the [side question workflow](../../../examples/sdk-client/test_web_side.py) held a real foreground Process while the user asked which reference appeared in an earlier answer and which codeword appeared in the active task. A fresh client recovered both values after the accepted POST response was dropped. SQLite recorded the auxiliary's reported 17 input and 3 output tokens. A second side request was still at the provider when the main Turn completed with its original Process marker. The side journal recorded a cancellation without an output digest. Both questions stayed out of the main transcript. Five loopback model requests included the earlier reference Turn. In stock Chrome, literal `/btw` recovered its answer after a lost response and reload. A second side question was cancelled independently, and the original shell still finished once. The same exercise passed across Chat and Review with the workspace enabled. Each browser run made four loopback requests. Reconnect can recover the latest answer on the live original Turn. The all-feature Rust core library passed 150 tests (one ignored), all nine auxiliary integration tests passed, and the Store's native auxiliary integration passed. The Rust web group passed 176 tests (two ignored, existing sidebar-width assertion excluded). The reduced `web,client` library checked with its 16 dead-code warnings in web delegation.
- The private Linux owner supports `--web-approve-write`. With a Files grant on the same root, the approval card shows a diff against the hash-matched original or the observed contents of an unconditional replacement. The [stock approval workflow](../../../examples/sdk-client/test_web_approval.py) fixed a failing Python test and opened the unstaged Git Review. It declined a revert, then preserved a concurrent edit when a stale tab approved a conditional write. Another client recovered the repair’s original Git Review on the same owner. Restart recovered all three approval decisions after their HTTP replies were lost. Shipping Chromium reviewed the replacement, preserved a separate draft, opened the unstaged Git diff after the test passed, declined the revert and handled the stale-file warning. All 203 browser tests and strict CLI and Surface library Clippy passed at this checkpoint. The later [Bash review checkpoint](#review-a-bash-command-before-launch) covers isolated and trusted commands.
- Earlier browser checks preserved a separate draft during approval, recovered after a dropped response and approved the first write from a fresh single-user owner. Shutdown or expiry during review left the gated write unexecuted. The unfiltered Rust web group had 176 passes, two ignored and the existing sidebar-width failure. The adapter library had 358 passes and two failures in the existing `jobs_get` tail checks. The core library had 150 passes and one ignored. Strict Clippy passed for the core and adapter across all targets and features and for the CLI and Store libraries.
- The steering checkpoint passed 200 JavaScript tests, all 49 Actor-owner tests, all 25 Store-coordination tests and all 19 Store receipt integration tests. A second build reproduced the embedded web assets byte for byte. Strict Clippy passed for the Store and CLI libraries. The stock [Rust and MCP Turn workflow](../../../examples/sdk-client/test_owner_turn.py) also passed active-Turn discovery, missed-Turn recovery, history paging and exact cancellation. The Rust web group with configured Git and Bash passed 105, failed the existing sidebar-width assertion and ignored one.
- Earlier verification included 197 JavaScript tests, a reproducible Solid bundle, 146 Agent-core tests (one ignored), 119 tool tests, and 86 provider tests. The Rust web suite passed 105 with one ignored and one explicitly skipped. Its unfiltered run failed the pre-existing embedded-shell assertion expecting a 286px sidebar; the source at HEAD uses 292px. Strict Clippy passed on the selected core, tools and provider libraries. The full CLI built and the no-default-features CLI checked. Workspace formatting still reports unrelated baseline differences.
- Linux isolation passed in an unprivileged L5 KVM guest (Linux 7.3.7, Bubblewrap 0.12.0, UID 1000). The [repository check](../../../crates/aw-process/tests/sandbox_repository.rs) wrote `42` under the granted directory, preserved read-only source, hid the host-private file and denied a loopback connection that succeeded before launch. One [ordinary Rust Agent Turn](../../../crates/aw-tools-adapter/tests/sandbox_bash.rs) ran direct Bash to produce `21`, then a Bash node in `batch` consumed that file and wrote `42` under the same policy. Both Tool receipts succeeded. The full Linux one-shot CLI selects the profile with `--tools-bash-sandbox`. Its [stock workflow](../../../examples/sdk-client/test_sandbox_bash.py) wrote one per-run marker and recovered the original settled Turn, Bash call ID and exact output through fresh `aw session list` and `aw session show` processes. Two loopback provider requests served the entire Turn. The memory-only run completed the same operation with one write and no new state directory. The outer L5 and A1 connector environments deny the required `/proc` mount.

#### Isolated Bash cancellation and owner loss, 9 December 2026

Using the same stock CLI and guest, run `python3 examples/sdk-client/test_sandbox_bash.py --aw target/debug/aw --cancel`, then rerun with `--owner-loss`. In each run a Bash descendant ignored HUP and TERM, appended one unique marker and blocked on a FIFO. The guest opened a pidfd for that exact live process before the owner operation.

- **Cancel.** The Agent used the Bash handoff’s Job ID for `jobs_cancel`, then read the original Job with `jobs_get`. The terminal receipt recorded `bash cancelled`, `outcome=fail`, `exit=signal:15` and `stop=cancelled`. The descendant’s pidfd became readable. SQLite retained the completed Turn and the original tool receipts. Four fixture provider requests and one marker write.
- **Owner loss.** The original owner returned a running Job receipt with its canonical Agent, Turn and Job reference. The fixture killed only the CLI with SIGKILL while Bash was live and the next provider request was pending. The same descendant’s pidfd became readable. Fresh Session readers recovered the original Bash handoff and last running Job receipt. MCP Inspect on a new owner with socket writes disabled reported the Turn interrupted, provider dispatch unknown and reconciliation required. Reading the original finite Job returned `permission_denied/not_started` for the read. The Store has no terminal Process receipt for this run. Inspection preserved the original Turn history, one Bash invocation, one marker write and three fixture provider requests.
- Physical evidence covers the controlled descendant on Linux 7.3.7 with Bubblewrap 0.12.0.

#### Isolated Bash on private Linux owners, 9 December 2026

The same [stock workflow](../../../examples/sdk-client/test_sandbox_bash.py) passed with `--web` and `--web standalone` in the UID 1000 guest. In both runs the fixture removed the profile file after startup. The paired Agent switched to a new Session. Standalone web selected its first model in Settings. Each ran the repository check once, preserved the read-only input and host-private sibling, and wrote one marker under `build/`. A fresh owner with only `read` recovered the original keyed receipt, Turn and Bash result. Each run ended with two fixture-provider requests and one marker write.

Memory-only standalone web ran Bash before and after Reset with four requests, two writes and no Session state directory. A stock socket owner with `bash,batch,read` created a private child. Direct and Graph reads returned the same file content, and its Graph offered only `read`. With just `bash,batch` on the parent, the child received zero tools.

#### Review a Bash command before launch

The private SQLite-backed web owner accepts `--web-approve-bash` for trusted host Bash or the selected Linux sandbox. It uses the existing native approval path and the original Process Job runtime. The browser reviews the post-hook command and arguments, working directory and execution environment. Approval checks the original grant and command identity before dispatch. A reviewed Bash call accepts its initial stdin and cannot run as a nested Graph node.

In the unprivileged Linux guest, the [stock workflow](../../../examples/sdk-client/test_sandbox_bash.py) ran with `--web-approval`. The first Bash call waited with no marker on disk. The client approved it and discarded the response. While the second command in the same Turn was waiting, resubmitting the first decision returned its consumed receipt. Declining the second command ended the Turn with one successful Bash record. A fresh owner with only `read` recovered both decisions and the original Turn. Two fixture-provider requests and one marker write in total.

Chrome 158 exercised standalone web with trusted Bash. One fixture response proposed two commands with `parallel: true` and disjoint write hints. The card showed the first command, relative working directory and initial stdin. Approving it wrote the supplied marker once. Declining the second left its file absent. The Agent kept the scheduling hint in the approved call and removed it at the handoff to the single-node Process plan. The granted `batch` offered only `read`. The existing native-write repair workflow also passed, including decline, stale-file handling and decision recovery after restart.

### Interactive coding

1. **Recover the original submission.** Begin with the Solid composer. Save the scoped request identity and the information needed for exact recovery before sending. Reuse the owner's current-authority web receipt/fingerprint and exact result, plus Control `operations.get` for keyed Control mutations. Recover after an ambiguous POST even if the owner has already settled the Turn or the user has opened a different one. Distinguish an absent receipt from accepted, settled and genuinely unknown outcomes. Any explicit retry of an eligible absent submission uses its original key and request. Use the authoritative snapshot after an event gap. Keep sensitive prompt bodies out of general UI preferences. Preserve an unsent draft throughout. [Composer](../../../web/src/main.jsx) · [Web receipts](../../../crates/aw-store/src/journal.rs) · [Existing result reader](../../../src/web/native.rs)
2. **Expose steer, queue and cancel as deliberate actions.** `InputIntent::Steer { turn }` applies to that running Turn at the next eligible boundary. `Followup { after }` queues a distinct Input. Stage with `inputs.add`, then use `inputs.send` for the specific ID, each with its own stable key and the Input-plan revision. Offer them only on an owner that implements the operation for this target. Show whether a steer was submitted or applied. Cancel the exact Turn. A stale gesture can never redirect or cancel its successor. [Wire intents](../../../crates/aw-control/src/wire/inputs.rs) · [Host publication](../../../crates/aw-host/src/service/inputs.rs) · [MCP staged Inputs](../../../crates/aw-mcp/README.md#compose-staged-inputs)
3. **Support both directions of live Q&A.** When the Agent asks, publish a bounded question linked to the original Turn and call. The application supplies the wording, choices and free-text option. An optional question can return a pending handle immediately so the same Agent can pursue independent work. Deliver the user's answer once at a safe boundary. When the next step depends on it, keep that continuation waiting and show what is waiting. Preserve the main composer draft and live progress while answering inline. Reconnect restores unanswered questions. Handle repeated replies, skip, cancellation, expiry and late answers explicitly. For a **user-initiated side question**, reuse the tool-free, separately accounted `/btw` auxiliary. The shipping private web owner captures the effective provider on admission and reads committed public context when the user asks. The auxiliary runs while the original Agent is busy. It checks the admitted Turn and branch before dispatch and checks the source again before releasing the answer. The auxiliary journal retains usage and an output digest. A tab can recover the latest answer while its original foreground Turn is active. To use a side answer in the main Turn, the user can copy it into the normal composer and explicitly steer. [Current workspace side command](../../../src/workspace/owner.rs) · [Auxiliary model custody](../../../src/main_full.rs)
   For a required reply, identify the exact dependent operation before it starts. Independent Jobs can continue. For the first live case, the original Send receipt already distinguishes acceptance from application. Wake the dependent step on recorded acceptance, then let the existing safe boundary deliver the answer once. Waiting for ordinary steering to apply can deadlock because that steering boundary can come after the tool returns. The stock private web owner now parks the original native tool on one signal and checks its published Send. The wait lasts for the original tool deadline. Cross-process recovery needs the identity of the unstarted dependent work and a fresh check of its original authority.
4. **Resolve approvals before their effects.** Display the actual proposed command or file change, working directory or target, effects and requested scope. A clarification reply provides data. Granting authority goes through the existing policy admission bound to the exact call, arguments, approver and expiry. Suspend and resume the original pre-effect continuation. On approval recheck current grants and consume the decision once. Denial, revocation, changed arguments or expiry leaves the gated effect unexecuted. Keep observing other authorized work. A second tab can recover the first tab's decision. Start with a one-action approval. Any later remembered scope requires an explicit user choice and the same owner checks. [Policy admission](../../../crates/aw-store/src/policy_admission.rs) · [Current pending-tool behavior](../../../src/subagents.rs)

**Acceptance.** Extend the existing local coding workflow in the shipping browser. Fix a failing repository test, observe live tool output, steer the right Turn, and queue a separate follow-up. Ask for clarification and keep an independent read or test moving while the question is open. Answer inline without losing a typed draft. Drop the connection before an approval response reaches the client, recover the decision and verify one actual file change, the original receipt, the reviewed diff and the passing test. Exercise the denial path with zero gated writes. The earlier browser check recovered a pending run and settled Turn after a lost HTTP 202. The repository repair, approval, Git Review, passing retest and denial now run together. A single shipping-browser run combining these with steering, queuing and inline clarification remains open. [Previous browser run](../../docs/AW-ROADMAP-AND-CODEX-PI-PARITY-2026-12-08.md#what-ran-at-this-checkpoint)

### Images and structured answers

Use ordered input parts so text and images retain their relationship. Admit a pasted or attached image under the Session's authority, pin verified content by digest, and check type, encoded size and decoded dimensions. Reuse the existing media packet/delivery checks and model capability facts. Route the actual content to a qualified vision adapter. Recheck disclosure when rereading or replaying. Preserve older text-only Sessions and callers. [Media packets](../../../crates/aw-tools/src/media.rs) · [Model facts](../../../crates/aw-agent-core/src/provider/target.rs) · [Existing conversations](../../../crates/aw-agent-core/src/conversation.rs)

The private Linux browser owner now admits the caption and ordered media with the keyed Actor Input in a single SQLite transaction. The stock check selected a model in Settings on a fresh `aw web` workspace, lost the response to its first PNG and WAV submission, rejected the same key with reversed files, then recovered both originals by receipt on a freshly paired owner. One Input, one Turn and one loopback Chat Completions call. A separate media-only submission delivered the original WebM through the native Gemini adapter and downloaded it from the same receipt. Headless Chrome exercised file selection, paste, receipt recovery after reload and byte-for-byte download. A pre-existing schema-76 text Turn and receipt also survived the upgrade to schema 77. The same Actor Input can also pin the final answer schema. [Browser usage](../../docs/BROWSER-WORKSPACE.md#attach-media-to-a-private-prompt) · [Executable workflow](../../../examples/sdk-client/test_web_attachments.py)

On L5 the [stock structured-answer workflow](../../../examples/sdk-client/test_web_structured.py) lost the submission reply, sent the original screenshot and schema on both sides of a real file read, and recovered the validated marker with 14 input and 4 output tokens. A second Turn returned a schema mismatch with 7 input and 2 output tokens. Changing the schema under the same key returned HTTP 409. After restart, both the paired browser API and the stock Rust attachment recovered each original receipt with no further invocation. Three loopback Responses calls in all. Chrome also selected a schema in Review, sent it from Chat and recovered the exact integer `9007199254740993` and usage after reload in one call. The browser’s tracked request is the latest retained key in that tab. [Browser guide](../../docs/BROWSER-WORKSPACE.md#request-a-structured-final-answer)

Accept an optional bounded JSON Schema for the final answer of one Turn. Pin it with the admission, select an adapter that supports the requested schema subset, send the native provider format, and validate the complete final value. Preserve tool rounds, ordinary streamed text, refusal, incomplete output, validation failure and actual usage. An unsupported target reports its capability before dispatch. Both the browser and the SDK can recover the original typed result. A tool's MCP output schema is a separate contract.

**Acceptance.** Start with one existing provider adapter, preferably Responses, and one screenshot plus a small result schema. A local provider fixture checks the image bytes, part ordering and outgoing schema. It returns a valid object and, in a negative run, an invalid one. Reopen the original result without another invocation. A vision-capable model must also extract an image-only fact in a separately authorized run before advertising end-to-end visual understanding for that target. Qualify additional adapters individually.

### Search and opening pages

Use an explicitly configured MCP service for search and page reading. A provider can also expose find-in-page if useful. Tool names and search backend are application choices. Search returns ranked URLs, titles and snippets. Opening a result returns its source URL and bounded page text, with retrieval/version metadata or a continuation when available. The UI can link to the source recorded in the tool result and show the relevant excerpt. The executor owns network policy and credentials. Retrieved page content remains tool data. Stock AW's current model-facing MCP path accepts text blocks and structured JSON projected into text. A server returning only a media or resource-link block needs a compatible projection. A Codex wire adapter, if ever needed, can translate these recorded calls to its named web-search items. [AW MCP adapter](../../../crates/aw-mcp/src/lib.rs) · [MCP tools](https://modelcontextprotocol.io/specification/2025-11-25/server/tools)

**Executed on L5.** The current stock CLI, with native tools disabled and only two stdio MCP grants, searched a fixture index, opened the selected URL over loopback HTTP, and returned its per-run marker and matching source URL. Two MCP calls, one HTTP page read and three loopback model requests. This demonstrates the complete application-tool path. Live search relevance, provider-specific authentication and browser citation presentation have separate acceptance.

### Isolation, IDE and hosted delivery

#### Initial IDE selection review

A dependency-free [VS Code consumer](../../../examples/vscode/README.md)
uses the stock same-user attachment. Native prompts now accept the existing
strict answer schema through the same Actor admission and Store receipt as
browser prompts. Machine submission pins the observed owner instance and
revision; observation uses the original receipt and existing Follow stream.
The application selects a tool-free owner and supplies the proposal schema.
No editor role, buffer-write capability, or extra inference path enters core.

The [stock owner workflow](../../../examples/sdk-client/test_editor_selection.py)
passed on L5 with the Node consumer and a substituted editor transaction.
The Responses fixture received the exact unsaved selection, UTF-16 positions,
version, digest and schema. One reviewed replacement was applied to the
fixture buffer; a second, after concurrent typing, was refused. The request
to a stale owner instance was refused, and a changed schema under the same
key conflicted. Both original receipts were recovered after restart with two
fixture model requests and zero on-disk writes.
The locked offline CLI build, 36 native client tests, 13 native web tests,
strict affected Clippy and the existing browser structured recovery workflow
passed. The reduced web/client build also passed with existing dead-code
warnings.

#### Real IDE selection review

On L5, VS Code 1.149.0 in an isolated Xvfb development host ran the same
[owner fixture](../../../examples/sdk-client/test_editor_selection.py) with
its optional `--vscode` mode. The actual extension prompted for the
instruction and consent, displayed both exact virtual diff documents, and
applied the first replacement through the real editor's edit transaction.
The second review refused a changed document version after concurrent typing.
Both receipts and exact original requests were verified, including after the
owner restarted. Two fixture model requests; the original on-disk document
was unchanged. The ordinary Node fixture also passed. This optional desktop
check uses a temporary test driver rather than shipping test hooks or adding
dependencies. The L5 run used an ephemeral Fontconfig configuration and
`--no-sandbox` inside the isolated execution runner; the normal editor
configuration was untouched.

#### Multi-file IDE review

The selection consumer now uses one ordered set of captured ranges, one strict
answer schema and one text-only, version-checked WorkspaceEdit for both
single- and multi-file review. The user explicitly collects at most one
range per file in one workspace folder. Each diff is reviewed before the
final apply decision; any changed or closed captured document refuses the
entire review. No new Rust code, runtime or tool grant is needed.

The existing [owner fixture](../../../examples/sdk-client/test_editor_selection.py)
passed in both Node and the real VS Code 1.149.0 development host. One Turn
proposed two replacements in different documents (CRLF and LF); both exact
diffs were reviewed and applied together. A second Turn proposed two more
replacements; concurrent typing in the second document refused both.
Both original receipts and exact prompt identities were recovered after
owner restart. Each run made two fixture model requests and zero disk edits.

#### Reviewed dirty-source handoff primitive

`aw_git::source_driver::WorktreeHandoff` now plans a separate stage-0
index and final Git-normalized working tree from a pinned base and selected
untracked regular files. The trusted host explicitly executes the retained
plan under source/destination fences. It reuses the existing Git tree
observation, batched blob hashing, private-index construction, locked
worktree registration and exact materialization checks. No checkpoint
schema or clean-parent delegation contract changed.

The real [Git fixture](../../../crates/aw-git/tests/repository.rs) verified
that planning writes no objects/index, changed tracked or selected content
and a changed base refuse creation, and a fresh locked detached checkout
retains the exact staged tree with different working bytes. Only the
selected untracked binary file was transferred; an excluded recreated
staged deletion, private file and ignored file were omitted. The original
index and checkout remained untouched. The retained plan inspected the
original child after the parent changed, and refused inspection after new
child work without overwriting it. The full aw-git suite with source-driver
passed all 34 repository tests, including capture/restore/derive, and strict
all-target Clippy passed. The no-default-features library check and the
stock CLI check passed.

The library contract is documented in [SDK](../../docs/SDK.md#reviewed-git-worktree-handoff).

#### Exact review and cold handoff inspection

The live plan retains a bounded serializable descriptor instead of full
tree maps: base, separate staged/working fingerprints, selected literal
paths and an identity bound to the original repository and destination.
`reviews()` reuses the ordinary Git Review generator and checks its
complete path/group coverage against the observed tree delta. No new
review format or per-file whole-repository status scans.

The existing real Git fixture now verifies all five original Review
entries, the different staged/working bytes for one path, and only the
selected binary file. It retains the descriptor before effect, drops the
live plan, reopens the original repository after a parent edit and
inspects the exact child. A different destination, an unexpected ignored
file or later child edit fails inspection without modifying either
checkout. The descriptor exposes no recovery-time execution operation.

#### Owner-managed reviewed derivation

The existing `GitCheckpointRestoreHost::derive_reviewed_sandbox_exact`
path admits the complete explicitly reviewed parent source set through the
same Sandbox construction receipt, source mutation barrier, and held
publication fence. Git recovery schema 5 retains the base and review
digest bound to the original source and destination, not tree bytes or
another receipt ledger. Only live reviewed plans permit first-attempt
execution. Cold recovery uses the ordinary derive inspector and verifies
the exact reconstructed child commitment and complete physical namespace.
Older Git recovery schemas and ordinary derivation remain unchanged.

The existing real Git/SQLite [host fixture](../../../crates/aw-host/src/source_checkpoint.rs)
interrupts publication after materializing both reviewed sources, checks
distinct staged/working content and selected untracked files, discards
the live plans, changes the parent, and reopens the Store to recover and
publish the original child. It verifies original request replay,
unchanged parent staging, no extra Session or checkpoint, refusal of
generic recipe-only execution, replacement by an independently retained
baseline, and exact managed retirement. The complete host lifecycle test
passed (192.50 s), all 34 Git repository tests passed, strict affected
all-target Clippy passed, and the stock CLI compiled.
Partial or modified children remain unresolved rather than being discarded.
See [SDK](../../docs/SDK.md#owner-managed-reviewed-derivation).

#### Stock CLI reviewed derivation

The existing offline `sandbox-derive` approval can explicitly select
`reviewed_sources` for every required named parent source. The read-only
`--review` command reuses the Store construction preflight and existing
Git Review. `--review-digest` confirms the exact Store, parent revision,
destination, request identity and reviewed content; missing or mismatched
confirmation refuses creation before Prepared admission. Ordinary derive
and original-key recovery retain their existing semantics.

The [stock executable integration fixture](../../../tests/native_source_rpc/maintenance.rs)
passed: preview distinct staged and working changes and the selected
untracked file, refuse absent confirmation, another request and changed
content, publish the original reviewed child, then recover its published
receipt after owner exit and a parent edit. Original index bytes and
excluded content remained untouched. Existing construction and retention
workflows in the same fixture also passed. Strict affected Store/CLI
Clippy passed. Unresolved post-materialization recovery is covered by
the native owner fixture above; this CLI run exercises published replay.

See [SDK](../../docs/SDK.md#offline-reviewed-handoff).

#### Real IDE worktree handoff

The existing dependency-free [VS Code consumer](../../../examples/vscode/README.md#review-a-worktree-handoff)
renders the stock CLI's complete reviewed changes, bases and named
destinations in a readonly virtual document. Explicit confirmation
submits the exact original UUID/digest using the shared bounded JSON
subprocess transport. User/machine settings select the existing private
offline Store and host approval; workspace settings cannot retarget
them. The editor refuses dirty text buffers before preview and confirm,
never saves, changes workspace, selects an Agent, or grants source access.
Recovery uses the original key and existing CLI inspection route.

The optional desktop branch of the existing real Git/SQLite maintenance
fixture passed in VS Code 1.149.0: refused dirty buffers at both boundaries,
showed distinct staged/unstaged and selected untracked changes, refused
a changed disk digest, created the reviewed child and recovered it by
the original UUID after CLI owner exit. The fixture verified exact child
index/working content, excluded files and unchanged original index.
The existing Node and real desktop multi-file buffer workflow also passed.
Both desktop workflows share the existing isolated Xvfb runner and
workbench interaction helpers; routine tests require no editor.
The isolated desktop runner used a temporary font configuration and
test-only no-sandbox/disable-dev-shm-usage flags.

This is the offline approved handoff profile, not an automatic operation
on a running attached owner. The parent must be a private ordinary
checkout, and the operator must independently exclude external writers.
Unsaved buffers are not implicitly transferred.

#### Live IDE message observation

`aw-client::Client::observe_prompt` composes exact `PromptStatus` with
native Follow. It checks the original saved Input, only forwards matching
live snapshots/deltas on the original owner instance, and returns the
authoritative linked Turn. A replacement owner is lookup-only; old run
numbers are never followed there. The stock `--attach-observe` adapter
emits existing Packet envelopes as bounded JSON lines. No new wire
operation, execution loop, storage, or receipt ledger.

The VS Code consumer's **Send Message** confirms the selected Session,
model and enabled tools, then submits once. A readonly turn document
projects the live answer and tool names/states, coalesces display updates,
and replaces incomplete text with the authoritative result.
**Check Original Message** retains the exact original input for
observation after detach; cancellation of observation does not cancel
the Turn. The same preparation/receipt helpers serve selection review.

The existing [editor fixture](../../../examples/sdk-client/test_editor_selection.py)
passed in Node and VS Code 1.149.0 with actual flushed SSE. The provider
withholds the final chunk until the consumer observes the partial answer.
The Node consumer detaches the real CLI observer and recovers the same
Input; the real desktop displays the partial answer before settlement.
Both recover the exact final result after the original owner restarts.
The two preceding selection reviews still produce one multi-file edit
transaction and one stale refusal; three total fixture model calls and
zero disk edits. The initially buffered SSE fixture was corrected before
this qualification. All 56 aw-client tests and three doc tests passed,
strict affected Clippy passed, and the reduced web/client build passed
with the existing dead-code warnings.

This is ordinary live prompt observation, not full IDE parity. The
editor retains unresolved Input metadata in memory.
See [protocol](../../docs/LOCAL-PROTOCOL.md#submit-and-observe-an-exact-prompt).

#### Read-only IDE history and same-Turn steering

A single instance-pinned `--attach-command` JSON adapter uses the
ordinary typed native SDK command path; it does not relay stream upgrades
or add authority. `Command::Steer` shares the existing browser
`ComposerCommand` and original Actor's staged Input service, with the
same gesture namespace, exact admission, required-question guard and
Add/Send/delivery receipt lookup. No separate runtime, queue, receipt
store or dependency.

The editor browses the bounded authorized Session/branch catalog and
retained history without switching the active owner. Steering uses a
separate authenticated command while the original conversation observer
remains active; explicit confirmation pins the original request, run,
Turn and Input plan revision. Checking the gesture is lookup-only.

The existing [same-Turn Process fixture](../../../examples/sdk-client/test_web_steer.py)
passed through the browser and stock native CLI, including stale
instance/Turn refusal, original receipt recovery, exact replay, changed
payload refusal, MCP Turn observation and cold lookup. The native
fixture discards the first returned Send result; the browser fixture
also exercises a dropped response. Real VS Code 1.149.0 passed: send
and observe the original message, steer while its Process is running,
observe the same Turn settle, inspect applied delivery, then browse the
original branch with a different branch active. The original receipt
and applied steer are recovered after owner restart. Each scenario uses
one Process, one Turn and two fixture model requests. The existing Node
selection/conversation workflow passed. All 56 aw-client tests and three
doc tests passed, strict affected Clippy passed and the reduced web/client
build passed with the existing two dead-code warnings.

The editor's unresolved request/gesture metadata is still in memory.
The history view is a bounded retained ancestry, not the full journal.

#### IDE queued follow-ups and question decisions

Native `Command::Followup(ComposerCommand)` and
`Command::Question(QuestionCommand)` expose the existing owner handlers,
with capability negotiation and the same instance-pinned CLI adapter.
The question request schema is shared between browser and SDK. Existing
original-Actor Add/Send, foreground handoff/resume and required-question
gates remain authoritative. No new queue, storage or dependency.

The editor shares the same composer target and confirmation helpers:
queue and inspect the original follow-up, explicitly resume only a
pristine pending Input on the selected idle Agent, and inspect/answer/
skip the exact question call. Answers support suggestions and free text.
No implicit retry or new Turn for a question decision.

The existing [follow-up fixture](../../../examples/sdk-client/test_web_followup.py)
passed through the stock native CLI with uninterrupted handoff (two
Turns, four provider requests) and cold resume (same original pending
Input, three provider requests). It rejects stale targets, changed
payloads and a repeated resume. Real VS Code 1.149.0 passed queue,
separate admitted Turn, settlement observation, refusal to resume that
settled Input, and cold receipt lookup.

The existing [question fixture](../../../examples/sdk-client/test_web_question.py)
passed optional questions and required answer/skip through the stock
native CLI. Real VS Code 1.149.0 passed both required decisions:
independent Process completion during the wait, no premature dependent
write, exactly one original Turn, four provider calls for answer and
two for skip. Original queue/question status recovered after restart.
The native fixtures discard a returned response; browser fixtures retain
their actual dropped-reply path. Desktop qualification uses the shared
isolated Xvfb runner and the same Process/provider fixtures. The browser
follow-up and required-answer regressions and prior native/real-editor
steering passed. All 56 aw-client tests and three doc tests passed;
strict affected Clippy, full CLI build and reduced web/client build
passed (the reduced build retains its two existing dead-code warnings).

Positive cold resume is qualified through the CLI, not an editor reload.
Local request metadata remains in memory.

#### Native and IDE tool approval

`Command::Approval(ApprovalCommand)` and optional `Pending::approval`
share the existing browser request/reference schema. The private
durable owner advertises `prompt-approval`; the ordinary instance-pinned
CLI adapter invokes the same original admission handler. The original
grant, call digest, expiry, one-time consumption, and independent Files
review-base checks are unchanged. No new authority, policy engine,
effect path, receipt ledger or dependency.

The editor opens the complete readonly Write/Bash proposal, then
requires an explicit decision on the active reviewed document.
Inspecting the original reference recovers its receipt, never executes
or approves it again. Separating review from confirmation avoids
notification buttons disappearing while the proposal is being reviewed.

The existing [write approval fixture](../../../examples/sdk-client/test_web_approval.py)
passed through the browser, native CLI and real VS Code 1.149.0:
repair and passing test, declined revert, stale conditional write
preserving the concurrent edit, all three original decisions recovered
after owner restart. The native/browser branches additionally verify
stale Turn/digest refusal, opposite-decision refusal and original
Git Review recovery. Each scenario uses seven fixture provider calls.

The existing [Bash approval fixture](../../../examples/sdk-client/test_sandbox_bash.py)
passed in its trusted local shell profile through the native CLI and
real VS Code 1.149.0: one approved Process, one declined call, one
marker write, two provider requests, both receipts recovered after
restart. The earlier sandbox guest qualification remains separate;
the sandboxed native/IDE route was not physically rerun here.
All 56 aw-client tests and three doc tests passed, strict affected
Clippy and the full CLI build passed, and the reduced web/client
build passed with its two existing dead-code warnings.

#### Typed IDE Job observation and control

The one-shot `--attach-control-command ORIGIN` adapter accepts the existing
Control request and pinned instance; it uses the typed SDK list/get/read,
send/cancel and operations.get methods. No new Job runtime, protocol,
ledger, output credit or mutation route.

The editor selects authorized Turn/finite Job refs, uses bounded
conditional snapshots and raw byte offsets, and shows state, retained
output, truncation and completion separately. Process stdin/EOF and
Graph node input are explicit keyed gestures; cancellation addresses
the original root/Turn, with settlement separately observed. An
unresolved operation cannot silently be replaced. Follow-up observation
selects the admitted Turn from its original queue receipt.
The preview is bounded (1 MiB raw bytes, 64 comparisons), lossy UTF-8
with controls escaped; no output is acknowledged. A refused stream is
discarded; a denied/stale root comparison ends observation. Explicit
root inspection retains the exact ref and does not reopen the stream.

The existing [interactive Process/Graph fixture](../../../examples/sdk-client/test_owner_copy.py)
passed in real VS Code 1.149.0: two Turns, four fixture provider calls,
Process and Graph-node text/EOF, exact 32,771-byte binary output across
page boundaries, live Graph output, cancellation, explicit terminal
root read after node output authority was lost, and five keyed
operation receipts recovered after owner restart with Control writes
withdrawn. The original fixture's SDK/MCP mode remains unchanged.
The existing desktop follow-up fixture also passed with typed observation
of the admitted running Turn and its exact settled result.
Strict affected Clippy and full/reduced CLI builds passed; the reduced
build retains two existing dead-code warnings. The desktop runner uses
the existing isolated Xvfb and temporary font configuration.

Remaining IDE limits: in-memory recovery metadata, bounded local
inspection rather than a durable output sink or complete journal
browser, one-shot SDK subprocess per conditional read. The initial
typed Job surface is qualified for the tested Linux owner profiles;
full product parity is not claimed.

#### Pinned isolated repository worker

`63ad532` — The existing private Bash profile optionally selects `initial_git_base`.
The reusable `aw_git::source_driver::verify_pinned_checkout` checks an
operator-provisioned standalone detached checkout at that exact commit,
using the existing source restore verifier for the complete Git-normalized
index/worktree and physical namespace. It refuses alternate/replacement
objects, submodules, hidden entries, extra ignored files and changed
base/mapping. The profile requires private checkout custody and read-only
Git metadata. Runtime mounts and Bash remain pinned by the existing
prepared sandbox; no new Agent loop, source grant, provisioning mutation,
receipt ledger, or storage schema. The check is startup-only; the
operator excludes external writers and shared mount/hard-link aliases.
Native non-Bash tools retain their separate grants.

The stock [hosted repository fixture](../../../examples/sdk-client/test_hosted_task.py)
passed on an unprivileged (UID 1000) L5 KVM guest, Linux 7.3.7,
Bubblewrap 0.12.0, with no host mounts or external network device.
An independent non-local Git clone at the approved commit rejected
wrong-base, ignored-file and broad writable-root admission with zero
provider requests. A private SQLite-backed owner granted Bash and its
existing Job controls, with read-only Git metadata, read-only test
script, writable source/build directories and no network. The actual
test failed, a Bash call repaired one line, and the identical test
passed. The first test and retest each appended one marker; the original
repository and host-private sibling were unchanged.

The consumer saved the original Input, owner origin, checkout/base,
profile digest and effective tool list before submission. It discarded
the initial response and attached to the original Input while the
owner continued. Four loopback provider calls, three actual Bash
calls; the settled result includes the failed/passed test output.
The original Session reopened under read-only tool grants without
another call, recovered the exact receipt/Turn, and reobserved the
identical Git Review digest and lines. The dirty checkout was refused
as a fresh pinned-base startup. The outer connector also passed
`--admission-only`. All 35 real Git tests, strict affected Git/CLI
Clippy, and full and reduced web/client CLI builds passed (two
existing reduced-build dead-code warnings).

This is the first hosted workflow cut: operator-provisioned local
isolated execution and recovery after consumer disconnect and settled
owner restart. It does not qualify remote dispatch, a hosted scheduler,
recovery from a crash during the repair, unjournaled finite bytes after
owner loss or external PR publication.

#### Explicit reviewed draft publication

`4fbdbe7` — The [application-side publisher](../../../examples/sdk-client/publish_draft.py)
uses the stock instance-pinned native client to recover the original
Input and completed Turn, not to submit another task. It takes an
independently reviewed, separately published commit on a unique
`aw/<key>` head, exact repository ID, base/head SHA, selected Review
identity and draft text. The operator owns commit preparation, signing,
branch publication and repository credentials. The publisher checks
the original durable receipt, remote repository/ref/ancestry facts and
absence of an existing PR, then returns an approval digest over the
exact proposal and task witness. Confirmation rechecks that digest and
exclusively records/fsyncs the original private intent before external
dispatch. Decline writes only the local decision.

The bounded GitHub-shaped REST adapter keeps credentials outside AW,
sends a draft create once and inspects the original head and intent
commitment after response loss. An exact result identifies the repository,
PR ID/number and approved base/head. Missing, changed or ambiguous
results do not permit a second POST. Current read authority suffices
for repository lookup; local decline needs no external credential.
No new core tool, Agent, Store schema or execution receipt ledger.

The [combined hosted fixture](../../../examples/sdk-client/test_draft_pr.py)
passed twice in the unprivileged L5 Linux 7.3.7 KVM guest with
Bubblewrap 0.12.0. It reused the actual isolated repair and cold Turn/
Review recovery (four provider calls), then an independent disposable
clone committed only the reviewed source file; its committed patch
matched the original worker's tracked patch. Its explicitly published
head lived in a local bare repository. A loopback GitHub-shaped HTTP
service read the real refs and recorded a draft before dropping the
response. Fresh publisher processes recovered the same original
repository, PR ID and exact head. Changed approval, stale head,
changed original Input and explicit decline caused zero create requests.
A mismatched observed head remained unknown. A second dropped request
with no created PR remained unknown and could not be replayed. The
final run also verified ordinary HTTP 201 and its exact recovery:
three create requests over distinct authorized keys, two created drafts,
no duplicate and no extra model call. Local decline was readable without
a repository endpoint or token.

The current profile requires an already published head and independently
reviewed committed diff; the selected original Review ID is not itself
authority or proof of the commit. GitHub's create endpoint does not offer
an atomic expected-SHA condition in this adapter. Operator exclusion of
external writers remains required; changed facts after dispatch remain
uncertain. The private intent must survive in its original directory.
The real GitHub credential/API path, external branch publication
workflow, hard worker-loss reconciliation and actual hosted deployment
remain separate gates.

#### Hard worker-loss recovery during the isolated repair

`4fbdbe7` / `c4fc33b` — The existing hosted fixture now has an `--owner-loss` scenario. It
runs the original failing check and starts one background repair,
whose descendant writes the repaired line and a unique log/marker,
then blocks with HUP/TERM ignored. The attached reader obtains the
exact stdout bytes by the canonical Process reference and absolute
offset. The original Turn journals a Bash handoff and a running
`jobs_get` observation, including the log, before the next provider
request is held. The fixture opens a pidfd for the identified live
descendant and kills only the original owner with SIGKILL.

This exposed a shared Process output bug: a short batch in an open
pipe reached the in-memory capture but not the retained output sink
until 64 KiB or EOF. The shared reader now flushes on the first-byte
deadline (20 ms, subject to existing sink backpressure), or the
existing 64 KiB threshold, and still flushes on EOF/stop. No idle
periodic polling, additional writer, or storage dependency.
A focused reader regression verifies multiple short batches before
EOF and complete final accounting.

The stock fixture passed in the unprivileged Linux 7.3.7 L5 KVM guest
with Bubblewrap 0.12.0. The observed descendant retired. Reopening
the same Store, Session and Agent through a new private socket
(the existing owner refuses a leftover pathname) recovered the
original interrupted Input receipt, failed Turn, original failed
test output, Bash handoff and last running Process observation.
Typed Turn inspection retained provider-dispatch uncertainty and
reconciliation required. The dead owner's finite Job was unavailable
to the replacement owner; no terminal receipt or additional retained
bytes were invented. The visible repair and its Git Review were
inspectable, but a new submission was fenced and the actual publisher's
task-witness gate refused the interrupted result. Four fixture provider
calls, one repair marker, one failed check, no passing retest and no
automatic replay or publication. The complete settled repair/draft
publication fixture also passed after the shared reader change.

All 15 Process library tests and 29 adapter Process tests passed,
strict affected Process/CLI Clippy passed, and full/reduced CLI builds
passed (the reduced build retains two existing dead-code warnings).
The original Process library run lacked the configured test Bash;
rerunning with the installed AW_BASH passed the entire group.

#### Explicit recovery of an unstarted direct text Input

`d8a4cde` — The private Linux native owner offers `prompt-resume` and
`Command::ResumePrompt { original, expected_revision }` through the
existing ordinary command adapter. The client keeps the exact original
plain-text Input; the current view revision and owner instance are
separate from its original fingerprint.

Exclusive Store recovery distinguishes an Accepted Input retired after
owner loss before dispatch from Prepared-only, withdrawn and uncertain
Inputs. Under the existing writer, branch and future-admission fences,
one fresh deterministic admission (`wi_resume_...`) retains the original
web receipt/key, branch/head/revision, writer epoch, next Turn and payload
hash. The old rejected admission is immutable. The original provider
identity is exact except for a fresh grant revision; the ordinary Actor
and provider-selection path remains authoritative. The existing receipt
projection follows the exact new admission by the original receipt;
no new Store schema or operation ledger. Normal Prompt replay and
PromptStatus still never wake work. A second recovery attempt is refused.

The [native regression](../../../src/web/native.rs) admitted the real
original Actor Input, dropped the original owner before dispatch, and
reopened the same on-disk Store. A real framed Unix socket and aw-client
observed the original interrupted receipt, rejected altered text and a
stale current view, explicitly resumed and recovered its exact final
Turn. One provider call, one Turn, one original rejected admission and
one settled fresh admission. The [Store regression](../../../crates/aw-store/src/coordination.rs)
also refused a changed provider/payload, recovered the new admission's
interrupted receipt after a second reopen, and refused another recovery
attempt. These are actual Store/Actor/SDK tests, not an end-to-end
SIGKILL-before-dispatch stock CLI race test. All 56 aw-client tests and
three doc tests, 14 native web tests and 50 Actor-owner tests passed.
Stock executable steering, required-question answer and queued
follow-up cold resume passed. Strict affected Clippy, full CLI and
reduced web/client builds passed; the reduced build emitted its
feature-cut dead-code warnings.

This initial recovery profile requires application-retained text,
an owned saved Session, exclusive local Linux owner and original
unstarted acceptance evidence. It does not cover legacy unproven
receipts, prepared-only/dispatching effects, media/schema, unsaved
prompts or an unanswered required question's in-flight continuation.
The browser/IDE resume gesture and retained recovery metadata remain
consumer work. The current required-question wait is process-local;
persist a safe continuation before claiming recovery of the same
in-flight Turn, never manufacture a replacement question or replay
its completed tools.

Next: required-question safe continuation and remaining Codex
acceptance. The selected external repository connector and actual hosted
deployment gates still require explicit operator-provided authority and
environment.

- **Isolated execution.** Wire an explicitly advertised sandbox profile through the ordinary command, Job and descendant process owner. Reuse the existing root validation, Bubblewrap launcher and cancellation custody. Qualify a writable workspace, a denied outside write, configured network restrictions, descendant cleanup and original receipt recovery on real Linux. Report unavailable when the selected backend cannot enforce policy. The operator's trusted shell keeps its explicit meaning. Verify macOS and Windows independently before claiming those hosts. [Sandbox policy](../../../crates/aw-tools/src/sandbox.rs) · [Linux launcher](../../../crates/aw-tools/src/sandbox_linux.rs)
- **IDE workflow.** Start with a thin VS Code client. Send an explicitly selected document, range, unsaved text and version/digest to the same owner. Stream work and decisions through the same interaction contract. Preview the exact diff and apply through the editor's version-checked edit so concurrent typing produces a visible conflict. For worktree handoff, capture a pinned base, staged and unstaged edits and selected untracked files. Show conflicts at a changed base and preserve the original checkout. [Git Review and managed worktrees](../../../crates/aw-git/src/lib.rs) · [Dirty source capture](../../../crates/aw-git/src/source_driver.rs)
- **Hosted workflow.** In one disposable test repository, pin the repository, base SHA, environment, execution identity and grants. Run the original Agent on an isolated worker, then recover its logs, test outcome and diff by their existing identities after detach or worker loss. Respect unknown process or publication outcomes. Keep repository setup credentials and external write permission with their executors. On explicit publication, resolve a lost response to the original draft PR, including its repository and head, before considering another publication. Test the deny/cancel path without publishing. Finish the existing two-node protected-read gate for cross-machine *browsing* when that is selected. A single hosted worker can qualify independently. [Machine capabilities](../../../src/awnet/machinelink.rs) · [Remote workspace gate](../workspace-views/TODO.md#uncommitted)

**Product acceptance.** Use the same small repository task, starting commit, permitted tools, model and budget where available to compare local AW with Codex. Record test outcome, user interventions, elapsed time and reported usage. A deterministic transport fixture proves integration. A real coding comparison answers the separate question about day-to-day performance. Leave the Pi TS/JS authoring and foreign-package compatibility work at the end of this delivery sequence. [HP-6](AUTHORING.md) · [Codex App Server](https://developers.openai.com/codex/app-server/) · [Inline questions](https://learn.chatgpt.com/docs/changelog?date=2026-09-03&index=2) · [Side conversations](https://learn.chatgpt.com/docs/developer-commands?surface=cli) · [Codex approvals](https://developers.openai.com/codex/agent-approvals-security/) · [IDE](https://developers.openai.com/codex/ide/features/) · [Hosted environments](https://developers.openai.com/codex/cloud/environments/)
