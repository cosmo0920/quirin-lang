# FQ-07: AUDIT-DISPATCH-WINDOW-SERIALISES-HEAVY-UNITS (tip device runs)

Base `56f0bf31b`. Card FQ-07 of the rolling follow-up queue (Batch C, triaged
by FT-4: effort S, tooling). The follow-up's remaining discharge was a
measurement: run the timing device base vs tip at 16 and 8 jobs, compare
every report artifact and the console byte for byte, record the tip unit
phase and peak RSS, then retire. No code, contract, rule or Lean change.

**Outcome: partly discharged, amended.** Measured: base vs tip at 16 jobs
(unit phase, peak RSS, spools), the tip at 8 jobs, tip identity across 8 and
16 jobs. Not measured: a base-vs-tip byte comparison over **one** tree (the
first 16-job pair used separate side trees, whose separately built checker
packages enter digests; with those digests removed the pair is equal) and
the base rule's 8-job phase. Both runs were queued (`window-j16t`,
`window-j8`) and stopped unstarted: on this base a window-rule run takes
about two hours, and the shared `audit` slot queue stood at ten waiting
jobs. The follow-up is amended to name only those two runs.

## Increment paragraph

**FQ-07 (AUDIT-DISPATCH-WINDOW-SERIALISES-HEAVY-UNITS)**
([report](../../reports/fq-07-audit-dispatch-window-serialises-heavy-u/README.md)).
The dispatch-window budget of `857b7895b` is now measured on the timing device
(opt-in `current` without the two sync-declaring modules, Fluent Bit 1a9b0d53,
base `56f0bf31b`, the pre-change window rule rebuilt in a side tree): at 16
jobs the unit phase falls from 7,142.2 s to 3,082.5 s (mean busy workers 3.02
to 6.73), wall 7,421 s to 3,313 s, and the tip takes 3,358.3 s at 8 jobs;
`rdkafka_admin.c` (about 2,830 s) now bounds the phase. Peak RSS rises from
8,240 MiB to 12,013 MiB at 16 jobs (9,225 MiB at 8); parked spools stay under
130 MiB. The tip's report artifacts are byte-identical across 8 and 16 jobs
apart from the job-count record and host readings, and base vs tip are equal
once the separately built checker packages' digests are removed. A one-tree
base/tip byte comparison and the base rule's 8-job phase stay open (about two
hours per window-rule run and a ten-deep audit slot queue). Measurement only:
no verdict, rule, contract or Lean change.

## Check before you build

At `56f0bf31b` the follow-up is still open with the text the FT-4 triage
quotes (`docs/reviews/r0_3/acceptance_matrix.json`, `named_followups`). The
shipped rule is unchanged since `857b7895b`:
`crates/qcore-audit/src/parallel/dispatch_window.rs` `Admission::may_start`
admits a task inside `[frontier, frontier + jobs)` always and a task beyond
it while fewer than `2 * jobs` are started but unconsumed. The one later
change to `parallel.rs`, `a3b06d3ef` (RSS reduction), added a `/proc/meminfo`
reading to the memory admission and an allocator reclaim; it does not touch
admission order.

## Method

* **Two release binaries from one archive of `56f0bf31b`**
  (`private/fq07/side-tip`, `private/fq07/side-window`). The window side tree
  differs only in `may_start`, which returns `index < frontier + jobs` (the
  rule before `857b7895b`): [`artifacts/window-side-tree.patch`](artifacts/window-side-tree.patch).
  Main has moved since `f1ddac93f`, so this isolates the admission rule on
  the current tree; `git archive` of `f1ddac93f` would measure every change
  since as well. Built with `scripts/build-side.sh` in a `build` slot (both
  exit 0; the window tree warns that `BEYOND_WINDOW_BUDGET_PER_JOB` is
  unused).
