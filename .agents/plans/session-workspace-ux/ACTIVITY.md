# Agents and Activity · follow the cause, not just the log

[Overview](README.md) · [Files](FILES.md) · [Machines](MACHINES.md) ·
[Delivery](TODO.md)

## Every Agent opens the same way

```text
  Checkout redesign › Main › Frontend › Visual tests             studio

  Conversation      Files 2      Activity 1             This Agent ▾

  Assigned by Frontend   Check mobile and desktop checkout.   Origin ›
  Visual tests
  The total overflows at 375px.
  ▸ Captured 2 screenshots                              Inspect files ›

  ● Running browser tests · studio · 42s                     Output ›
  Message Visual tests · studio                       Interrupt turn
```

- Expand a family in Sessions to arbitrary authorized depth, with disclosure
  for completed siblings. Show the assignment, delegate, status, location
  change and blocking reason; drill down for mode, delegation budget, scope
  and origin. Page broad families. Don't turn every child into a permanent tab.
- Default to the focused Agent plus visible descendants for summaries, Files
  and Activity. Collapse the selector to **This Agent** for a leaf. Offer
  **This Agent**, **With descendants**, **Entire family** when applicable.
  Conversation always shows one Agent's own authorized history, not a merged
  transcript. Include child work through linked summaries and returned results.
- Keep delegation, fork ancestry, Session branches, team proposals and Git
  worktrees distinct. An assignment without a resolved child is pending, not a
  phantom Session. Deep links resolve exact identities; guard cycles and stale
  references. Back returns to the assignment or original inspection point.
- An Agent can finish while its process or watch continues. Show ongoing work
  with the responsible owner. Don't infer that a parent is waiting from the
  mere existence of an active child, nor that all descendants stopped.

Native **F1 → &** follows the owner's bounded list of visible local
delegations from the current Session. Search can reveal deeper descendants
without adding them all to the rail. Keep the direct parent and current
Agent available. **Ctrl+O** inspects the selected Agent or Session branch
with the existing reader; **Enter** keeps its explicit focus/resume meaning.
No saved run state supplies a live wait, a Job or an input destination.

### One composer, one recipient

| Intent | Experience and admission |
| --- | --- |
| Inspect a child | Same transcript, Files and Activity views. Peek, pin or open read-only (`o` in native Sessions) without changing the current writer. |
| Talk to the child | **Message Visual tests** / explicit activation invokes the current owner checks. On success show the single composer labelled with recipient and machine. A pin remains read-only. |
| Give input while busy | Distinguish a follow-up from **Steer this turn** and **Interrupt this turn** where offered. Bind to the exact recipient and, for live controls, turn. Show pending versus applied. |
| Return to parent | Restore the previous view. Back never sends input or silently switches writers. **Message Main** restores Main's independent draft and caret. |
| Cancel a job | Target one exact Job. State what may continue. A request isn't confirmation that a process exited. |
| Stop a family | Separate action only if the owner supports it. Preview exact affected Agents, Jobs, excluded targets and partial outcomes. Never alias Interrupt to a recursive kill. |

Protect unsent text per exact destination in bounded presentation state. Don't
persist another plaintext history. An unsaved draft has its own identity; never
transfer it to a newly focused tab. If the current owner is busy, unreconciled
or not allowed to activate a child, keep inspection available and retain the
draft. Don't acquire a second writer. A parent relationship, transcript grant,
job status grant or permission to send ordinary input never implies steering
or cancellation rights. Keep the actual control destination visible.

## A small vocabulary

| User question | Presentation | Existing semantic owner |
| --- | --- | --- |
| Why? | Task or assignment | Intent attached to an Agent, turn or delegation; not a second execution system |
| Who? | Agent | Participant, history and input boundary |
| What is running? | Job | Existing Agent/turn, finite process or graph, or durable source Job |
| What happened? | Event | Source-local immutable fact |
| What happens next? | When … → … | Existing subscription or schedule rule |
| Did it reach the Agent? | Wake | Addressed input from an authorized delivery, not a new worker |

A tool call is an invocation in a turn. It may finish immediately, dispatch
several Jobs or observe a Job created earlier. A process is inspected through
its owning Job or graph node. An alarm is a deadline source. A watch is a
condition or stream. A schedule describes intended occurrences. Waiting is a
relationship with a reason, not a new queue.

## Now, at three levels

**One line above the composer**, only when useful:

```text
  ! Frontend needs write approval · ui                    Review ›
  ◐ Waiting for Tests → cargo test · builder · 1m 32s     Output ›
  ● 3 agents working · 2 jobs running                       View ›
  ◷ Next check at 16:30 · today                          Details ›
```

Show one of these, not all four. Prioritize actionable attention or uncertain
effects, a confirmed blocking dependency, foreground progress, background
work, then a relevant next wake. A hidden watch alone doesn't keep an idle
composer busy. Coalesce rapid changes and suppress repeated announcements.

**Expand in place** for the short list of active participants and dependencies.
Choose the reason to open the exact object; choose **All activity** for the
complete authorized scope.

```text
  Activity      Now    History                     Entire family ▾

  Needs you
    ! Frontend      Write design-assets/checkout.svg       Review ›
  Running
    ● Tests         cargo test                    builder    1m 32s
    ● Frontend      Development server            atlas        12m
  Waiting
    ◐ Main          Waiting for Tests                         Why ›
    ◐ Tests         Waiting for cargo test                 Output ›
  Watching
    ◉ Frontend      src/ changes → notify Frontend
  Scheduled
    ◷ Main          Today 16:30 → wake Main
  Recently finished
    ✓ Tests         Generate fixtures                            8s
```

Hide empty sections. Deduplicate open items by owner and exact reference:
a waiting row points to its dependency; it is not another job. A durable
alarm or watch counts once, not once per event. Count active Agents separately.
Group related work by assignment on request. Keep actionable denials, failures
and unknown outcomes reachable after the conversation scrolls away.

### Inspect the chain

```text
  Main is waiting for Tests
    Tests is waiting for cargo test                         builder
      cargo test · running · 1m 32s                 api / checkout

  Output       Details       Events
  ──────
  test orders::create … ok
  test orders::refund … ok

  When settled → wake Tests                           View rule ›
  Open calling turn        Send process input…         Cancel job
```

- Job details: originating turn/tool, Agent, exact machine/place, state,
  start/elapsed, command and permitted arguments, graph dependencies, tracked
  processes, output streams, result, settlement and linked Events. No process
  scan. Distinguish a process, an interactive terminal and a model call.
- Bound output with visible gaps, truncation and jump-to-live. Reading a log
  doesn't acknowledge it, consume input, trigger a retry or alter retention.
  Process stdin and EOF require explicit supported targets; never type into
  the Agent composer or a hidden PTY as a proxy.
- **History** interleaves visible invocations, results, file effects, approvals,
  job transitions and wake deliveries. Filter by Agent, task, tool, Job,
  machine, place, state and time. Link both ways: turn ↔ call ↔ Job ↔ Event ↔
  wake ↔ receiving turn, and call ↔ file version. Missing edges stay unknown.
- Tool details show permitted inputs, outputs, durations, result and affected
  objects. Summarize repeated reads without losing individual calls. Preserve
  authoritative answers and label omitted traces. No private reasoning,
  credentials or unauthorized output. Use each owner's order and explicit
  causal links, not a fabricated wall-clock ordering across machines.

## Time, conditions and delivery

Use one sentence builder or inspector, not a separate application per trigger:

```text
  At 16:30 today                      → record an event
  When cargo test settles             → wake Tests
  When src/ changes                   → notify Frontend
  Every weekday at 09:00 Europe/Paris → run the configured schedule
```

Expose only supported combinations. Show source host, condition, destination,
time zone, next occurrence, missed/overlap policy and whether an active driver
is required. Preview the resolved time and intended action before creating
anything. An armed source without a subscription is meaningful: **Event only**.
For a standing watch distinguish change-stream delivery from wake on settlement.

Inspect the actual chain: **due → fired → delivery pending → input accepted →
turn started → result → settled**. These are possible facts, not a progress
animation. An occurrence can be skipped, a wake withheld, a turn held, or an
acknowledgement missing despite acceptance. Display only evidenced steps.
Disabling a rule, cancelling its source, withdrawing a pending input and
interrupting a turn are different actions. Don't rewrite history or auto-replay.

Reuse [DL-200](../dl200-unified-jobs-agent-events-2026-11-20/README.md),
[SDK](../../docs/SDK.md) and [tool contracts](../../docs/TOOLS.md). A view
never installs a wake. No second scheduler, implicit cross-store subscription,
model tool or privileged control channel. Where APIs offer status but no
control, present a useful inspector and a precise reason actions are absent.
