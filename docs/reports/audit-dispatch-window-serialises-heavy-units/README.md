# AUDIT-DISPATCH-WINDOW-SERIALISES-HEAVY-UNITS

Base `f1ddac93f`. Fluent Bit `1a9b0d532ff372562f215e69d83555599bbaa06e`
prepared inputs (shared, read only). User decision 2026-12-04: "launch the
sync pre-pass and dispatch-window cards".

## Probe (base, before any change)

**The window.** `qcore_audit::parallel::run_ordered` starts tasks on `jobs`
threads in the caller's dispatch order (heaviest first by source bytes,
`current_route::task_dispatch`), but a worker may take only an index in
`[frontier, frontier + jobs)`, where `frontier` is the number of results the
consumer has taken (card `62f10abda`, AUDIT-IR-WORKING-SET, "Bound audit
working sets"). Its report states the purpose: bound the products that are
computed but not yet consumed (the earlier four-job OOM receipt), not the rows
a consumer intentionally keeps. At most `jobs` products are started but
unconsumed at once.

**What a retained product is.** The unit phase's consumer
(`current_route.rs`, the loaded-contract and refutation-table phases) calls
`EntryOutcome::park`, which moves the report rows (`units`, `bounds`,
`bounds_evidence`, `null`, `null_evidence`, `callback_members`) into a
postcard spool on disk (`retained_products::Spool`) and keeps only the report
shell, the console text and the counts in memory. So the window bounds the
**unparked** outcomes: rows as `serde_json::Value` in memory, between a
worker finishing a unit and the consumer reaching it. The spools are numbered
in consumption order, so their sizes per unit can be read off disk during a
run without a code change (`scripts/spool_sampler.py`, sampled every 5 s);
the in-memory form is larger than the postcard bytes, so the spool size is a
lower-bound proxy.

**The serialisation** (from AUDIT-WALL-TIME-MEASURE's 16-job device run):
`rdkafka_admin.c` (source rank 0 by bytes, 856 s) held the frontier from
267 s to 1,124 s; `rdkafka_mock_handlers.c` (source rank 5, 863 s) lies
further on in librdkafka's group and was outside the window until then. Both
are among the 16 heaviest sources, as is `rdkafka_metadata.c` (rank 15,
427 s); `rdhttp.c` (237 s) is rank 62.

**Callers.** `run_ordered` serves the `current` route's unit, cross-unit
export and import phases, the configured and pinned routes, the checkpoint
runner, the member pre-pass and the link audit; every caller with a dispatch
order passes `heaviest_first` of source bytes, and the rest pass `None`
(task order).

**Design chosen at the probe.** Keep the window and add a heavy lane: the first `jobs`
tasks of the dispatch order may start at any time. The weights are known
before dispatch, so the lane is fixed when the phase begins. Started but
unconsumed products are then at most `jobs` inside the window plus `jobs` in
the lane, `2 * jobs`. With no dispatch order the lane is the first `jobs`
tasks, which the window already admits, so those callers keep the window's
exact rule. Bounding by retained memory instead was not chosen: a product's
size is known only after it is computed, so it cannot decide a start.
That lane was the first implementation (`818ddf8a9`). It was replaced before
any tip measurement, below.

Commits: probe `966340448`, prediction `eb2b86f2d` (frozen; it describes the
lane), the lane `818ddf8a9`, script fix `79f0fed55`, lane test fix
`d2f065b4c`, the shipped rule `857b7895b`, this report.

## Base measurement (timing device, 16 jobs)

The device is AUDIT-WALL-TIME-MEASURE's: the opt-in `current --monkey-linked`
run with the two sync-declaring modules dropped (`NO_SYNC=1`,
`scripts/drop_sync_modules.py`), so the 10p/10q sync pre-pass returns at once.
It analyses fewer contracts; its verdicts are not the route's and are not
reported. Only its timings and its byte identity are read. Base release
binary from a `git archive` of `f1ddac93f` (`private/dw/side-base`), the
shared 1a9b0d53 prepared inputs (read only), an `audit` gate slot,
`QCORE_AUDIT_PROGRESS=1`, `scripts/timed.py` (`artifacts/base-j16-device.json`):

| | base `f1ddac93f`, 16 jobs |
|---|---:|
| wall | 2,513.9 s (exit 0) |
| setup / member pre-pass / tail | 18.9 s / 208.4 s / 12.8 s |
| units under the loaded contracts (187) | **2,273.8 s**, unit sum 6,540.8 s, 2.88 workers busy on average |
| slowest units | `rdkafka_admin.c` 937.5 s, `rdkafka_mock_handlers.c` 899.2 s, `rdkafka_metadata.c` 478.5 s |
| peak RSS (`wait4`, audit process / slot tree) | 11,101 MiB / 11,367,220 KiB |

The pair again ran back to back. **Retained products:** the 185 parked
outcome spools (two units park none) total 139,700,673 postcard bytes, median
213,840, largest 16,813,728 (`scripts/spool_sampler.py`, 527 samples; the
in-memory unparked form is larger, so these are lower bounds). Even the
largest 48 together are a few hundred MiB against an 11 GiB peak.

The provider checkers of a `git archive` of `f1ddac93f` do not build with
`--locked`: `providers/Cargo.lock` lacks `qcore-c-gateway`'s `postcard`
dependency. Both side trees refreshed that lock offline before the runs (side
trees only; nothing committed).

## The model, and why the lane was replaced

`scripts/simulate.py` and `scripts/explore.py` replay `run_ordered`'s
admission over the base run's 187 measured durations, in its task order
(`artifacts/order.txt`, from the console, `scripts/task_order.py`) and source
weights, with contention not modelled. The window replay gives 2,272.5 s at
16 jobs against the measured 2,273.8 s, so the model reproduces the
serialisation. Unit-phase model (`artifacts/sim-base-j16.json`,
`artifacts/policy-model.txt`):

| rule (bound on started-but-unconsumed) | 8 jobs | 16 jobs |
|---|---:|---:|
| window (base; `jobs`) | 2,973.5 s | 2,272.5 s |
| window + lane of the `jobs` heaviest (`2 * jobs`) | 1,993.7 s | 1,299.8 s |
| window + budget 1 per job beyond it (`2 * jobs`) | 1,685.5 s | 1,199.0 s |
| **window + budget 2 per job beyond it (`3 * jobs`), shipped** | **1,189.3 s** | **1,020.5 s** |
| window + budget 4 per job (`5 * jobs`) | 1,104.2 s | 976.7 s |
| no bound | 937.5 s | 937.5 s |

The lane gives worker time to the heaviest units only; once they finish,
medium units beyond the window are again serialised behind the frontier. A
budget on the started-but-unconsumed count, spent in dispatch order, does
better at the same bound and much better at `3 * jobs`.

## The change

`crates/qcore-audit/src/parallel/dispatch_window.rs` (new) holds the rule: a
task inside the window `[frontier, frontier + jobs)` may always start (so the
frontier task always runs and the phase always progresses); a task beyond it
may start only while fewer than `BEYOND_WINDOW_BUDGET_PER_JOB * jobs` (2 per
job) tasks are started but unconsumed. Workers still take tasks in the
caller's dispatch order (heaviest first). Tasks beyond the window only grow
through a start that leaves the count at most `2 * jobs`, and tasks inside
the window are at most `jobs`, so **at most `3 * jobs` products are started
but unconsumed** (48 at 16 jobs), against `jobs` before. Callers with no
dispatch order (task order) now also run up to `2 * jobs` tasks ahead of the
window, under the same bound. Consumption stays in task order on the calling
thread: console, report rows, counts and the first error in task order cannot
depend on admission. A pure scheduling change: nothing modelled changes, so
no Lean change.

Hook point: `crates/qcore-audit/src/parallel.rs` `run_ordered` (one
`mod dispatch_window;` line, the worker's `position(...)` predicate, the doc
comment) and its test module.

**Tests** (`parallel.rs` tests and `dispatch_window.rs` tests): the bound
with live products at 2, 3, 4 jobs under reversed dispatch, and at 2, 4, 8
jobs under three dispatch orders with a slow head and a slow consumer; a
random-schedule replay of every admission decision at 1-5 jobs that never
exceeds `3 * jobs`; consumption order and first error at 1, 2, 3, 8, 16, 64
jobs under four dispatch orders; and the heavy-first shape (task 0 heavy,
task 40 heavy beyond the window), where task 0 waits for task 40 to start.
With the beyond-window start disabled that test fails ("task 40 did not
start while task 0 ran (2 jobs)", exit 101) and with the rule restored the
19 `parallel` tests pass (`scripts/mutation_check.sh`, a `build` slot,
`private/dw/mutation/`).

## Not measured

Stopped by integrator instruction (merge onto the batch tip now; no new long
runs). So **no tip device run exists**: the tip unit-phase time, the tip peak
RSS, and the report and console identity base vs tip and at 8 vs 16 jobs are
**not measured**. One tip 16-job run of the replaced lane binary was queued
and withdrawn before it started. The 1,020 s / 1,189 s figures are a model
over base durations, not a measurement; overlapping the heavy units adds
contention the model does not include. Identity rests on the construction
(consumption in task order, unchanged since W44-AUDIT-PARALLEL-UNITS) and the
order tests, not on a byte comparison. The base run's artifact digests are in
`artifacts/base-j16-digests.txt` for a later comparison. Pinned routes
(`quirin-audit measure --declared`) cannot run on this host and were not
attempted. The prediction (`PREDICTION.md`) is therefore unchecked, except
that its lane-era expectation for the lane design is contradicted by the model
(1,300 s, not under 1,200 s, at 16 jobs).

## Increment paragraph

**AUDIT-DISPATCH-WINDOW-SERIALISES-HEAVY-UNITS** (user decision 2026-12-04;
[report](../../reports/audit-dispatch-window-serialises-heavy-units/README.md)).
`parallel::run_ordered` let a task start only within the next `jobs`
unconsumed positions, so on Fluent Bit 1a9b0d53 the two heaviest librdkafka
units ran back to back (base `f1ddac93f` timing device, 16 jobs: unit phase
2,273.8 s, 2.88 workers busy, peak RSS 11.1 GiB). A task beyond the window may
now start while fewer than `2 * jobs` tasks are started but unconsumed, in
dispatch order (heaviest first), so retained products are at most `3 * jobs`;
consumption stays in task order. A replay of the measured durations models the
unit phase at 1,020 s (16 jobs) and 1,189 s (8 jobs); the tip run, its peak
RSS and the base/tip byte identity were not measured (stopped for
integration). Scheduling only: no verdict, rule, contract or Lean change.