* **The device:** AUDIT-WALL-TIME-MEASURE's opt-in `current --monkey-linked`
  run with `NO_SYNC=1`, its verdicts not the route's and not reported; the
  shared 1a9b0d53 prepared inputs (read only); `QCORE_AUDIT_PROGRESS=1`;
  `timed.py` for wall, CPU and `wait4` peak RSS; the spool sampler beside it.
  The scripts are those of
  [the earlier report](../audit-dispatch-window-serialises-heavy-units/scripts/)
  with paths for this worktree; the changed and new ones are in
  [`scripts/`](scripts/): `run.sh` (a binary override, below), `series.sh`,
  `summarise.py` (phase, RSS, spool and SHA-256 summary), `compare.py`
  (byte comparison) and `digest_blind.py` (the comparison with tree-derived
  digests removed, below). Each run takes its own `audit` gate slot, one at a time.
* **Each side tree's checker packages hash differently.** The first 16-job
  pair ran each binary over its own side tree. `providers/package.py
  checkers` builds the checker binaries in each tree, and they differ
  (`quirin-cmetrics-check`: SHA-256 `0d7339f7…` in side-tip, `160f52e9…`
  in side-window, first differing at byte 41), so the reports differ in 345
  provider `package_digest` values, the external-checker digests, the
  `resource-contracts` bundle digests, and the reading-site evidence ids
  and environment digests (and, through id order, the evidence order). So the remaining runs, `window-j16t` and
  `window-j8`, were set to run the window binary over **side-tip's** contracts, profiles,
  load path and checker packages (`run.sh` maps those names to
  `BIN=side-window/target/release/quirin-audit`, `SIDE=side-tip`), and only
  the binary differs from the tip runs. Neither ran (stopped in the slot
  queue; below).
* **Comparison** (`compare.py`): every `resource-diagnostics*.json`,
  `monkey-source.json` and `run.stdout`, with the run directory replaced by
  `RUN` and the side tree by `SIDE`. Two fields are host observations, not
  analysis products, and differ between any two runs: the invocation
  sidecar's `memory_admission.phases[*].observation.current_bytes` (a
  `/proc/meminfo` reading, since `a3b06d3ef`) and the console's
  `preparation:` line (Clang timings in microseconds). Across job counts the
  sidecar also records the requested jobs, the per-phase
  `requested_maximum`/`admitted` and the `--jobs` argument.

## Results

| run | binary / tree | jobs | wall | unit phase | mean busy | peak RSS (`wait4`) | exit |
|---|---|---:|---:|---:|---:|---:|---:|
| `window-j16` | window / side-window | 16 | 7,421.1 s | **7,142.2 s** | 3.02 | 8,240 MiB | 0 |
| `tip-j16` | tip / side-tip | 16 | 3,313.0 s | **3,082.5 s** | 6.73 | 12,013 MiB | 0 |
| `tip-j8` | tip / side-tip | 8 | 3,589.6 s | **3,358.3 s** | 5.09 | 9,225 MiB | 0 |
| `window-j16t`, `window-j8` | window / side-tip | 16, 8 | not run | | | | |

Slowest units (seconds, start in seconds from launch):

| run | `rdkafka_admin.c` | `rdkafka_mock_handlers.c` | `rdkafka_metadata.c` |
|---|---|---|---|
| `window-j16` | 3,969.1 from 512 | 2,254.2 from 4,481 | 1,274.2 from 4,481 |
| `tip-j16` | 2,832.4 from 221 | 2,621.0 from 221 | 1,469.7 from 221 |
| `tip-j8` | 2,845.5 from 222 | 2,600.5 from 222 | 1,244.5 from 966 |

With the window rule `rdkafka_mock_handlers.c` and `rdkafka_metadata.c`
started the moment `rdkafka_admin.c` finished (4,481 s), the serialisation
the follow-up describes; with the budget all three start within the first
second of the unit phase, and the phase ends about 250 s (16 jobs) or
510 s (8 jobs) after the slowest unit. The phase is now bounded by `rdkafka_admin.c` alone.

