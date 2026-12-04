# AUDIT-WALL-TIME-MEASURE: where `prepare --run` spends its time

Base `95fca963b` (r125). Fluent Bit `1a9b0d532ff372562f215e69d83555599bbaa06e`
(the revision main's contracts are pinned to, commit `0259b3bb8`), cloned
read-only from the local checkout. User decision 2026-12-04: "launch the
measurement card with the -j2 change". Commits: probe `1d21b1abe`, prediction
`cbc3ec753`, the change `8f64ad9fe`, measurement scripts `291e05905`,
`736cc8ffc` and `4947dbb5b`, this report.

**Headline.** The audit, not the prepare, is the cost, and at this base one
phase dominates it: the 10p/10q **sync pre-pass** (`sync_prepass::run_for_entries`,
wired into `quirin-audit current` on 2026-12-03 by `894306418`). It runs on one
thread over every compile-database file before any unit is analysed. In the
full opt-in run it ran **2 h 5 min without finishing**, and its `audit` slot's
default 2 h stall deadline stopped the run (exit 124). Both the opt-in
provider selection and the profile's default manifest
(`cycle19-resource-contracts.json`, what the user's `prepare --run` loads)
declare `resource_loop_owner` and `resource_thread_sync`, so the user's own
command pays it too. `--jobs` does not reach it, and `--checkpoint-dir
--resume` does not skip it: it runs before the checkpoint plan. The `-j2`
change is worth seconds.

## Probe (base, before any change)

**The `-j2` sites.** `crates/qcore-audit/src/prepare.rs` runs two
`cmake --build` steps, both with a literal `-j2`: `cmetrics-static`
(`native_build_command`) and the generated-inputs targets
(`generated_inputs_build_command`). Monkey is configured only; `prepare`
builds nothing for it. `--build-jobs N` was accepted only with `--link`
(link build and object reproduction, default 2). The libevent external
subcommand (`crates/quirin-audit-plugin-libevent`, `event_core_static -j2`) is
a different command and outside this card.

**The unit-timing hook.** The `unit-timing` feature's only call sites are in
`pinned_route.rs` and `pinned_route/checkpoints.rs`; `quirin-audit current`
does not reach it. The current route's non-checkpoint path already wraps each
unit in `route_progress::Phase::unit`, which, with `QCORE_AUDIT_PROGRESS=1`,
writes `progress: [Ns] <phase>: done k/n <unit> in X.Xs` to standard error
(nothing else reads the variable; the invocation record does not list it).
That gives per-unit wall times for the shipped binary with no code change, so
this card uses it, with every stderr line stamped by `scripts/timed.py`,
rather than extending the compiled-out feature. The two pre-passes print
begin/end lines but no per-unit lines; the 10p/10q sync pre-pass prints
nothing, so its time is the gap between the member pre-pass's end and the
unit phase's begin, where the route runs nothing else
(`current_route.rs`: `sync_prepass::run_for_entries`, then task assembly).

## Part 1: the `-j2` change

`--build-jobs N` now sets the `-jN` of every `cmake --build` step of `prepare`
and `prepare clang-build` (`cmetrics-static`, the generated inputs and, with
`--link`, the link build and object reproduction), with or without `--link`.
Default: `std::thread::available_parallelism()` (32 here), 2 when it cannot be
read. No cap: the builds are small and a cap would need its own measurement;
the table below shows 8, 16 and 32 differ by noise. `prepare monkey` builds
nothing and refuses the flag. `build-provenance.json`'s
`native_build_command` / `generated_inputs_build_command` carry the `-jN` as
run, and `prepare.json` gains `clang_build.build_jobs`. Module docs, usage
text, `crates/qcore-audit/README.md` and a unit test
(`prepare::tests::build_jobs_reach_every_build_and_default_to_the_host`, in
the crate's existing lib test binary) follow; the misuse list now refuses
`--build-jobs 0`, a non-number and `prepare monkey --build-jobs`.

**Prepare stage times** (seconds; `scripts/prepare.sh`, a `short` slot;
`scripts/prep_stages.py`). The host was shared with other agents' audits and
builds throughout (load average 13-60), so single runs move by 2x; the
interleaved pairs b/t1-3 are the comparison.

| run | binary, `-j` | clone | configure | `cmetrics-static` | generated inputs | Monkey configure | total |
|---|---|---:|---:|---:|---:|---:|---:|
| base (probe, idle host) | base, 2 | 0.8 | 19.1 | 1.1 | 8.6 | 14.5 | 44.8 |
| b1 | base, 2 | 1.4 | 31.0 | 1.4 | 13.3 | 22.5 | 70.3 |
| t1 | tip, 32 | 1.1 | 34.1 | 1.0 | 12.0 | 26.0 | 75.5 |
| b2 | base, 2 | 1.2 | 36.5 | 2.4 | 14.1 | 20.6 | 75.6 |
| t2 | tip, 32 | 1.4 | 31.9 | 0.4 | 6.3 | 14.6 | 55.1 |
| b3 | base, 2 | 1.1 | 22.4 | 1.4 | 8.9 | 13.7 | 47.9 |
| t3 | tip, 32 | 1.1 | 23.3 | 0.4 | 6.4 | 14.7 | 46.3 |
| tip-j8 | tip, 8 | 1.6 | 30.6 | 0.8 | 9.6 | 15.8 | 59.0 |
| tip-j16 | tip, 16 | 1.0 | 29.5 | 0.7 | 11.6 | 26.5 | 70.1 |
| tip-j32 | tip, 32 | 1.2 | 42.6 | 1.3 | 22.5 | 21.3 | 91.4 |

The two builds take a median 14.7 s at `-j2` and 6.8 s at 32 jobs
(interleaved pairs), about 8 s saved; the two configures, which no `-j`
reaches, take 34-57 s of every run. So the change saves about 8 s of a
45-75 s prepare (10-15 %), as predicted, and nothing of the audit.

**Prepared-output identity** (`scripts/compare_all.py`; equal-length output
names, so path-bearing files keep their layout; the clone's `.git` excluded).
Each of the three base/tip pairs compares 18,868 files. Same binary twice
(three base pairs, three tip pairs) differs in 28-31 files, 33 in their union:
CMake's configure log and rule hashes, build logs, libbacktrace's
`config.log`/`config.status`, archives and objects, LuaJIT's `buildvm`, and
the digests of path-bearing records. Base vs tip adds nothing beyond that
union except:

* `cmetrics-audit.json.config`, which names the repository the binary read
  profiles from (`side-base` vs `side-tip`); equal after that path;
* libbacktrace's `elf.o` and `fileline.o` (b3/t3 also `print.o`), whose DWARF
  string names either the build or the source directory; the same objects'
  siblings flip the same way between two runs of one binary (`dwarf.o` in
  b1/b3, `print.o` in t1/t3), so this is the existing nondeterminism, not the
  job count. libbacktrace has no compile-database entry; no audit reads it.

Both compile databases are byte-identical in every pair (after the output
path). The step records, with `-jN`, `argv`, `cwd`, `repository`,
`build_jobs` and path-bearing digests masked, are equal: base vs tip differs
only in `clang_build.build_jobs`, `cwd` and `repository`.

## Part 2: the audit

`scripts/run.sh` runs `scripts/opt-in-current.sh` (FB-LEDGER-LOG-ARGUMENT-ORDER's
opt-in run: `--monkey-linked`, the side tree's user load path and
`opt_in_providers.py`'s selection, SOURCE_DATE_EPOCH fixed) with the tip
binary (`fed933ef…`) over the tip prepare, in an `audit` slot (7 GiB
admission, the run's own `--jobs`), under `timed.py` with
`QCORE_AUDIT_PROGRESS=1`. Base `725d2141…`.

### The full opt-in run (16 jobs): stopped in the sync pre-pass

| Phase (launch-relative) | Wall | Note |
|---|---:|---|
| setup: profile, providers, contract load, database and Monkey selection | 29.5 s | to the member pre-pass's begin |
| member-facts pre-pass, 1,421 units, 16 workers | 269.1 s | 979 read, 2 unread |
| 10p/10q sync pre-pass, 1,421 files, 1 thread | **> 7,518 s** | stopped unfinished |
| unit analysis, composition, reports | not reached | |

Run 2026-12-03T17:37:11Z-19:47:28Z, 2 h 10 min. The slot receipt
(`artifacts/j16-slot.json`) records the stop: no I/O from 17:47:24Z, 7,163.6
CPU seconds in the 2 h window (one core), `stall` breach, SIGTERM, child exit
143. The process had one thread (`ps -o nlwp`) throughout, its resident set
grew from 7.0 to 8.1 GiB (peak tree RSS 8,120,880 KiB, over the 7 GiB
admission budget for 417 samples), and it read nothing (`/proc/PID/io`
unchanged). `perf` and `ptrace` are not permitted on this host, so the
attribution is the code's: after the member pre-pass's end the route runs
`sync_prepass::run_for_entries` (both `loop_owner_census::census` and
`condvar_join_census::census` over every database file, each re-reading the
whole program) and then only builds the task list.

Earlier opt-in runs at `046accf6` took about 50 minutes
(`docs/reports/w45-mk-http-error-fd-leak/README.md`: other cards' runs "of
about 50 minutes each"); they predate `894306418`. Rerunning the full route
three more times was not possible in this card: the host's slot queue held up
to 13 other agents' audit and rust-suite jobs for over two hours, and each
full run would again end at the stall deadline.

### Sync pre-pass scaling

`scripts/sync_scale.py` times the same binary and provider selection over a
copy of the compile database cut to its first N entries (database order) plus
`cJSON.c`'s, with a one-unit selection of that file; the sync pre-pass is
the gap between the member pre-pass's end and the unit phase's begin. A cut
database is another program, so only the gap is read
(`artifacts/sync-scale.json`).

| entries | distinct files | source MiB | sync pre-pass |
|---:|---:|---:|---:|
| 51 | 51 | 3.6 | 0.7 s |
| 101 | 101 | 7.7 | 6.6 s |
| 201 | 196 | 13.8 | 10.1 s |
| 401 | 396 | 17.0 | 12.0 s |
| 700 | 695 | 26.0 | 6.2 s |
| 1,000 | 992 | 31.4 | 7.8 s |
| 1,421 (full run) | 1,391 | | > 7,518 s, unfinished |

So the cost is not a function of file count or bytes: 1,000 entries take
8 s, the full 1,421 more than two hours. The last 421 entries hold Fluent
Bit's own program: `tests/internal` (110), `plugins/` and most of `src/`
(the HTTP server, multiline, stream processor, AWS, OpenTelemetry), which the
censuses' Fluent Bit hop tables (`FLUENT_BIT_HOPS`) and sync tables
(`FLUENT_BIT_PROGRAM_SYNC`) describe. The blow-up is in reading that
program, not in reading many files. Locating the step needs a profiler,
which this host does not allow.

### The rest of the route (no-sync measurement device)

To time everything after the sync pre-pass, `NO_SYNC=1` drops the only two
modules that declare `resource_loop_owner` / `resource_thread_sync`
(`fluent_bit/loop_owner.qv`, `libc/pthread_sync.qv`;
`scripts/drop_sync_modules.py`), so `run_for_entries` returns before reading
anything. This analyses fewer contracts: its verdicts are not the route's
and are not reported; only its timings are read. Same binary, inputs and
provider selection otherwise. 16 jobs, 2026-12-03T22:10Z, host load 2-12
(`artifacts/ns-j16-*.json`):

| Phase | Wall | Share |
|---|---:|---:|
| setup | 18.5 s | 0.8 % |
| member-facts pre-pass (1,421 units, 16 workers) | 197.3 s | 8.4 % |
| sync pre-pass (not run) | 0 | |
| units under the loaded contracts (187 units, 16 workers) | 2,135.3 s | 90.5 % |
| refutation-table phase | not run (0 declarations refuted) | |
| tail: fold, composition, report and sidecar writing | 8.5 s | 0.4 % |
| **total** | **2,359.5 s** (39.3 min) | |

User CPU 7,081 s, system 275 s, peak RSS 11.1 GiB (`wait4`, the audit
process). The 187 units' own wall times sum to 6,045.6 s, so the unit phase
kept on average **2.83 of 16 workers busy**. Clang preparation (the console
`preparation:` line: 186 units, 558 invocations; `-E -P` 6.7 s, syntax 10.6 s,
line markers 6.9 s) is 24.2 s, 0.4 % of unit time, which confirms the brief's
"about 35 s" order.

**Critical path.** The slowest units are librdkafka's
`rdkafka_mock_handlers.c` (862.6 s), `rdkafka_admin.c` (856.4 s),
`rdkafka_metadata.c` (427.0 s), `rdkafka.c` (286.0 s), `rdkafka_request.c`
(264.4 s), `rdkafka_cgrp.c` (247.6 s) and `rdhttp.c` (237.4 s); the first two
are each 36 % of the whole run. They ran **one after the other**:
`rdkafka_admin.c` from 267.1 s to 1,123.5 s, and `rdkafka_mock_handlers.c`
started at 1,123.8 s, 0.3 s after it ended, together 1,719 s of the 2,135 s
unit phase. While `rdkafka_admin.c` ran, the other 15 workers finished what
they could and then idled (86 units done at 696 s, none started until
1,124 s). The cause is `parallel::run_ordered`'s dispatch window (card
`62f10abda`, "Bound audit working sets"): a task may start only within the
next `jobs` unconsumed positions in task order, and `rdkafka_admin.c` held
the frontier, so `rdkafka_mock_handlers.c` (inside librdkafka's group, beyond
the window) could not start. With no window, longest-first dispatch of the
same 187 measured durations finishes the unit phase in 863 s at 8, 16, 24 or
32 jobs (greedy LPT; the bound `max(longest, sum/jobs)`), so the window costs
about 1,270 s, 54 % of the run.

**Job scaling: modelled, not measured.** The planned 8- and 24-job runs did
not run. The full route cannot finish under the slot defaults, and an 8-job
device run waited 70 minutes in the shared slot queue, behind other agents'
provider-workspace suites, before it was withdrawn so the card could close
(its private directory `run-ns-j8` holds only the queue log). From the
measured 16-job run: the sync pre-pass is one thread, so `--jobs` cannot move
it. The unit phase is bounded below by the window-serialised pair (1,719 s)
at every job count where the window holds both of them, and its mean
occupancy was 2.83 workers. So 8 jobs would lose little against 16, and 24
or 32 nothing; only the member pre-pass scales. W44-AUDIT-PARALLEL-UNITS's
measured contention (each unit about 2.35x slower at 16 jobs than alone)
means fewer jobs could even shorten the two critical units. These are
expectations from the measured durations, not measurements.

### Checkpoint reuse

A full-size fill and resume would each have hit the stall deadline (the
pre-passes run before the checkpoint plan), so `scripts/ck_small.sh` measures
the mechanism on sync_scale's 51-entry database with the one-unit selection:
a fresh run, a `--checkpoint-dir` fill, then `--resume` on unchanged inputs,
one after another in one slot (`scripts/compare_runs.py`):

| run | wall | unit | what it did |
|---|---:|---:|---|
| fresh | 26.9 s | 8.9 s | setup 17.0 s, member pre-pass 0.1 s, unit, fold |
| fill | 27.8 s | 8.9 s | the same, sealing one `.qo` |
| resume | 18.7 s | 0.2 s | setup 17.2 s, member pre-pass 0.1 s, sync pre-pass, then `reused (identity equal)` |

The resume reused the unit and repaid setup and both pre-passes. At full
size it would reuse the 2,135 s unit phase and repay at least the 7,800 s of
setup and pre-passes, so `--resume` saves at most about a fifth of the route
today.

**Finding: a checkpointed run's products differ from a fresh run's.**
`resource-diagnostics.json`, `.chunk-contracts.json` and `.source-effects.json`
are byte-identical across fresh, fill and resume, but both checkpointed runs
(fill and resume alike) write **no `.components.json`** (the fresh run writes
504,778 bytes) and their `.contracts.json` lacks
`callback_members.lifetime_protocols` (the fresh run's holds one
`DeclaredAssumption` protocol for `flb_input_set_collector_time`). The
invocation record differs as expected (`argv`, `checkpoints`). Registered as
`CHECKPOINT-COMPOSITION-OMITS-PRODUCTS`.

## Where the wall time goes (ranked)

The full route at this base is the sum of the two runs' phases: the stopped
run's setup, member pre-pass and sync pre-pass, and the device run's unit
phase and tail. That is **at least 9,960 s (2 h 46 min)** at 16 jobs, a lower
bound because the sync pre-pass did not finish.

| Rank | Cost | Measured | Share of ≥ 9,960 s |
|---:|---|---:|---:|
| 1 | 10p/10q sync pre-pass, one thread | > 7,518 s, unfinished | ≥ 75 % |
| 2 | unit analysis, 16 workers | 2,135 s | ≤ 21 % |
| 2a | of which the window-serialised pair `rdkafka_admin.c` → `rdkafka_mock_handlers.c` | 1,719 s | ≤ 17 % |
| 2b | of which the window's idle cost (vs no window) | ≈ 1,270 s | ≤ 13 % |
| 3 | member-facts pre-pass | 197-269 s | 2-3 % |
| 4 | setup (profile, providers, contracts, selection) | 18-30 s | 0.3 % |
| 5 | Clang preparation, inside unit analysis | 24 s | 0.2 % |
| 6 | tail: composition and reports | 8.5 s | 0.1 % |
| - | `prepare` (separate command) | 45-75 s | |

## Speed-up candidates (ranked; none implemented)

Shares are of the ≥ 9,960 s full route unless marked "device" (the
2,359.5 s no-sync run). Risk is to verdict identity; every candidate must
keep every report byte-identical and fail-closed.

1. **Sync pre-pass cost** (new: `SYNC-PREPASS-WALL-TIME`). ≥ 75 %, > 7,518 s
   on one core, unfinished. Code: `crates/qcore-audit/src/sync_prepass.rs`
   (`run_for_entries`), `crates/quirin-source-analysis/src/loop_owner_census.rs`
   and `condvar_join_census.rs` (each reads the whole program again:
   `read_program_premised`, `read_program_lifecycle`). It is superlinear and
   input-dependent: 1,000 database entries (mostly `lib/`) take 8 s, the
   full 1,421 (adding Fluent Bit's `src/`, `plugins/` and `tests/internal`)
   more than 7,518 s. Directions: find the step whose
   cost explodes past the measured knee (a profiler run outside this host's
   ptrace/perf limits), read the program once for both censuses, run them
   concurrently and the per-file reading in parallel, and key a cache by the
   database and contract digests (which would also let `--resume` skip it).
   Risk: medium (its facts gate rules 10p/10q's admission; any change must
   reproduce the facts exactly; Lean `QCore.SyncRunFacts` is about the facts'
   use, not their computation). Size: M to L.
2. **The dispatch window** (new: `AUDIT-DISPATCH-WINDOW-SERIALISES-HEAVY-UNITS`).
   ≈ 1,270 s, 54 % of the device run (13 % of the full route's bound). Code:
   `crates/qcore-audit/src/parallel.rs` `run_ordered` (window of `jobs`
   unconsumed positions) as used by `current_route.rs`. Directions: start the
   few heaviest units at once regardless of the window (they are known before
   dispatch from `source_weight`), or size the window by memory headroom
   rather than by `jobs`; parked products are what the window bounds. Risk to
   verdicts: none by construction (consumption order unchanged; W44's
   byte-identity tests apply); risk to memory: the products completed ahead
   of the frontier are retained. Size: S-M.
3. **The critical units** (`W44-AUDIT-CRITICAL-UNIT`, amended).
   `rdkafka_mock_handlers.c` 862.6 s and `rdkafka_admin.c` 856.4 s at 16 jobs
   (each 36 % of the device run; W44 measured `rdkafka_admin.c` at 84 s on the
   pinned route). Even with candidate 2 the unit phase cannot end before
   863 s (37 % of the device run). Directions as registered: per-function
   concurrency inside a unit, or reducing these units' analysis cost. Risk:
   medium. Size: L.
4. **Member-facts pre-pass** (`MEMBER-PREPASS-WALL-TIME`, amended). 197 s
   quiet / 269 s contended at 16 workers, 8.4 % of the device run. Registered
   direction unchanged. Risk: medium. Size: M.
5. **Checkpoints do not cover the pre-passes** (new:
   `CHECKPOINT-RESUME-REPAYS-PREPASSES`). `run_current_route_with_checkpoints`
   runs the member and sync pre-passes before the checkpoint plan, so a
   `--resume` rerun with unchanged inputs repays setup and both pre-passes
   (measured small below: the resume reused the unit and still paid its
   17.2 s setup and both pre-passes; at full size that is ≥ 7,800 s of the
   route). Code: `current_route.rs` (pre-passes before
   `checkpoint_run::run`), `checkpoint_run.rs`. Direction: checkpoint the
   pre-pass products under the database and contract digests. Risk: medium
   (identity keys must be complete). Size: M.
6. **The `audit` slot stops a working run** (new:
   `AUDIT-SLOT-STALL-STOPS-CPU-BOUND-PREPASS`). The stall rule counts I/O and
   process changes only; the sync pre-pass does neither, so the default 2 h
   stall stopped the run at 2 h 10 min. Code: `scripts/gate_slot.py`
   (stall detection), `route_progress.rs` (no heartbeat inside the pre-pass).
   Direction: a progress file or heartbeat the route writes during long
   single-threaded phases (gate_slot already accepts `--progress-file`), or a
   route-specific stall default. Risk: none to verdicts. Size: S.
7. **audit-memory-performance's three follow-ons** (new:
   `AUDIT-MEMORY-PERFORMANCE-FOLLOW-ONS`; the report's own "Remaining work",
   never registered). Not separable on this host (no `perf`, no `ptrace`),
   only bounded: the route's Clang preparation is 24.2 s (0.4 % of unit
   time), so per-function Clang parsing in the Boolean source importer is
   inside the remaining in-process unit time, as is typed-access model
   reconstruction; buffered Clang stdout and retained final products are
   memory, and the device run peaked at 11.1 GiB at 16 jobs. Size: M each.
8. **Two-phase refutation rerun** (`refuted_contracts::run_two_phases_with_bounds`
   reruns every unit when any declaration is refuted). 0 % here: 0
   declarations refuted, one phase. No entry needed.
9. **Prepare** (this card's change, done): about 8 s of a 45-75 s prepare.
   The two CMake configures (34-57 s) are the rest; `PREPARE-CONFIGURE-CONVERGENCE`
   already covers the configure step.

## How to run it fast today

At this base the run is long because of the sync pre-pass, and no flag skips
it while keeping the route's verdicts: the default manifest and the opt-in
selection both load `fluent_bit/loop_owner.qv` and `libc/pthread_sync.qv`.
Expect more than two hours for that phase alone, on one core, whatever
`--jobs` says. What does help:

1. **Prepare once, then run `current` directly.** `quirin-audit prepare
   --fluent-bit DIR --revision REV --output OUT --clang … --clangxx …`
   (about a minute; `--build-jobs` now defaults to the host's CPUs), then the
   `current` command `prepare --run` would chain (`crates/qcore-audit/README.md`,
   "Preparing the Fluent Bit build", plus `--monkey-linked`; or this card's
   `scripts/opt-in-current.sh`) with `QCORE_CLANG` set. A rerun then skips the
   prepare, which `prepare --run` would redo.
2. **Use `--jobs 8`; more buys nothing today.** The unit phase is bounded by
   the window-serialised pair `rdkafka_admin.c` → `rdkafka_mock_handlers.c`
   (1,719 s at 16 jobs, average 2.8 busy workers); the member pre-pass is
   the only other parallel phase. 16 jobs peaked at 11.1 GiB. (8 jobs is
   modelled from the 16-job unit durations, not measured; see above.)
3. **Under `gate_slot.py`, lift the stall deadline** for an opt-in `current`
   run (`--stall-timeout 8h`, or `QUIRIN_GATE_STALL_TIMEOUT=8h`): the default
   2 h stops it inside the sync pre-pass. Run directly (not in a slot) there
   is no such stop.
4. **`--checkpoint-dir DIR --resume` pays off only for the unit phase**
   (about a fifth of the route); it repays setup and both pre-passes, and
   its `.components.json` and `.contracts.json` differ from a fresh run's
   (above), so do not use it where those products are read.

The order of fixes that would cut the most: the sync pre-pass (candidate 1),
then the dispatch window (candidate 2, which alone would take the device run
from 39 to about 18 minutes), then the two critical units.

## Prediction against measured

[PREDICTION.md](PREDICTION.md) (`cbc3ec753`), item by item:

* **Routes: none moved.** True by construction: `git diff 95fca963b 8f64ad9fe`
  touches only `prepare.rs` and the crate README, so the analyser, contracts,
  profiles and providers are byte-identical; no base-vs-tip audit was run for
  that reason. Pinned routes (`quirin-audit measure --declared`) cannot run
  on this host (their frozen inputs are absent); nothing is claimed for them.
* **Prepare about 15 % faster, configures untouched: as predicted** in share
  (about 8 s of 45-75 s); the builds' absolute times were higher than the
  probe's because the host was loaded.
* **Prepared outputs identical but for the job count: as predicted**, plus
  the side tree's path in `cmetrics-audit.json.config` and the run-to-run
  libbacktrace DWARF flips any two runs show.
* **Audit 40-60 min, unit analysis above 85 %: wrong.** The route takes at
  least 2 h 46 min and the sync pre-pass, which the prediction did not know
  of, is at least 75 %. Without it (device run) unit analysis is 90.5 % of
  39 min, in line with the prediction.
* **Member pre-pass 2-5 %, setup under 2 %, composition under 5 %, Clang
  small: as predicted** (2-3 % / 8.4 % device, 0.3-0.8 %, 0.1-0.4 %, 0.4 % of
  unit time).
* **Slowest unit at least 20 % of the run: as predicted** (36 %); the
  window's serialisation of the two heaviest units was not predicted.
  The 16 → 24 (under 10 %) and 8 → 16 (under 35 %) predictions were not
  measured; the model from the measured durations gives about 0 % for both
  on the unit phase.
* **Resume under 10 % of a fresh run: wrong.** It repays setup and both
  pre-passes (70 % of the fresh run at small size; at least about 78 % at full
  size).
* **Artifacts identical across checkpointed and fresh runs: wrong** (the
  `.components.json` and `lifetime_protocols` finding above).
* **Artifacts identical across job counts: not measured** (no second job
  count ran; W44-AUDIT-PARALLEL-UNITS's byte-identity tests remain the
  evidence for that property). The device run's artifact digests are in
  `artifacts/artifact-digests.json` for a later comparison.

## Gate

Scoped card gate, `python3 scripts/gate_scope.py --base 95fca963b --out
private/gate` at `736cc8ffc` (the last code-bearing commit; later commits
add only this report and scripts under it), [gate.json](gate.json), logs in
`private/gate/`: submodules 0, fmt 0, Clippy (three steps) 0, Rust suite 0
(221 units, 224 summaries, 2,782 passed, 0 failed, 9 ignored; packages
qcore-audit, qcore-compiler, qcorec, quirin-audit-plugin-libcurl,
quirin-audit-plugin-openssl plus eight test targets; 10,462 s, nearly all of
it waiting for the audit queue to drain), both reevaluation examples 0,
Lean none selected, provider gate not selected. **Python 1**: 861 tests, one
failure, `test_report_hygiene.test_real_repository_passes_hygiene_and_index_checks`
(stale `docs/reports/INDEX.md`, this card's: the new report directory was not
yet indexed). Fixed by `python3 scripts/build_docs_index.py` in `b1a23031f`;
the rerun `QUIRIN_CARD_GATE_BASE=95fca963b python3 -m unittest discover -s
scripts/tests` exits 0 (861 tests, OK; `private/aw/logs/python-rerun.log`).
The whole gate was not rerun: its Rust suite would again wait hours for the
shared audit queue, and nothing it covers changed.

Beside it: Windows-target Clippy (`CARGO_TARGET_DIR=private/win-target cargo
clippy --workspace --all-targets --target x86_64-pc-windows-msvc
--keep-going -- -D warnings`, a `build` slot) exit 0, no warning;
`llp64_fixture_scan.py` on the changed tests: no test file changed (empty
list; the scan run on `prepare.rs` itself reports 0 counted, 0 found, exit
0); the Windows QCORE_CLANG simulation does not apply (no gateway test
touched); `check_report_hygiene.py` passes; `apply_amendments.py --check
--profiles-base 95fca963b` exits 0; `gen_rule_docs.py` and `gen_lean_roots.py`
write nothing. Targeted unit tests before the commit: `cargo test -p
qcore-audit --lib prepare::` 6 passed. Pinned routes (`quirin-audit measure
--declared`) cannot run on this host; nothing is claimed for them.

## Files likely to conflict

`crates/qcore-audit/src/prepare.rs` (the parse arm for `--build-jobs`, the two
build argv sites, `prepare.json`'s `clang_build`), `crates/qcore-audit/README.md`
(one paragraph in "Preparing the Fluent Bit build"). No hook point in a shared
analyser file.

## Follow-ons

Registered or amended in `integration-amendments.json`:
`SYNC-PREPASS-WALL-TIME` (new), `AUDIT-DISPATCH-WINDOW-SERIALISES-HEAVY-UNITS`
(new), `CHECKPOINT-RESUME-REPAYS-PREPASSES` (new),
`CHECKPOINT-COMPOSITION-OMITS-PRODUCTS` (new),
`AUDIT-SLOT-STALL-STOPS-CPU-BOUND-PREPASS` (new),
`AUDIT-MEMORY-PERFORMANCE-FOLLOW-ONS` (new; the archived report's three
follow-ons, never registered), `W44-AUDIT-CRITICAL-UNIT` and
`MEMBER-PREPASS-WALL-TIME` (amended with this card's figures). Not
registered: libbacktrace's DWARF path nondeterminism (no audit input), the
libevent plugin's own `-j2` (another command).

**Staleness.** The brief's "about 50 minutes" for an opt-in run predates the
sync pre-pass (`894306418`, 2026-12-03); at this base the run does not
finish under the slot defaults. W44-AUDIT-CRITICAL-UNIT's 84 s for
`rdkafka_admin.c` is the pinned route's; on the opt-in current route it is
856 s, and `rdkafka_mock_handlers.c` is as slow.
