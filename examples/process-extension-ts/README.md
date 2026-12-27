# Write a Process Extension in TypeScript or JavaScript

[`hello.mts`](hello.mts) exports an echo tool, a prompt veto and an inert greeting through the shipping ABI 2. Run it with Node 24: native type stripping, no npm dependencies or build step. A plain `.mjs` author imports the same [`sdk.mts`](sdk.mts) and gets the same runtime checks.

From the checkout, with `aw` and `node` on your path:

```sh
node_bin=$(command -v node)
example=$PWD/examples/process-extension-ts/hello.mts
aw extension --extension-process "box=$node_bin" --extension-arg "box=$example" --output-json
aw extension --extension-process "box=$node_bin" --extension-arg "box=$example" render box hello name=Ada
```

`box` is the host's local alias. Discovery grants nothing; rendering returns text, not an instruction. To attach to an Agent, select the same executable and argument and explicitly add `--extension-allow box:echo` or `--extension-hook box:prompt`. Neither grants the other. The executable runs as the OS user: a cleared environment is **not** a filesystem or network sandbox.

## Author a callback

- Pass tool, prompt and hook definitions to `serveExtension`. `defineTool` pairs the tool's JSON Schema with an argument parser and a typed `run` callback. The host validates the entire offer and checks the schema before invocation. `parse` must return the domain value synchronously; a Promise or thenable stops the connection before `run` and before the next queued call. `run` itself may be async. The parser is not a second JSON Schema compiler.
- Return `{content, is_error}` from tools, a string from prompt renderers, or a boolean from hooks. `false` vetoes the action without disconnecting. Use `is_error: true` for an expected tool error. A thrown callback or malformed result ends this connection; the SDK does not expose exception text, dispatch a queued successor, or retry.
- Reserve stdout for the SDK. Requests are serialized, newline-terminated UTF-8 JSON (256 KiB including newline; 128 KiB manifest). The SDK requires increasing positive, safe-integer request IDs and rejects unsafe integers in arguments rather than dispatching on a rounded identity. Use strings for larger domain identifiers.
- The ABI 2 SDK has no child-to-host capabilities, automatic reload, or durable Event handlers. There is no package installer or second Agent runtime.

## Advertise a View (ABI 3, discovery only)