**Retained products.** Parked spools (`spools.json`, sampled every 5 s; a
lower bound on the in-memory unparked form): `window-j16` 186 spools,
131,284,096 bytes, largest 10,008,629; `tip-j16` 183 spools, 121,610,035
bytes, largest 10,008,368; `tip-j8` 130,941,428 bytes. Under 130 MiB in all,
against peak RSS of 8 to 12 GiB: the RSS rise at 16 jobs (+3,773 MiB, +46 %)
is the heavy units' working sets running at once, not retained products.
The earlier prediction (`PREDICTION.md`, written for the lane design) put
the tip peak within +30 % of base; at 16 jobs it is +46 %. The host has
121 GiB; the runs' slot budget was 7 GiB, below both rules' peaks.

**Per-unit cost moved since `f1ddac93f`.** The earlier base run measured
`rdkafka_admin.c` at 937.5 s and `rdkafka_mock_handlers.c` at 899.2 s with
the same window rule; on `56f0bf31b` they take 2,830 to 3,970 s and 2,250
to 2,620 s. The window rule's phase (7,142 s against 2,274 s then) grew with
them. That per-unit cost is W44-AUDIT-CRITICAL-UNIT's subject, amended
below; this card does not attribute it to a commit. Timings on this shared
host vary between runs (other audits held the second audit slot during
some of these runs; `run.json` records the load average before and after).

### Byte identity

| comparison | identical (normalised) | host observations only | other differences |
|---|---|---|---|
| `window-j16` vs `tip-j16` (separate trees) | 3 of 8 | invocation sidecar, console | `components`, `contracts`, main report: side-tree digests (above) |
| `tip-j16` vs `tip-j8` (one tree) | 6 of 8 | console | invocation sidecar: jobs requested/effective, `--jobs`, per-phase `requested_maximum`/`admitted` (and `/proc/meminfo` readings) |

Reading: across job counts on one tree every analysis artifact is identical
(only the requested-jobs record and host readings move), and the tip's 8-
and 16-job admission orders differ (`rdkafka_metadata.c` starts at 966 s at
8 jobs, 221 s at 16), so the published bytes do not depend on admission
timing on the tip. Base vs tip over separate trees, the differing leaves are
digests or follow from digest order: `package_digest`, package and
external-checker `digest`, `resource-contracts` bundle digests, evidence
`id` and `environment_sha256`, environment keys, and `start`/`end` and
predicate sets at indices where the evidence order (sorted by id) changed.
`digest_blind.py` drops exactly those digests, replaces the
digest-keyed environment map by its sorted values and sorts each
`reading_site_evidence` list; then `resource-diagnostics.json`,
`.components.json` and `.contracts.json` are **equal** for `window-j16` vs
`tip-j16` (and for `tip-j16` vs `tip-j8`), exit 0
([`artifacts/digest-blind.txt`](artifacts/digest-blind.txt)). So the
analysis content is identical across the two admission rules; what is not
yet shown is raw byte identity over one tree, which the open run settles.

Against the earlier report's `artifacts/base-j16-digests.txt` (base
`f1ddac93f`): `monkey-source.json`, `resource-diagnostics.chunk-contracts.json`
and `resource-diagnostics.source-effects.json` match (`3827725f…`, the same
385-byte document); the main report, components, contracts, invocation
sidecar and console differ, as they must: those digests are of a different
base (every contract, provider and analysis change since `f1ddac93f`) and
of a run directory under another worktree, written into the artifacts. The
like-for-like comparison is the one above, on one base.

Summaries: [`artifacts/summary.json`](artifacts/summary.json),
[`artifacts/compare-j16-separate-trees.json`](artifacts/compare-j16-separate-trees.json),
[`artifacts/compare-tip-j16-j8.json`](artifacts/compare-tip-j16-j8.json),
[`artifacts/digests.txt`](artifacts/digests.txt) (raw SHA-256 of every
compared file per run). Raw runs stay in `private/fq07/run-*`.

