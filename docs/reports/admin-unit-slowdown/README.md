# ADMIN-UNIT-SLOWDOWN: why `rdkafka_admin.c` costs more than it did on 4 December

Base `112753f1b`; prediction `2b46256a6`; change `e00db1847`. Follow-up:
W44-AUDIT-CRITICAL-UNIT, only its open question (the per-unit cost "roughly
tripled since, not attributed to a commit").

**Answer.** The slowdown is real and is not contention or contract growth. On
a quiet host the unit takes 693 s at `f1ddac93f` and 1,642 s at the base
(2.37x, means of two). Two causes remain in force at the base: `1ab0e79cc`
(FQ-41) gives the unit `Pending` rows, so the whole unit is analysed twice;
and inference routes added on 9-10 December, the largest `237e2e2a4`, raise
the CFG builds of one pass from 2,144 to about 3,400. A third, larger rise in
the cost of each build was removed by `c511bbc12` on 21 December. This card
removes one piece of repeated work and brings the unit to 1,287 s (-22 %),
with its reports byte-identical. The rest is not removed here.

## Increment paragraph

**ADMIN-UNIT-SLOWDOWN** (base `112753f1b`, W44-AUDIT-CRITICAL-UNIT's open question; [report](../../reports/admin-unit-slowdown/README.md)). `rdkafka_admin.c` costs 693 s at `f1ddac93f` and 1,642 s at the base on a quiet host (one-unit timing device), so the rise is neither contention nor contract growth (the base binary under the old contracts: 1,591 s). Two causes stand: `1ab0e79cc` (FQ-41) gives the unit `Pending` rows, so the review-standing check analyses it a second time; and inference routes of 9-10 December, the largest `237e2e2a4`, raise the CFG builds of a pass from 2,144 to about 3,400. A dearer CFG build, which would have made the unit about 5,800 s by 18 December, was removed by `c511bbc12`. The card keeps each callback member's run closure (`RunMemberFacts::closure`, 31.6 % of the base's stack samples, recomputed at every retaining call of every build) and reads the hand-off names once per build: the unit falls to 1,287 s, `rdkafka_mock_handlers.c` from 829 s to 724 s and `rdkafka_metadata.c` from 1,250 s to 1,135 s, with their report artifacts byte-identical apart from run names, host memory readings and timing lines. In a full run at 3 workers the unit still takes 2,203 s beside other units (1,270-1,291 s alone), so heavy units slow each other in process. No verdict, rule, contract or Lean change.

## Probe

`scripts/probe.sh` runs the opt-in `current --monkey-linked` route with a
one-file `--selection` over the full compile database, `NO_SYNC=1` (the
timing device without the two sync-declaring modules, because at `f1ddac93f`
that pre-pass takes hours), and reads the unit's own time from its progress
line. The unit runs on one thread. `--jobs 3` only shortens the member
pre-pass: `gate_slot.py` refuses more workers under its 7 GiB budget. The
Monkey units of `--monkey-linked` run too, beside or after the unit.
Each side tree is a `git archive` of its revision with its own contracts and
checker packages. Load is the 1/5/15-minute average before -> after the run.

| Run | Binary | Contracts | `rdkafka_admin.c` | Load |
|---|---|---|---:|---|
| old1 | `f1ddac93f` | `f1ddac93f` | 694.6 s | 1.94 1.35 2.09 -> 1.36 1.34 1.68 |
| old2t | `f1ddac93f` + timers | `f1ddac93f` | 692.1 s | 1.23 1.13 1.23 -> 1.40 1.23 1.35 |
| base1 | base | base | 1,624.7 s | 0.25 2.86 8.46 -> 1.94 1.35 2.09 |
| base2t | base + timers | base | 1,659.6 s | 1.65 1.19 1.38 -> 1.33 1.15 1.24 |
| xnew-oldc | base + timers | `f1ddac93f` | 1,590.6 s | 8.58 4.29 2.73 -> 1.65 1.19 1.38 |
| xold-newc | `f1ddac93f` | base | refused | |
| tip1 | change | base | 1,290.6 s | 0.49 1.21 1.80 -> 1.46 1.14 1.31 |
| tip2 | change | base | 1,283.8 s | 1.48 1.78 2.06 -> 1.26 1.13 2.09 |
| base-sync | base | base, sync modules kept | 1,753.8 s | 1.59 1.31 2.65 -> 2.85 3.01 2.66 |
| tip-sync | change | base, sync modules kept | 1,270.0 s | 1.21 1.76 1.80 -> 1.59 1.31 2.65 |

The earlier 16-job figures are higher at both ends: 937.5 s at `f1ddac93f`
(1.35x) and 2,389.3 s at `8632e6a7f` (1.45x the base's). The sync modules do
not explain that (last two rows). Units running beside it do, see
[the full run](#full-audit).

**Contracts.** The base binary under the `f1ddac93f` contracts takes
1,590.6 s, 3 % below its time under its own. So contract growth explains
almost none of the rise in this binary. The other direction cannot be
measured: the old loader refuses the new load-path manifest (`QI014`,
unknown field `includes`).

## Attribution

`scripts/timers.py` adds function-level timers to a side tree (never to this
card's tree); `scripts/bisect.sh` builds a revision with them and stops the
run where a second pass over the unit begins. The counts are deterministic.
Times are of one pass.

| Revision | One pass | CFG builds | s/build | Second pass | Load |
|---|---:|---:|---:|---|---|
| `f1ddac93f` | 691.0 s | 2,144 | 0.30 | no | 1.23 -> 1.40 |
| `0e25cab58` | 717.6 s | 2,169 | 0.31 | no | 3.89 -> 1.48 |
| `7d7f585b2` | 719.4 s | 2,159 | 0.31 | no | 1.20 -> 1.55 |
| **`237e2e2a4`** | 1,073.4 s | 2,773 | 0.36 | no | 1.16 -> 1.47 |
| `97017c1ba` | 1,030.8 s | 2,773 | 0.35 | no | 1.38 -> 1.69 |
| `729ae45b1` | 1,344.8 s | 2,773 | 0.46 | no | 1.22 -> 1.79 |
| **`6ac9abc02`** (r134) | 1,723.2 s | 3,314 | 0.50 | no | 5.24 -> 1.78 |
| `4cf544a12` (r135) | 1,977.2 s | 3,403 | 0.56 | no | 22.41 -> 2.95 |
| `56f0bf31b` | 1,814.3 s | 3,403 | 0.51 | no | 21.10 -> 1.88 |
| `24d4db098` | 1,865.5 s | 3,403 | 0.53 | no | 2.43 -> 2.12 |
| **`1ab0e79cc`** (FQ-41) | 1,870.6 s | 3,403 | 0.53 | **yes** | 2.52 -> 1.00 |
| `448d9daaf` | 1,878.6 s | 3,403 | 0.53 | yes | 2.48 -> 1.00 |
| `495031a91` | 2,879.3 s | 3,403 | 0.81 | yes | 2.26 -> 1.31 |
| `ed00ff20a` | 2,907.4 s | 3,403 | 0.82 | yes | 2.37 -> 1.03 |
| **`c511bbc12`** | 829.6 s | 3,403 | 0.24 | yes | 2.15 -> 1.02 |
| base | 811.7 s, 847.1 s | 3,403, 3,355 | 0.23, 0.24 | yes | 1.65 -> 1.33 |

1. **`237e2e2a4`** against its parent `7d7f585b2`: +354 s a pass, +614
   builds. `derive_custody_summaries` infers a name a second time under the
   `effective-type` premise when the first inference publishes nothing, which
   is the usual outcome for this unit's large parsers.
2. **`97017c1ba`..`729ae45b1`** (`b109a071f`, `d12a41d2e`): +314 s, same
   builds, dearer builds. Not split between the two.
3. **`6ac9abc02`**, the r134 merge (rules 114-117): +378 s, +541 builds. Not
   split between its rules; three of them add a summary route that is asked
   before or after the ordinary ones (`4fde0445b`, `5d1013d5c`, `0c389e282`).
4. **`1ab0e79cc`** against its parent `24d4db098`: the second pass. FQ-41
   makes a named undecided retention `Pending`, and `legacy_review_standing`
   re-analyses a unit with a `Pending` row under the accepted reviews. The
   unit has five such rows (`rd_kafka_AdminOptions_set_*`, which call
   `rd_kafka_confval_set_type`).
5. **`448d9daaf`..`495031a91`** (16-18 December): +1,001 s, same builds. Not
   split further, because item 6 removed it.
6. **`c511bbc12`** against its first parent `ed00ff20a`: 2,907 s to 830 s a
   pass. It caches unit-wide scans and shares consultation snapshots, so it
   also removed items 2 and 5. Between 18 and 21 December the unit would have
   taken about 5,800 s (two passes; computed, not run).

So the 12-13 and 12-21 figures are different mixtures: one dear pass, then two
cheap ones.

## Profile

A parent-launched gdb sampled the thread every second (`scripts/fold.py`,
`rest.py`, `children.py`); no kernel setting was changed. Shares are
proportions, not wall times.

* CFG construction is 96-97 % of a pass by timer (781.4 s of 811.7 s). The
  dataflow analysis is 23.6 s.
* The dearest functions are the response parsers, each built 20 times a pass
  (8-10 at `f1ddac93f`): `rd_kafka_ConsumerGroupDescribeResponse_parse` 149 s,
  `ut_ListConsumerGroups_response_merge` 90 s (17 builds),
  `rd_kafka_DescribeConsumerGroupsResponse_parse` 76 s,
  `rd_kafka_DeleteAclsResponse_parse` 47 s,
  `rd_kafka_DescribeConfigsResponse_parse` 42 s.
* 31.6 % of the base's samples (17.8 % at `f1ddac93f`) are in
  `callback_member_closure::closure_prepared`, under `retaining_call`. It
  recomputed the run's closure of the same few members at every such call of
  every build.
* The rest is spread over statement classifiers, typed-AST walks and
  whole-unit token scans (string comparison
  and allocation are the leaves); no other gateway function dominates.

## The change

`crates/qcore-c-gateway/src` only; no decision is added, removed or reordered.

* `member_run_facts.rs`: `RunMemberFacts::closure` keeps each member's
  answer. It reads only the value's facts and the member and records nothing;
  `with_scoped`, the one method that changes those facts, drops the kept
  answers. The new test compares kept and computed answers and checks that
  drop.
* `legacy_handoff_direct.rs`: `stored_returns` collects the hand-off names
  once and tests tokens against them. The same whole-map read of the
  retaining table is recorded as before.

There is no Lean change, because no rule or decision changes.

| Unit | Base | Change | |
|---|---:|---:|---:|
| `rdkafka_admin.c` (two runs each) | 1,624.7, 1,659.6 s | 1,290.6, 1,283.8 s | -22 % |
| `rdkafka_mock_handlers.c` | 829.1 s | 724.4 s | -13 % |
| `rdkafka_metadata.c` | 1,250.1 s | 1,134.6 s | -9 % |

The last two ran together, once per side, and a build of mine ran during the
base side (load 1.46 -> 2.83 and 2.83 -> 2.18), so treat them as approximate.

**Prediction.** It said 1,050-1,200 s; the unit takes about 1,287 s. The
sampled share overstated the closure's wall time. The second pass, the build
count and the unmoved rows are as predicted.

**Identity.** `scripts/cmp.py` compares every artifact of base1 with tip2, and
of the two-unit runs. The change was built with the base commit embedded,
because reports carry the build's commit. `resource-diagnostics.json` (admin
SHA-256 `84731d60c1f76b57...`, the pair `2ef93f9c20b71273...`), the components,
the source effects, the chunk contracts and the Monkey source are
byte-identical. The contracts report is identical once the run directory's
name is masked. The invocation record differs only in host memory readings,
the console only in its Clang timing line. No verdict row or diagnostic moved.

## Full audit

Run once with the change (`scripts/full.sh`: the whole opt-in route, sync
modules kept, exit 0, 3,872 s wall, load 2.10 4.20 6.28 -> 2.17 1.98 1.87),
at 3 workers, not 16, because the audit slot refuses more under its 7 GiB
budget. So its wall time does not compare with the 45-minute runs. Against the
22 December run at `8632e6a7f`, two gateway commits before this base, all
4,967 function rows have the same verdict (1,185 Safe, 39 Pending, 3,723
Unknown, 20 Unsafe) and the same diagnostics. There is no full run of the base
itself, so byte identity is claimed for the three units only.

**The saving does not carry over in full.** `rdkafka_admin.c` took 2,203.3 s
in this run against 1,270-1,291 s alone, with two other units beside it at any
time (`rdkafka_mock_handlers.c` 1,135.6 s for part of it). The Lean audits and
Windows Clippy of this card ran only during its first two minutes, before unit
analysis. `rdkafka_metadata.c`, which ran beside lighter units, took 583.6 s
against 1,134.6 s beside `rdkafka_mock_handlers.c`. So heavy units slow each
other by up to about two times inside one process. The cause is not measured
(shared memory bandwidth, the allocator or a lock), and no base run at 3
workers exists to compare.


## What stays open

Registered, not done here (the last item is only recorded):

* `UNIT-DERIVATION-REPEATS-CFG-BUILDS`: a function's CFG is built up to 20
  times a pass, mostly from the same inputs. A shared build must replay what a
  build records (lookups, consultations, premises), so it needs its own proof
  of identity.
* `REVIEW-STANDING-SECOND-PASS-WHOLE-UNIT`: the second pass is a soundness
  check and must stay, and it costs half of the unit. It reads only the
  `Pending` rows but derives the whole unit. Options: reuse what the accepted
  review cannot reach, or derive only what the `Pending` rows reach. Either
  must keep the withdrawal and refutation sets, which read the whole scope.

* `HEAVY-UNITS-SLOW-EACH-OTHER-IN-PROCESS`: the full-run effect above.
* Not split further: `b109a071f` against `d12a41d2e`, the rules inside the r134
  merge, and `448d9daaf`..`495031a91`.

The integrator merges this card's W44-AUDIT-CRITICAL-UNIT amendment with
SYNC-PREPASS-WALL-TIME's, which adds the 22 December figures to the same entry.

## Gate

At `e00db1847`. Logs are in this worktree's `private/`.

| Step | Exit | Counts | Log |
|---|---:|---|---|
| `gate_scope.py --base 112753f1b` | 0 | 7 steps | `gate.log`, `gate/gate.json` |
| - Rust suite | 0 | 11,889 passed, 0 failed, 27 ignored | `gate/rust-suite.log` |
| - Python suite | 0 | 938 tests | `gate/python.log` |
| - fmt, Clippy, submodules, two probes | 0 | | `gate/` |
| `check_lean_audits.py` | 0 | 715 audits | `lean.log` |
| Clippy, `x86_64-pc-windows-msvc` | 0 | | `win-clippy.log` |

Seven bisect builds first failed because `tar` kept old file times and cargo
reused stale crates; they were rebuilt with fresh times, and only those runs
are used. Likely conflicts: `docs/reports/INDEX.md` (generated) and the
W44-AUDIT-CRITICAL-UNIT entry.
