# SYNC-PREPASS-WALL-TIME: the 10p/10q sync pre-pass

Base `f1ddac93f`. User decision 2026-12-04: "launch the sync pre-pass and
dispatch-window cards". Commits: probe `f50a02f1f`, prediction `41e2b6811`
([PREDICTION.md](PREDICTION.md)), change `56e4b124c`, Clippy fix `59904f5d8`,
this report. **Stopped early by integrator instruction** (merge running
cards onto the batch tip now): the full-size measurements below are partial,
and the tip's pre-pass time and full-route time are **not measured**.

## Status in one paragraph

The profile locates the cost: the C5 path reader of
`condvar_join_census::census`, in its unbudgeted test-root runs. The change
memoises that reader's callee runs across test roots and carries an
expression's states once each. Identity is shown **only on fixtures** (two
identity tests: memo on versus memo off, byte-equal census `Debug` and
byte-equal `RunSyncFacts` and site decisions). Base-versus-tip identity of the
run's 10p/10q facts on the Fluent Bit database is **not shown**: no tip run
over the full database finished before the stop. The pre-pass's tip wall time
and memory on the full database are unknown.

## Probe and profile (base census code)

`examples/sync_prepass_probe` (probe commit) runs `sync_prepass` alone over a
compile database under `fluent_bit/loop_owner.qv` and `libc/pthread_sync.qv`
(the only two modules that declare `resource_loop_owner` /
`resource_thread_sync`), times its phases and writes every 10p/10q site
decision (file, line, function, callee, full verdict `Debug`) and the
`RunSyncFacts` pairs and premises. `perf` is not permitted here; gdb could
attach to a probe that called `prctl(PR_SET_PTRACER_ANY)` before `exec`
(yama `ptrace_scope` 1), so a sampler attached every 20 s and took `bt 60`.

Full Fluent Bit 1a9b0d532 database (1,421 entries), 54 samples over 22 min
of base code (`private/probe/run-prof1/samples`, classified by
`private/probe/profile_table.py`):

| where | samples |
|---|---:|
| C5 test-root run (`run_root` -> `block`/`stmt` -> `expression` -> `run_function`, 4-5 callee frames deep) | 50 (92.6 %) |
| C5 path reader, stack cut at 60 frames above `run_root` | 4 (7.4 %) |
| file reading, loop-owner census, thread-entry reading | 0 (finished before the first sample, about 22 s in) |

The leaf frames are clones, comparisons and set inserts of the reader's
`Global` path states. A test root runs with no step budget; the database's
only test roots are the `TEST_LIST` entries of `tests/internal` (110 files,
about 1,050 entries), which is why the cost appeared only in the last 421
database entries. Each root re-reads every relevant callee once per incoming
state, and every root re-reads the engine's callees from the start.

A traced build (instrumentation not committed) printed each root's C5 time:
without any memo, the first 67 roots took 913 s (0.001 s to 102 s each; the
HTTP client tests 14-102 s), so the 1,050 roots would take hours, consistent
with the measure card's > 7,518 s. A per-root memo (an intermediate design,
not committed) took 220 s for the same 67 roots (4.1x), but its resident set
reached 29 GiB in 14 minutes, so it was replaced.

## The change (data structure only)

`crates/qcore-c-gateway/src/condvar_census/run_memo.rs` (new):

* **Callee memo shared by the census's test roots.** An unbudgeted,
  lifecycle-free callee run is a function of the callee, its entry `Global`
  (callees start with empty locals), the stack's length and the stack's
  members among the callee's relevant direct-call closure (the depth and
  recursion refusals are the only stack reads), and the root's published
  names (the destroy release test). A callee never runs as the root (the root
  is on the stack), so root-only steps never run inside one. Its only outside
  effects are `release` calls, unioned idempotently and order-free into the
  current root's readings: each stored run keeps its release calls (nested
  runs included) and a hit replays them through the same `C5::release`. Stored
  results are dropped whole past 500,000 exit states (memory bound only).
* **Distinct expression states.** In an unbudgeted, lifecycle-free run an
  expression's states after each call are carried once each; every consumer
  reads them as a set.
* Budgeted runs (spawned entries, lifecycle clause checks) and runs with
  lifecycle roles are untouched, since a skipped repeat would move where a
  budget runs out or omit a lifecycle-call reading.

No census output changes by construction, so no Lean change:
`QCore.SyncRunFacts` models the fact bridge, not the path reader, and what the
census computes is unchanged.