## What changed

* `docs/reports/fq-07-audit-dispatch-window-serialises-heavy-u/`: this
  report, `integration-amendments.json`, `scripts/` and `artifacts/`.
  `sampled.sh` and `run.sh` take the binary override; `series.sh` ran
  `window-j16` and `tip-j16` and started `tip-j8` (it was stopped after that
  run began, to reorder); `series3.sh` queued `window-j16t` then `window-j8`
  (stopped unstarted). `opt-in-current.sh`, `timed.py`,
  `drop_sync_modules.py`, `spool_sampler.py`, `unit_times.py` and
  `build-side.sh` are the earlier report's, unchanged.
* `docs/reports/INDEX.md`, `docs/reports/README.md`: regenerated.
* Nothing under `crates/`, `compiler/`, `providers/`, `proof/` or
  `contract/`. No verdict, lock, vector or pinned expectation moves.

## Findings

* The report's invocation sidecar is not reproducible across runs by
  construction: since `a3b06d3ef` it records `/proc/meminfo` readings at
  each phase's admission, and `admitted` itself depends on host memory. The
  identity claims here exclude those readings by name; a byte-identity check
  of the sidecar must too.
* Checker package digests, the resource-contract bundle digest and the
  reading-site evidence ids depend on the tree the run uses (each tree's
  checker binaries are built separately and differ), so two runs over
  different checkouts of one revision are not byte-comparable. Not a defect
  (they identify what was loaded); recorded for later comparisons. Whether
  the checker build is reproducible across checkout paths was not
  investigated.

## What stays open

AUDIT-DISPATCH-WINDOW-SERIALISES-HEAVY-UNITS, amended to: run `window-j16t`
(the window binary over side-tip, 16 jobs) and compare it with `tip-j16`
byte for byte under `compare.py`'s normalisation; run `window-j8` likewise
against `tip-j8` and record the base rule's 8-job phase; then retire. Reason
not done: about two hours per window-rule run on this base plus a ten-deep
`audit` slot queue on the shared host. The raw tip runs stay in
`private/fq07/` of this worktree for that comparison while it exists.

W44-AUDIT-CRITICAL-UNIT, amended with the measured per-unit cost on
`56f0bf31b` (it now bounds the phase).

## Files likely to conflict

`docs/reports/INDEX.md` and `docs/reports/README.md` (generated).

## Gate

| step | command | exit | figures | log |
|---|---|---:|---|---|
| scoped gate | `sh private/toolchain/env.sh python3 scripts/gate_scope.py --base 56f0bf31b --out private/gate` (on `69621efba`) | 0 | 3 steps: submodules, `cargo fmt --check`, Python 922 tests, 0 skipped; no crates, no Lean, no provider gate | `private/gate/gate.json` |
| Lean audits | `python3 scripts/gate_slot.py lean -- python3 scripts/check_lean_audits.py` | 0 | 652 audits passed | `private/lean-audits.log` |
| Python rerun (report committed, `31012a0e5`) | `python3 scripts/gate_slot.py short -- python3 -m unittest discover -s scripts/tests` | 0 | 922 tests OK | `private/python-rerun.log` |
| amendments | `python3 scripts/apply_amendments.py <file> --check` | 0 | 2 amends | |
| report hygiene | `python3 scripts/check_report_hygiene.py` | 0 | | |
| side-tree builds | `scripts/build-side.sh` in a `build` slot, both trees | 0, 0 | | `private/fq07/build-*.log` |
| device runs | `window-j16`, `tip-j16`, `tip-j8` | 0, 0, 0 | table above | `private/fq07/run-*/` |

No Rust change, so no Windows-target Clippy; no fixture, so no LLP64 scan.
