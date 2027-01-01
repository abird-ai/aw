# Execution resources

[Execution placement](EXECUTION.md#current-support) · [CLI](../../docs/CLI.md#session-execution) · [SDK](../../docs/SDK.md#hosted-session-workers)

## Choose the boundary

- **One ceiling for everything:** use the service manager. No AW flags,
  delegation or per-process setup required. Leave capacity for the listener,
  journal, credential handling and recovery.
- **Independent work:** AW chooses the resource tree; Linux enforces it.
  A `ResourceDomain` is a live accounting handle. Clone to share; create a
  child to narrow. Neither equal policies nor matching Session IDs imply
  sharing. Never persist a handle, trust a PID as an owner, or ask the model
  for limits, device IDs, controller paths or a profile.
- To reserve headroom across Sessions, pass the same explicit outer
  handle to `Execution::in_domain` or `SessionProcess::in_domain`.
  Add `resources` for a fresh narrower allowance per Session. Without
  a parent, Session trees are siblings under the service.
- `Execution::resources` covers the Session process, private compute teams,
  shell and Graph processes, attached local MCP peers and nested child work.
  One Session allowance, not a new one per Turn, Tool or Job. A switch
  to a new identity from a reusable policy starts a fresh allowance;
  outstanding Jobs retain the original one.
  `Worker::resources` adds a ceiling around just the selected process and
  descendants; threads share it. A child cannot relax an ancestor.
- Shared component groups and ABI 3 installations have **collective** worker
  budgets outside their callers' trees. A private Session cannot lend its
  budget to an unrelated shared Agent group. Use explicit shared placement
  only when collective charging is acceptable.
- Direct execution and in-host threads have no separate hard budget.
  In-process filesystem effects, model transport, Store and other host code
  stay in the owner. Constrain remote execution at the remote executor.
  Resource placement does not replace ToolPolicy, approvals, sandboxing,
  output caps, deadlines, cost limits or Store execution-root exclusion.

## Linux host

Example service settings, not an installed unit or recommended defaults:

```ini
[Service]
Delegate=cpu memory io pids
DelegateSubgroup=aw-owner
MemoryHigh=6G
MemoryMax=8G
CPUQuota=400%
TasksMax=512
```

- Use an **unprivileged**, dedicated service with cgroup v2 mounted once
  at `/sys/fs/cgroup`. The empty delegated unit owns the `aw-owner` leaf
  and fresh AW budget branches. No external service manager calls per worker.
  Enable only requested controllers under the delegation. No changes to
  ancestors or existing service configuration. Avoid whole-unit OOM kill
  policy if unrelated Sessions must survive a workload OOM.
- Each launch has a separate leaf under its charged branch. Bind before
  exec from a trusted launcher, using a pre-opened `cgroup.procs` and
  child self-placement. Check every task ceiling after migration: Linux
  limits fork, but migration alone can exceed `pids.max`.
- Require Landlock ABI 3+ and no-new-privileges. Constrained programs cannot
  write or truncate under `/sys` or change its directories. Writable paths
  must be under existing top-level directories other than `/sys`.
  Keep the mount layout stable. Do not pass writable controller descriptors
  or expose privileged or same-user brokers to untrusted workloads.
  This guard is **not** adversarial same-UID isolation or a general sandbox.
- Fail closed on unsupported platforms, missing controllers, invalid
  delegation, incompatible placements or launch setup errors. The normal
  no-policy path creates no cgroups, rulesets or resource runtime.
- Keep launch custody through cancellation, EOF, abandoned startup and
  background work. Sweep only the original leaf with `cgroup.kill`; never
  kill a sibling or an entire Session just because a worker exits.
  Do not upgrade ordinary Unix cleanup to proof of closed containment.
  Unconfirmed worker reap forfeits capacity. A populated group cannot be
  removed; the outer service retains responsibility on host death.

## Policy reference

Use comma-separated `key=value` pairs. Reject unknown and repeated controls.
Byte quantities take bytes or KiB, MiB, GiB, TiB. Weights are relative under
contention, not reservations. Kernel accounting granularity applies.

| Setting | Example | Kernel control |
| --- | --- | --- |
| memory-high | 768MiB | memory.high (pressure / reclaim) |
| memory-max | 1GiB | memory.max |
| swap-max | 0 | memory.swap.max |
| cpu-quota | 200% | cpu.max, 100 ms period, two CPUs of time |
| cpu-weight | 100 | cpu.weight, 1–10000 |
| tasks-max | 128 | pids.max, including threads |
| io-weight | 100 | io.weight, 1–10000 |
| read-bps / write-bps | 8:0:50MiB | io.max rbps / wbps, bytes per second |
| read-iops / write-iops | 8:0:500 | io.max riops / wiops |

The host selects the actual block device as `major:minor`. Combine different
rates on one device or name multiple devices. Device support, page cache,
writeback attribution and the I/O scheduler matter. Not a filesystem capacity
quota or a guarantee about network filesystems.

## Accounting and failure

Inspect `limits()`, `parent()` and `usage()?` on a retained handle. Use
`resource_domain()` on the Agent for its aggregate, or on a live Team,
Ready, Agent group or ProcessInstallation for its collective counters.
`ProcessReceipt::resources` is a final, optional leaf sample, not a durable
receipt format change.

CPU and throttled time, memory, peak, pressure events, OOM kills, task
counts and cumulative block bytes and operations come from the kernel.
Compare deltas over elapsed time for rates. Missing counters are not zeros.
An aggregate OOM count cannot by itself attribute a particular failed call.
Preserve original stop, receipt, uncertainty, recovery and no-replay semantics.

## Implementation

- [Resource handles and typed limits](../../../crates/aw-resources/src/lib.rs),
  [Linux placement and cleanup](../../../crates/aw-resources/src/linux.rs)
  and [controller write guard](../../../crates/aw-resources/src/linux/protect.rs).
- [Placement](../../../crates/aw-host/src/execution.rs) binds private
  routes before activation. The owner passes an opaque handle through
  `ToolContext`, not the worker protocol. Background contexts retain it.
- [Process](../../../crates/aw-process/src/lib.rs) binds before the original
  launch fence. A setup rejection before spawn is positive no-start
  evidence; post-launch uncertainty stays uncertain.
- [Delegated fixture](../../../crates/aw-resources/tests/delegated.rs)
  and [Session fixture](../../../tests/session_residency.rs) (`--delegated`)
  require a disposable delegated service and an absolute `AW_BASH`.
  `AW_TEST_IO_DEVICE` optionally checks kernel readback on the specified
  major:minor. Do not use a live AW service as a test fixture.