The CLI examples run trusted code. A Rust host can instead [launch an ABI 3 package in a Linux sandbox](../../.agents/docs/SDK.md#run-an-abi-3-extension-in-a-linux-sandbox). Use package-relative imports and explicit `ctx.*` releases; the package is read-only and has no host network.

[`review.mts`](review.mts) uses `serveViewOffer` from [`discovery.mts`](discovery.mts). It answers one `describe` for the exact name `review`, then closes. The example advertises `brief` and requests `state_read`; it cannot read State or run a View callback. The host validates the full offer, including both JSON Schemas. No ABI negotiation or fallback.

```sh
aw extension --extension-abi 3 --extension-process "review=$node_bin" \
  --extension-arg "review=$PWD/examples/process-extension-ts/review.mts" \
  --extension-pin review=demo.1 --output-json
```

### Advertise several definitions together

[`notes.mts`](notes.mts) calls `serveDefinitionOffer` with an Event and an agent-local State key both named `count`, plus an EventHandler named `indexer`. A local ID must be unique **within its role**. Discovery accepts wire labels, but a Rust host installing callbacks requires a native member ID: start with a lowercase ASCII letter, then use lowercase letters, digits, `_` or `-`, up to 48 bytes total. An explicitly selected member such as `report.v1` is rejected before startup; put the revision in `revision` instead. The State declaration names its namespace, schema version and semantics; it contains no stored value. The Handler requests `state_append`, but discovery starts no Handler and appends nothing.

```sh
aw extension --extension-abi 3 --extension-process "notes=$node_bin" \
  --extension-arg "notes=$PWD/examples/process-extension-ts/notes.mts" \
  --extension-pin notes=demo.1 --output-json
```

`DefinitionOffer` accepts the wire protocol’s dynamic roles only. Supply `requested_ports` on callable roles (read-only ports for Views); omit it on Event, State, Setting and Resource declarations. An invalid declaration makes the whole offer fail. The host remains responsible for validating the manifest and compiling schemas.

## Offer Agent Tools, gates and Views (ABI 3, Rust host)

The SDK echoes the host's exact request ID. ABI 3 IDs are strings of the
form `h:<positive decimal u64>`. They increase but are not consecutive.
Do not reconstruct the next ID or convert it to a JavaScript Number.

[`agent.mts`](agent.mts) combines `defineAgentTool`, `defineAgentGate` and a
same-ID Action in one `serveMembers` offer. Use a synchronous parser before
`run`. A Tool takes an object and returns bounded text. A gate returns exactly
`"allow"` or `"veto"`. These two helpers request no ports. The Action
is a separate host callback, not an implicit model Tool.

`run(value, clock)` can consult `clock.remainingMs()` on a Tool, gate,
View or status renderer. Actions and Handlers expose the same method on
their context. This is a local estimate, zero after return. The host
enforces the original deadline, including transport time. Tool and Hook
limits come from the Agent and cannot extend the enclosing Turn.

- `prompt_hook`: `{prompt}`; `tool_call_hook`: `{tool,id}`;
  `tool_result_hook`: `{tool,id,is_error,truncated}`. Choose distinct Hook IDs.
- `--with-view` (`scribe@demo.2`) adds `defineAgentView` under the same
  local ID. Parse exactly `{title, lifecycle, admission}` from an authorized
  host read. Return presentation text (≤32 KiB encoded), with no ports or
  effect. A View failure does not hide the Agent snapshot.
- `--with-tool-gates` (`scribe@demo.3`) uses `defineToolGate` on proposals
  and results. Ask once for the host-selected view via `tools.registered()`,
  `tools.callable()` or `tools.visible()`. The example asks for visible pins.
  Its `definePromptFilter` gets only `visible()` and `setVisible(pins)`.
  For `quiet`, it hides the scoped Tool for one Prompt without revoking it.
  These callbacks need [explicit Agent bindings](../../.agents/docs/SDK.md#bind-abi-3-tools-agent-gates-and-views-from-a-rust-host).
  Neither helper can call Tools.
- The [host](../../crates/aw-extensions/tests/agent_members.rs) selects the
  whole offer, then binds gates and grants the qualified Tool independently.
  A Prompt veto precedes inference. A result veto cannot undo execution.
- Run from the checkout:
  `AW_NODE="$(command -v node)" cargo test --offline --locked -p aw-extensions --test agent_members -- --include-ignored`.
  Stock CLI discovery does not attach these callbacks.

### Run one installed review package

The [Rust host](../sdk-host/src/process_review.rs) selects `agent.mts --review`
as `scribe@review.1`. Use Node 24 from the checkout, with no npm install:

```sh
export AW_NODE="$(command -v node)"
cargo run --offline --locked -p aw-host \
  --features process-views,process-handlers,aw-extensions/store-state \
  --example process_review
printf 'fn main() {  \n}\n' | target/debug/examples/process_review --stdin
target/debug/examples/process_review --lose-reply
target/debug/examples/process_review --lose-reply --reload
target/debug/examples/process_review --withdraw
printf 'fn main() {\n    run();  \n}\n' | target/debug/examples/process_review --stdin --reload
```

- The default input is a short Rust snippet. `--stdin` releases up to 8 KiB
  of UTF-8 to this **trusted** peer. No live model, filesystem Tool, package
  installation or listener. The model is a deterministic fixture; the Node
  process runs with the host user's OS permissions.
- The Prompt veto stops `block` before a Turn. The selected Tool counts
  lines ending in spaces or tabs. The host reads the title and lifecycle
  through the View and sends only the count to a subscribed Handler.
  [findings.mts](findings.mts) declares a typed State key. The separate
  `record` Action uses two authorized calls: conditional append and readback.
- `--lose-reply` deliberately withholds the Action response after commit.
  The host suspends delivery, inspects the original sequence, drains the
  pinned Agent, restarts the same offer and acknowledges the original
  receipt without repeating the callback. SQLite is in memory: this tests
  **child** loss, not host crash recovery.
- `--reload` selects `scribe@review.2` with `whitespace.2` for the
  same Tool. The host first tries with a bound Agent, a retained Tool
  selection and a live Handler; each blocks replacement. After suspension,
  a candidate that reinterprets the count as bytes fails and the original
  Action still answers. A [compatible reload](../../.agents/docs/SDK.md#reload-a-configured-live-abi-3-package)
  publishes all callbacks together. A fresh Agent and grant on the same
  branch produce `1 (first: line 2)` for the input above. The original
  record, State sequence and pending delivery are preserved. No second write.
- `--lose-reply --reload` combines both steps. The exact restart must
  recover the same delivery with zero Tool calls before the host tries
  a changed implementation. Neither earlier grant works after reload.
  Only the explicit second review runs the new Tool.
- `--withdraw` separately requires Handler suspension. After
  [withdrawal](../../.agents/docs/SDK.md#withdraw-a-configured-live-abi-3-package),
  the original State binding fails. The host explicitly reinstalls
  `review.1` with a newer Tool epoch, binds the same findings contract
  and reattaches delivery. It sees sequence 1 and acknowledges the
  original receipt without rerunning the Tool, Handler or Action.

## Run a text Action under a selected host (ABI 3)

The host supplies the deadline, call credit and depth (0–8). A host
callback nested in another Process gets a fresh invocation, not the
outer ports. Its requests count against all enclosing budgets. The SDK
does not let the peer select another Action or retry on loss.

Keep stdout open and write only protocol frames. The host treats EOF or
unsolicited bytes between calls as loss of the connection for **all**
members, even if the Process stays alive. A valid prior reply still stands.
Await each `ctx.*` request before starting another or returning.
A synchronous return closes the context before queued microtasks run.
The SDK numbers child requests across the connection, not per callback:
fault replies echo only the ID, so a duplicate from an earlier callback
cannot settle a later request.

Do not cache a port Promise across callbacks. Only the current request's
refusal can be returned as that refusal. Throwing an earlier rejection
returns `unknown_outcome` and ends dispatch, including queued work.
The [Rust host](../../.agents/docs/SDK.md#restart-one-retired-abi-3-member-set)
can explicitly restart a retired executable offer; the new connection
describes every member again and inherits no invocation or grant.
A `defineStatus` renderer can restart with executable siblings in the
original host-selected slot. The host must bind Actions separately.

[`greet.mts`](greet.mts) uses [`defineTextAction`](actions.mts) with [`serveMembers`](callbacks.mts). Its `hello` Action accepts and returns text. During a callback it may ask `ctx.settings.get("greeting")`; the author cannot choose the invocation scope, expand the budget, or read host configuration. The Rust host must install the pinned offer and explicitly release the key and value for this call. Without that release the host returns `permission_denied`; no automatic retry. A thrown callback with uncertain effects ends the connection. Stock `aw extension` only describes this peer.

Pass `--definitions` (`greeter=demo.2`) for the same Action alongside
a UI status renderer and four inert declarations. Pass inert declarations
as the second argument to `serveMembers`; they have no callback or ports.
`defineStatus` gets only the selected slot and released status text, not the
full UI context. Return one plain line (≤4096 UTF-8 bytes, no controls or
bidi overrides). The host chooses the slot and supplies the Resource,
Event codec, ordinary Setting definition and Agent-local State owner.
The same local ID for the UI and Action does not bind or run the Action.
The Rust fixture uses `SelectedInertDefinitions` to keep the four host
registrations across restart. The new Action and renderer need a new
binding. An identical Event reinstalled by the host is a different key
and prevents the next restart.

```sh
AW_NODE="$(command -v node)" cargo test --locked --offline -p aw-extensions --features native-ui \
  --test actions typed_declarations_and_executable_members_share_one_publication -- --exact --ignored
```

A Rust host with `aw-cli/native-ui` can use `aw::extension_settings::prepare_process_setting` on its native registration to prepare `greeting`. The Process receives neither the registry nor the setting source. The host must still supply the released scalar to the chosen invocation.

Run the Rust-to-Node example test offline:

```sh
AW_NODE="$(command -v node)" cargo test --locked --offline -p aw-extensions --test actions \
  typescript_action_uses_only_the_setting_released_by_the_native_host -- --exact --ignored
```

[`counter.mts`](counter.mts) (`counter=demo.1`) is a standalone Action for
one released Agent State key. `{}` reads `count`; `{"seq":"0","count":8}`
appends only to an absent key. The Rust host supplies the exact native
binding and independently allows append. `ctx.state.get(key)` returns
`{seq: bigint, value: unknown}`. `ctx.state.append(key, expectedSeq, value)`
returns the new `bigint` sequence. A conflict does not retry or rebase.

```sh
AW_NODE="$(command -v node)" cargo test --locked --offline -p aw-extensions --features store-state \
  --test actions typescript_action_uses_original_state_cas -- --ignored
```

[`palette.mts`](palette.mts) (`palette=demo.1`) requests `ui` on three
Actions. `ctx.ui.notify(text)` returns a public receipt,
`ctx.ui.confirm(prompt)` a boolean, and
`ctx.ui.select(prompt, ["compact", "wide"])` the chosen label or `null`.
The host selects one exact request per call, including the choice order.
A mismatch consumes the offer without showing anything. An answer is
presentation data, not an authorization token. Try the host with
`AW_NODE="$(command -v node)" cargo test --locked --offline -p aw-extensions --features native-ui --test actions action_interaction_ -- --ignored`.

[`registered-tools.mts`](registered-tools.mts) (`inventory=demo.1`) asks `ctx.tools.registered()` for the exact Tool pins released by the host. Each entry identifies the owner, role, name, revision and contract version; it contains no schema or call grant. This peer cannot enumerate callable or model-visible Tools. Passing an empty selection returns `[]`; without a release the read is denied.

Run `registered-tools.mts --with-models` (`inventory=demo.2`) to advertise both `tools_inspect` and `models_read`. The Action reads the selected Tool pins first, then the model names. Release both separately for the same Actor and supply at least two nested calls. A declaration, a Tool pin or an extra call credit cannot substitute for the missing model release.

With `--live` (`inventory=demo.3`), send the Action `"callable"` or `"visible"`
to request `ctx.tools.callable()` or `ctx.tools.visible()`. The native host
must release that exact view from a live inspection scope. A Tool hidden
from the model can still be callable. Neither read executes it.
`"registered"` needs its own release, even for the same pins.

With `--focus` (`inventory=demo.4`), the `focus` Action takes a Tool owner
name. It reads the visible pins and calls `ctx.tools.setVisible(keep)` once.
An unmatched owner hides the entire authorized scope for this Prompt.
The native host must supply both permissions with
`invoke_with_tool_visibility` and at least two nested calls. The ordinary
read release cannot hide anything. Nothing here changes callability.

[`turn-status.mts`](turn-status.mts) (`timeline=demo.1`) receives one
host-selected `{tool, arguments}` and asks `ctx.tools.call(tool, args)` for
that exact Turn's `jobs_get` snapshot. The reply is `{receipt, output}`;
check `output.is_error` and `output.truncated` before parsing the content.
Only the [executing native parent](../../.agents/docs/SDK.md#lend-one-journaled-native-read-to-an-action)
can lend this Read. A plain invocation, a copied pin or inspection cannot.
Do not retry a lost reply: the host may already have recorded the Read.

```sh
AW_NODE="$(command -v node)" cargo test --locked --offline -p aw-cli --test jobs_list action_read:: -- --ignored
```

[`stop-process.mts`](stop-process.mts) (`cleanup=demo.1`) uses
`await ctx.process.stop(alias)` once. The [Jobs owner](../../.agents/docs/SDK.md#request-one-host-approved-process-stop)
selects the running Process. The alias is local to the invocation; the
returned receipt ID records a stop request, not exit. A missing Action
return is not permission to retry. No launch, PID or signal API.

[`model-choices.mts`](model-choices.mts) requests `models_read` for its `list` Action. `await ctx.models.read()` returns `{models, selected}` for the names explicitly released to this invocation. Without a release (or after the original grant changes), the read is refused. It does not enumerate accounts, change selection or call a provider. Pin `choices=demo.1` for discovery.

With `--select` (`choices=demo.2`), the separate `choose` Action asks
`ctx.models.select(model)` for the one model label released as its input.
Only `invoke_with_model_selection` supplies that permission. The host's
selection for this run is authoritative, not the text the Action returns.
No model list, account access, default edit or provider call.

[`event-counts.mts`](event-counts.mts) (`counts=demo.1`) accepts a starting checkpoint as text. Its `read` Action calls `ctx.events.read(eventPin, after, 1)` and returns `{cursor, events: [{id, data}]}`. The Rust host needs `aw-extensions/store-events` and a `ReleasedEventPage` for that exact pin, Actor, Agent and checkpoint. A returned cursor is not a grant for another page. This is a read of the authorized typed stream, not a Handler delivery or ACK.

With `event-counts.mts --publish` (`counts=demo.5`), `record` requests only
`events_publish`. Its `ctx.events.publish(meter, { n })` asks to commit the
host-selected count and receives the original Event ID. The host must
[prepare this exact publication](../../.agents/docs/SDK.md#publish-one-host-prepared-event);
a read port, checkpoint or Handler receipt cannot authorize it.
After a lost result, inspect the original host operation rather than
running the Action again.

For typed Action input, use `defineAction({ id, revision, contract_version, requested_ports, input_schema, parse, run })` and pass the definitions to `serveActions`. Each `run` receives its own parser’s result. The host checks the advertised schema before dispatch; the SDK requires the author’s parser to finish synchronously before `run`. Results default to text.

For typed output, see [`event-counts.mts --typed-total`](event-counts.mts)
(`counts=demo.6`). The `summary` Action returns `{cursor, ids, total}`
directly, not JSON inside a string. Pair `result_schema` with a synchronous
`parseResult(value)` that validates and returns plain JSON. Its return
type sets what `run` must produce. JavaScript uses the same runtime
parser. The trusted Rust host can [select the schema and decode a
struct](../../.agents/docs/SDK.md#invoke-a-pinned-abi-3-action).

The SDK closes the ports before checking output. Use finite numbers,
safe integers and bounded JSON (128 KiB encoded, depth 32, 4096 values).
A failed or pending result parser means `unknown_outcome`, not an input
error. The peer stops without running queued work. A valid summary still
requires an explicit Event page release; its cursor grants no more reads.

`event-counts.mts --page-size` (`counts=demo.2`) serves both `read(checkpoint)` and `page({after, limit})`. The latter requests at most 256 rows, but the host’s release may allow fewer. A request above that release gets `permission_denied`; a page too large for the wire gets `limit_exceeded`, not a partial page. To read fewer rows after a refusal, the host must explicitly release the starting checkpoint again.

For typed row data, `defineEventReader(eventPin, parse)` pairs an exact Event pin with a synchronous parser. Call the returned function with `ctx.events`, a released checkpoint and a row limit. You get the original IDs and cursor with parsed values, or no page if any row fails. The parser runs **after the child receives the full authorized payloads**; it is not a field filter or a grant. [`event-counts.mts --total`](event-counts.mts) (`counts=demo.4`) sums up to two integer counts without fetching a second page.

`event-counts.mts --handler` (`counts=demo.3`) offers `read` as a Handler instead of an Action. Its input is just the checkpoint string the host releases from a delivery. To let it read one page, pass a separate `ReleasedEventPage` for the intended Actor and Agent. The Handler returns the page, not an ACK for that delivery.

## Process one released Event (ABI 3)

[`ready.mts`](ready.mts) uses [`serveEventHandler`](handlers.mts) to accept exactly `{count: number}` and return text. Its pure, synchronous `parse` checks the wire value before `run` receives a typed count. No selector, Event subject, receipt ID or ACK operation is passed to this peer. The shared dispatcher checks the exact Handler role, pin, deadline and input bounds. Parser refusal returns `invalid_argument` without entering `run`; an unexpected exception from `run` returns `unknown_outcome` and ends the connection without servicing a queued invocation.

The Handler’s `revision` and `contract_version` identify the callback interface. The host selects its delivery schema separately; changing the package revision is not a schema migration. The host test installs the offer, attaches a durable subscription and releases only the count. `Ready: 3` leaves the original receipt pending until the host explicitly ACKs it. Run it offline:

```sh
AW_NODE="$(command -v node)" cargo test --locked --offline -p aw-host --features process-handlers \
  --test process_handler typescript_handler_receives_only_released_count_and_does_not_ack -- --exact --ignored
```

`--with-models` (`ready=demo.4`) selects `report@v2`, which requests `models_read`. The host releases `{count}` from the Event and supplies the model names separately with `ProcessInvocation::with_models`. The Handler returns the count and released names. A pending receipt does not grant the read, and reading does not ACK the receipt.

For more than one Handler, wrap each definition in `defineEventHandler({ …, parse, run })`. `run` receives the type returned by its own `parse`, even if sibling Handlers take different types. Pass the resulting Handlers to `serveHandlerSet({ name, revision, actions: [], handlers })`. The `ready` example's `--two-handlers` mode (`ready=demo.3`) accepts `{count}` for `report` and a string for `title`; neither reads or ACKs an Event.

For a mixed offer, pass `--with-action` to the same peer and pin `ready=demo.2`. [`serveActionHandler`](handlers.mts) advertises both roles on one connection. Here **both** are named `report`: the Handler parses an object and receives no ports; the text Action requests `settings_get` for a separately released prefix. The host uses `install_process_callbacks` with both pins; discovery alone runs neither callback.

```sh
aw extension --extension-abi 3 --extension-process "ready=$node_bin" \
  --extension-arg "ready=$PWD/examples/process-extension-ts/ready.mts" \
  --extension-arg 'ready=--with-action' --extension-pin ready=demo.2 --output-json
```

`serveActionHandler` and `serveHandlerSet` also accept `defineAction(...)` entries alongside text Actions. In `ready.mts --typed-action` (`ready=demo.5`), Action `report@v2` parses `{title: "review"}` and Handler `report@v1` parses `{count: 3}`. Each rejects the other’s input. Only the Action requests `prefix`; returning `Operator: review` does not ACK the Handler’s Event.

Check the typed authors and the plain-JS child regressions without fetching packages:

```sh
deno check --no-config --no-lock --no-remote --no-npm examples/process-extension-ts/{hello,review,notes,greet,ready}.mts
node --test examples/process-extension-ts/sdk.test.mjs
```