Hook points in shared files: `condvar_census.rs` (module declaration and
re-export; `C5.memo` field and its four constructors; `release` records;
`run_function` wraps the old body, renamed `run_function_read`; one line in
`expression` for distinct states; the root loop creates the memo and moves it
through each root's reader), `crates/qcore-audit/src/sync_prepass.rs` (the
probe's `run_detailed`, phase times and heartbeat), `route_progress.rs`
(`note`).

**Heartbeat** (AUDIT-SLOT-STALL-STOPS-CPU-BOUND-PREPASS): with route progress
on (`QCORE_AUDIT_PROGRESS`), the pre-pass prints `sync pre-pass: begin`, the
loop-owner census time, `running, Ns` every 60 s and `end`; an audit slot's
stall deadline counts those writes. With progress off nothing changes. It was
not exercised in a route run before the stop.

## Identity evidence

| test | what it compares | result |
|---|---|---|
| `qcore-audit` lib `sync_prepass::tests::the_callee_memo_leaves_every_site_decision_and_fact_unchanged` | `run_detailed` over an on-disk fixture (library + `tests/runtime/in_tail.c` with three test roots), memo on vs off: every 10q site string, every 10p site string, `RunSyncFacts`; pins the facts: discharged (`test_ok` wait, init, destroy after the C5 join, read; `publish` signal), refused (`test_bare`), mixed (`test_mixed`: one discharged and one refused wait, not admitted); asserts the memo was hit | pass (test9) |
| `quirin-source-analysis` `tests/condvar_join_census.rs::the_callee_memo_leaves_the_census_unchanged` | full census `{:#?}` memo on vs off over NC2, r2, an early-release root and two roots entering `finish` from one state (a cross-root release replay); asserts the memo was hit and both roots record `finish`'s release | pass (test6, 16 of 16 in the file) |

Not shown: base vs tip site decisions and facts on the Fluent Bit database
(or any cut of it). The tip and base `git archive` binaries are built
(`private/side-tip`, `private/side-base`, `private/probe/bin/quirin-audit-base`),
but the runs never started.

## Measurements: done and not done

| measurement | status |
|---|---|
| profile of the base pre-pass, full database | done (above) |
| base pre-pass alone, full database | started, stopped by me after 16 min to free audit slots a draining rust-suite waited on; no figure beyond the measure card's > 7,518 s |
| tip pre-pass alone, full database | **not measured** (queued behind another card's audit and a provider rust-suite for over an hour; withdrawn at the stop) |
| full opt-in current run at the tip | **not measured** |
| base vs tip report artifacts | **not compared** |
| pinned routes (`measure --declared`) | not run (cannot run on this host) |

Prediction against measured: the profile matched the prediction's
attribution; none of its timing predictions were measured.

## Gate

Not run in full (stopped by instruction; the tip's full gate runs on the
batch tip). Run: targeted tests above (exit 0), `cargo test -p qcore-c-gateway
--lib condvar` 4 passed (test8), Windows-target Clippy
`--workspace --all-targets --target x86_64-pc-windows-msvc -- -D warnings`
exit 101 at `56e4b124c` (one `type_complexity`), fixed in `59904f5d8`, then
exit 0 (`private/probe/winclippy2.log`). `gen_rule_docs.py` and
`gen_lean_roots.py` write nothing. Logs: `private/probe/*.log`, receipts
`private/probe/*.json`.

## Follow-ons

* Measure the tip pre-pass on the full database (time and peak RSS; the
  stored-state bound may need tuning) and compare its site decisions and facts
  with base, on the largest cut base finishes if base cannot finish.
* Then one full opt-in current run at the tip, every report artifact compared
  with a base run.
* The loop-owner and condvar censuses each call
  `thread_entry_census::read_program` with identical arguments; sharing the
  reading saves seconds, not hours (not done).

## Increment paragraph

**SYNC-PREPASS-WALL-TIME** (user decision 2026-12-04, "launch the sync
pre-pass and dispatch-window cards"; [report](../../reports/sync-prepass-wall-time/README.md); stopped early by integrator
instruction). gdb samples of the 10p/10q pre-pass on Fluent Bit 1a9b0d532
put every sample after the first 22 s in `condvar_join_census`'s C5 path
reader running the ~1,050 `tests/internal` test roots with no step budget.
The reader now memoises unbudgeted, lifecycle-free callee runs across test
roots, keyed by callee, entry state, stack length and reachable stack members
and published names, replaying each run's releases, and carries an
expression's states once each; budgeted and lifecycle runs are unchanged. Two
identity tests show the census and `RunSyncFacts` byte-equal with and without
the memo on fixtures with discharged, refused and mixed pairs and a cross-root
release replay; base-versus-tip identity on the Fluent Bit database and the
tip's pre-pass and full-route times were not measured before the stop. With
route progress on, the pre-pass prints a 60 s heartbeat. No rule, contract,
verdict or Lean change.
