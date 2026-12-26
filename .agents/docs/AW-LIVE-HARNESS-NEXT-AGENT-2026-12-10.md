# AW — next-agent prompt · provider contracts

Provider work is paused. Use this prompt only if the owner resumes it.

```text
Continue AW on local main in /home/pvl/spaces/abird/src/aw.
Read AGENTS.md and .agents/docs/AW-LIVE-HARNESS-NEXT-AGENT-2026-12-10.md.
Follow .agents/docs/CURRENT_HANDOFF.md and the provider TODO.
Reproduce contract mismatches offline. Verify, update notes and sign
each phase locally. Report briefly and continue within approved scope.
No live calls, spend, pushes, deployments or policy changes without approval.
```

## Provider scope

Start from local `main`, not the last push (`6e4e1678`). See the [provider TODO](../plans/provider-contracts-2026-12-20/TODO.md#remaining-work)
and [admission checks](../plans/provider-contracts-2026-12-20/TODO.md#live-snapshot-admission).
The exact-model, owner and split usage checks passed. For a new media
operation, confirm the codec, executor, custody and billing requirements.
Keep production journals, cross-restart settlement and live trials gated.
Preserve `target/aw-daily/aw` and other edits.

## UX checkpoint

1. Read [plan conventions](../plans/README.md), the [UX design](../plans/session-workspace-ux/README.md)
   and [Across machines](../plans/session-workspace-ux/MACHINES.md). Include
   untracked files in your assessment. The separate `.agents/plans/ux/`
   subtree is off limits. Scope Git checks with:
   `-- . ':(exclude).agents/plans/ux' ':(exclude).agents/plans/ux/**'`.
2. Keep the verified Command Center paths working on both surfaces. Filtering
   results, changing the Workspace **On** view and choosing where to run are
   different operations. Inspection must not move the writer, pins or PTY.
   Keep same-name targets, unavailable peers and exact draft return covered.
3. The owner directed work to continue after `af5ced43`. Keep [remaining UX
   gates](../plans/session-workspace-ux/TODO.md#tests-and-verification) and
   visual review open. Do not enable unqualified effects.

## Working rules

- Check [native Workspace](WORKSPACE.md#native-surfaces), [browser navigation](BROWSER-WORKSPACE.md#workspace-navigation)
  and the affected owner protocols against live source. The [UX TODO](../plans/session-workspace-ux/TODO.md)
  maps existing work and tests. Do not rebuild the shell or treat the latest
  browser draft checks as full acceptance.
- Follow [Build status](BUILD-STATUS.md#validate-the-current-candidate). Rebuild
  embedded `web/dist` before the Rust binary for frontend changes. Exercise the
  actual full build with the [Chrome fixture](BROWSER-WORKSPACE.md#use-aw-for-daily-coding)
  and native PTY as applicable. Isolate runtime fixtures in disposable workdirs
  with synthetic HOME/XDG and Git settings, no personal state or credentials.
  Never use the checkout or its parent as a fixture or cleanup target.

```text
Change related in-tree APIs together; temporary breakage during a sweep is OK.
Maintain the usable build. Repair affected callers, tests and docs together;
run combined gates per sweep, not per helper. Recheck the affected coding path
when shared behavior changes. Record commands, results and gaps in the owning
TODO. Use plain Cargo in the root dev shell, normal target, one writer.

Keep authority, CAS/writer fences, intent before effects, v54 delivery, paid
results, unknown/no-replay, disclosure and isolation intact. No new grants,
schema/protocol changes, §10.4 continuation, credentials,
live providers, spend, generated code, activation, downstream edits, subagents,
branches/worktrees, pushes, publication, deployment or external policy changes
without explicit authorization. Keep blocked profiles open; continue unblocked work. Do not
rearm the general loop. For long jobs use a terminal wake and 20-minute
progress checks. Inspect actual output and exit status.
```

## Main-plan context

```text
Use .agents/plans/TODO.md for order. These notes preserve prior progress.
For the trial work read .agents/plans/harness2-parity-2026-12-20/{TODO,README}.md
and .agents/plans/harness-trial-foundations-2026-12-20/{TODO,PARITY}.md.

A1 — Preserve target/aw-daily/aw. See .agents/docs/BROWSER-WORKSPACE.md
"Use AW for daily coding". Combined Chrome repair, Git Review, pinned
report, summary receipt and cold recovery passed with a local fixture on
the rebuilt target/debug/aw after updating the unstaged row test selector.
An earlier timeout before Steer remains unexplained. HTTP, attached native
and VS Code approval passed on the original A1 build. Repeat
python3 -B examples/sdk-client/test_web_approval.py --aw "$AW_BIN" --chrome
"$(command -v google-chrome)" on the newly built binary after shared changes.
A fixture is not adoption. Real use and follow-up still need the user’s
chosen task and provider.

A2 — The offline fixed-host example passed with default and durable-only
features. Keep cargo run -j 2 --offline --locked -p aw-cli --example
harness_trials working without an editor. See examples/harness_trials/
{main,worker,compare}.rs and .agents/docs/SDK.md "Compare two native
revisions without activating either". Reuse the public owners and original
keys. Recovery reads currently stop after inspection: no fresh allowance,
restored process-local State, rerun or activation.

B — Native offline H1–H5 passed. See .agents/docs/SDK.md "Run offline
invoice trials". Keep --harness2 optional. The cold resume demonstration
retains controller decisions in memory and does not restore a live task.
No generated code, quality or foreign package claim. H6 is independent.

Providers — Start with .agents/plans/provider-contracts-2026-12-20/{TODO,README}.md
and crates/aw-providers/README.md. Portable dialects, typed controls and
model/endpoint observations and opt-in local metering are in place.
A same-API URL override preserves unmanaged connection generation
values and resets, not destination claims, keys or the old profile's
exact model rules. Separate bound policy and Session layers still apply.
Model policies flow from organization, user and connection to workspace,
project and Session. /models and /model-policy share the local HTTP contract.
Check the exact candidate before a Workspace or memory-only RPC model
change. RPC additionally requires the approved model list.
Revalidate the live account when changing models. Never restore a
revoked or replaced grant from the Agent's original descriptor.
Workspace prompts must not fall back from an explicit account. Reject
same-user Actor identity mismatches before submitting Input.
Fresh main routes must preserve the working lease and Session controls.
Check the known target or all classifier candidates before admission.
A recovered Run is not a settled Actor Input. Refuse native routing
and retry before side effects if any branch holds an unsettled Input.
For fresh routing also check admission on the current Agent and the
exact Input ID. Even an inspected ID cannot be reused at the same Turn.
For a bound native SQLite retry hint, check the live identity and any
consumed route before forking, then reselect after switching branches.
Use current Session controls. Do not reclassify or replay an unknown attempt.
For /retry use the exact last Turn, not the Session hint page. A refusal
is not permission to submit a new operation. Keep autonomous retries
separate from interactive authorization. Both respect the stored limit.
Check project approval before a retry fork and at submission. Never
reapply the default template or carry retry authority across commands.
Require the original actor for interactive confirmation. Do not treat
waiting_user as proof of approval; the trusted host must obtain it.
For autonomous retries, check the shared root and the child's synthetic
Run root. Acknowledgement settles only the affected Session. A historical
hint is not a schedule, and a claim is not dispatch.
Restore history before publishing a new Agent or Job runtime on a
profile edit. A Job-bound memory Agent cannot transfer history.
Profile defaults and /compaction select live methods. After /model-policy
rebuilds the Agent, keep the pending name only on the same Session,
branch, provider and model. Recheck the new menu and authority.
Native menus can include Compactors and Responses methods. Standalone
needs an owner journal and retains the entire returned window. Never
dispatch a retained call as a new proposal.
Chat and Gemini accept only candidate zero. Keep omitted indices
distinct from malformed values. Reject incompatible call types on
Chat and native Ollama, and invalid Gemini roles or function IDs.
Messages can supply tool input as an initial object or complete
streamed JSON. Missing input is not an empty object.
Gemini must finish between SSE events. Do not release calls with
pending data or treat HTTP EOF as the missing blank separator.
A Gemini STOP cannot rescue malformed finish or prompt-block reasons.
Wait for the native Ollama HTTP body to finish before releasing tools.
Reject records after done:true. A malformed non-null finish reason is
not an implicit stop on Chat or Ollama. Preserve SSE marker handling.
Check Responses function indices against streamed non-function items,
text, refusals and content parts before releasing calls. Ordinary
streams can omit the final output list and text indices. Malformed
non-null indices or final argument fields block tool release, not
structured refusal or incomplete handling. After argument or item
confirmation, further bytes on that slot invalidate the proposal.
For strict answers, a refusal in any slot discards all calls. The meter
can have a terminal report even though the Turn is incomplete.
Keep private windows with the live executor. Check indexed deltas
against the message. Nonempty text confirmations with an output index
require a message; check the exact part if its index is supplied.
Conflicts block calls and replay; keep usage unconfirmed.
Recheck live journal scope before replay and HTTP dispatch, including
after CompactJournal::check. Restoring the branch does not unlock a
reserved request. A paid window incompatible with the model's tool
settings stays pending, never pruned or resent.
Usage on a rejected compact response does not establish a paid window
or permission to settle or retry.
Per-request overrides (including thinking budgets) require memory-only
Turns. Cache::admit_request and full CLI --model-require-snapshot select
fresh evidence for one request; dispatch never opens the cache.
Conflicting discovery rows preserve prior data. A valid catalog
can be saved even when local settings block listing. Cache::detail and
`aw model show` resolve just the requested ID. Check a valid Gemini
2.5 budget alongside incompatible bundled 3.x references.
An unlisted price is not a contract. With a Pro budget of 128,
Flash-Lite's saved rate is visible even when local controls are null.
OpenRouter parameter checks include inherited settings and strict schemas.
Generation checks local context with or without discovery. A cached limit
does not constrain a request unless the host selects the snapshot.
Gemini and Azure check model paths in generation preflight. Azure
limits apply per deployment, independent of the Chat token field.
Full CLI memory-only print checks inherited settings with no override.
Saved profile and Session policy refusals use one JSONL error.
An allowed model list is not a selection, even with only one entry.
A valid request does not repair an invalid Session during startup.
In an already selected SDK Turn, check media and visible tools against
the effective request, not the generation settings it replaced.
Deterministic Chat resets temperature to zero. Check the bound and
writer even if the resulting value is unchanged. After a listener move,
resolve exact-model rules for the new API kind and check its wire fields.
Personal Messages and OpenRouter budgets must leave room under a
shared output ceiling. Keep inherited options for an inactive preference.
An inactive personal max_tokens replacement also skips its own reset.
For an authorized reset alone under an 8,192 ceiling, check Messages
at 4,096 and standard Chat at 8,192 before snapshot admission.
Validate executable OAuth and persisted server profiles before replacing
a live account. Keep explicit server checks first and secret reads lazy.
OAuth Responses omits advisory max_tokens and temperature only after
policy resolution. Refuse required values before refresh.
Revalidate the selection between protocol and metadata callbacks.
Keep metadata resolution separate from generation checks. Device run
checks the final token cap after model policy and pins the grant before
opening receipts. Do not treat a connection default as the effective cap.
Check tool history against explicit model exclusions before reservation,
even if the active schema list is empty. For DeepSeek thinking with tools,
check every assistant continuation after device reconstruction or before
a live SDK Turn with generation options. Keep dispatch-time binding checks.
Device consent may change during capability checks. Recheck after each
callback, before the next callback or reservation.
Strict answers: schema alone means Responses. Check request permission
for Options even without schema_protocol and after snapshot admission.
For a memory-only Turn, RequestOptions.schema_protocol can also select
chat, messages, gemini or ollama. The latter two reject projected tools
and history before Started. No change to journaled Turns or bare schemas.
Chat and Messages keep the schema across tool rounds. Validate only
the final reply, never streamed tool progress.
Reuse the five-codec CLI, cold receipt and Chrome checks in
the provider TODO. Native Ollama accepts one optional caption then
PNG/JPEG images (not Cloud). Check test_web_attachments.py for lost
replies and cold downloads. A flat image fee does not identify how many
input tokens were ordinary text.
Keep model paths exact in setup, offline lists and slash completion.
Use catalog::configured_ids for configured candidates without a cache.
Never turn a filtered-empty replacement into the profile allowlist.
test_responses_input.py covers two-page Gemini refresh. A bad cursor,
malformed list, conflicting generation eligibility or a duplicate
conflict outside `include` cannot replace a usable snapshot. Check
Gemini thinking defaults after a reset, including a snapshot denial
and temperature zero.
Malformed top_provider, OpenRouter architecture, tool and thinking
flags or Messages lifecycle values cannot erase previous observations.
Only OpenRouter interprets object-shaped reasoning descriptors.
A Gemini tool refusal applies to the exact snapshot ID, including
retained history. The URL alone is not the ID. Signed continuations
also stay with the original ID even if both forms are authorized.
A selected effort list constrains resolved DeepSeek levels, not switches
or deterministic text. Use ModelContract::wire_effort for admission and
encoding. Request resets of Responses verbosity or Ollama thinking last
one Turn. A verbosity reset keeps the strict schema. Ollama's effort metadata
in the HTTP test is SDK-supplied, not native discovery. Messages and
Gemini bind private tool follow-ups to attachments even without
generation overrides. Check ordered PNGs in tests/http_providers.rs
with standalone prompt-image, prompt-media and Full. Chat and Responses
use the original message ID, not a text match. Later Turns get labels.
OpenRouter: Chat and Responses explicit off send the effort "none".
OpenAI-compatible Chat/Responses discovery retains an empty parameter
list. Reject standalone DeepSeek switches, native Ollama booleans and
Gemini budgets against an empty list, not inferred Gemini defaults.
Do not infer a normalized name from a native control. Nonempty native
lists outside OpenRouter supply tool evidence only.
SDK parameter facets are normalized: ["tools"] excludes a Chat output cap.
On Ollama, ["temperature"] excludes a cap but says nothing about think.
Test both the list value and conflicts with inherited temperature.
Gemini temperature remains independent with an SDK-supplied default-on
or mandatory reasoning observation. Native refresh need not report it.
With thinking denied and default-on selected, Flash-Lite needs explicit
zero or instant. Test both omission and reset, not just the resolved flag.
Pin the whole card for the meter's connection, not the cache handle's
name. Neither removing an override nor reporting another model
replaces the requested model's pinned rates.
Manual catalogs hide reported rates, not user prices. A fixed rate
can remain visible after its discovery quote expires.
Prompt-band selection ignores conflicts and unknown UTC conditions
below a definite higher match. A possible tie still needs resolution.
At a tie compare the same units and exact picoUSD, not display strings.
An empty winning SDK band leaves time-adjusted rates intact. Do not
translate a raw OpenRouter override without prices into that band.
A five-minute write rate needs a split the simple SDK price cannot express.
Malformed search counter containers invalidate usage in Messages and
OpenAI-compatible replies. Preserve earlier counts on omission.
OpenRouter server-tool details are not a second charge. Keep reported
credits separate from known lines and incomplete estimates.
Check the picoUSD sum before rounding. Overflow leaves no subtotal
even when the individual lines and rounded amount would fit.
Chat, Responses and Gemini reconcile split usage before publishing each
report. Responses returns the latest input and output counts even
without a meter. Totals bound omitted parents without filling them in.
On Messages input or Gemini output overflow, keep independent counts
for inspection but never estimate from a prior total. Check co-reported
Messages reads plus writes for overflow even before ordinary input arrives.
A rejected Ollama terminal message or a recognized Messages stop can
carry counts. This includes refusal, context-limit and unclosed-block
errors. Keep the attempt unconfirmed.
Keep complete in-budget usage and text even if that same chunk
contains a corrupt line or crosses 32 MiB. Neither permits tool release.
Gemini totals can precede thoughts or tool counts. On stream loss,
check bounds without assuming omitted counts are zero. Reconcile known
modalities at publication. Match unknown prompt and cache labels only
within one frame. Retain their numeric bounds for late totals; revising
one side alone leaves only aggregate evidence for those labels.
Keep tool prompt work out of ordinary tokens and compare candidate details
without thoughts.
Chat reasoning can leave the output split unknown even on a rejected
frame. Keep the meter separate from the failed invocation record.
Gemini thought text without a count leaves candidates priced but no total.
Effort or a signature alone is not usage. Never infer a thought count.
A zero count for one cache lifetime does not rule out other writes.
Omit overlapping media tokens, not independent reads or fees. Messages
adds reads and writes to ordinary input. If a lifetime shows writes
but the aggregate is missing, leave inclusive input unknown.
A partial cache breakdown is not a hit count. Hits plus misses bound
media input tokens but never supply a missing prompt count. Check
cached-audio prices even without a generic cache rate. Conversely,
a generic read rate alone does not make unsplit audio uncached.
If every read was text, no audio or visual token was a read.
Keep an omitted cached-audio count absent.
Gemini cached image detail without total reads is evidence of a split.
A later zero for another modality cannot restore the token prices.
Do not sum overlapping subsets. Known uncached tokens are disjoint
from reads and cannot exceed reported misses. Keep a known flat image fee
when only the token overlap is ambiguous, not when the tariff
could charge for both images and image tokens.
Gemini tool prompt details alone can show extra work. Compare
OpenRouter executions, not requests, with searches after the last
usage update. Co-reported detail overruns survive later corrections.
Ollama route observations include nonterminal frames.
No permission for durable changes, automatic probing or secret inheritance.

Pi — Follow PARITY.md "Delivery order" and HP-6 AUTHORING.md. Start with
examples/sdk-host/src/process_review.rs and examples/process-extension-ts/
README.md "Run one installed review package". Both normal delivery and
--lose-reply passed: Tool, veto, View, typed State and Handler recovery.
--reload passed: review.2 adds locations; retained Tool selection, Handler
and incompatible State blocked publication. Read SDK.md "Reload a configured
live ABI 3 package" and "Fence a package shared by durable Actors".
tests/jobs_list/process_reload.rs covers native Defer, detached Bash, late
reservation and worker release. --withdraw passed: an attached Handler
blocked removal. After suspension, withdrawal and explicit reinstall with
a newer Tool epoch, the old binding failed. Fresh bindings read State at
sequence 1 and acknowledged the same pending receipt once. No replay.
See SDK.md "Withdraw a configured live ABI 3 package" and the foundations
TODO, "Pi host integration" and "Tests and verification".

HP-6 — ProcessOwners in src/actor_owner/process.rs retains all original
Services before admission. SessionStore::with_settled_agents checks them
in one immediate transaction, never across async describe. Both orders
passed in tests/jobs_list/process_reload.rs: either detached Bash Job,
late reservation or retained worker blocked publication without replay.
Check known Hook, View and Action pins before launch, plus Handler pins
on live reload. After loss a detached Job and a weak Action pin each
blocked exact restart. AgentProcess::replace now updates the installation
in place. The same Services guard every generation; bind and authorize
fresh members explicitly. Never reconstruct a controller or nest single-owner
checks.
No automatic discovery, remote maintenance, durable operation recovery,
packaging or foreign compatibility claim.
```
