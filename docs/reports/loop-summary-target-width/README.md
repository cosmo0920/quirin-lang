# LOOP-SUMMARY-TARGET-WIDTH: a summarized loop bounded by an `isize` or `usize` parameter

Follow-up `LOOP-SUMMARY-TARGET-WIDTH` (recorded by CONF-14), requirement row
R06. Base `376d81b6d`, implementation commit `d221473c7`.

**Increment.** With a recorded target, `[| #summarize |] for i in 0..n { … }`
accepts an `isize` or `usize` parameter `n`. Its evidence is `AtMost` of that
target's maximum, for recorded widths 32 and 64. With no recorded target it is
still refused at Q098. The argument-passing call and the emitted C loop of
`LOOP-SUMMARY-EMISSION` follow the same width. The follow-up is discharged.

## Before and after

Measured with `quirin check` built from the base and from this card. `helper`
acquires and drops one resource in its loop, and the entry calls it once.

| call | recorded target | base | now |
|---|---|---|---|
| `helper(3)`, `n: usize` | none | Q098 | Q098 |
| `helper(3)`, `n: usize` | 32 or 64 | Q098 | admitted, target listed as an assumption |
| `helper(-5)`, `n: isize` | 32 or 64 | Q098 | admitted, no iteration |
| `helper(2147483648)`, `n: isize` | 32 | Q098 | Q020, "cannot hold" |
| `helper(4294967296)`, `n: usize` | 32 | Q098 | Q020, "cannot hold" |
| the last two calls | 64 | Q098 | Q098, trace above 262144 events |

The Q098 message with no target now says that no recorded target was supplied,
and names `--recorded-target`. Before, it named this follow-up.

## What changed

- `crates/qcore-core/src/source_loop_summary.rs`: `summary_evidence` and
  `summarize_source_loop` take the recorded target and read the maximum from
  `ScalarType::range`. `TargetWidth` is now the refusal for no record.
- `crates/qcore-core/src/bounded_call.rs`: arguments are checked against the
  recorded range. A function that takes `isize` or `usize` keeps its target.
- `crates/qcore-core/src/c_emit.rs`: `emit_c11_for_target` writes the shared
  width assertions once, and `<stddef.h>` for `ptrdiff_t`. A callee brings the
  assertion even when the caller of the emitter gives no target.
- `crates/qcore-verification/src/driver.rs` and `driver/{source_routes,loop_summary,loop_call}.rs`:
  the target reaches the sequential lowering.
- `crates/qcore-frontend/src/whole_program.rs`: `CheckedProgram` records the
  target, and `CompiledModule::target_assumption` publishes it.
- Spec §L10, §L20 and §L21, grammar G02.

**One output moves outside the loop.** The sequential route already admitted an
unused `isize`/`usize` parameter under a recorded target, but it neither listed
the target nor asserted its width. Spec §L14.0 requires both for any program
that names the types. Such a module now lists the assumption, and its emitted C
carries the assertion. Its verdict does not change. A module that names neither
type emits the same bytes with and without a record.

## Evidence, by kind

- **Model** (`QCore.SourceLoopSummary`, `QCore.SourceLoopEmission`; no new audit
  file). `ParameterClass.targetWidth` now carries the signedness and the
  recorded target, and the maximum is `QCore.ScalarTypes`'s.
  - `recorded_target_establishes_its_maximum`, `width_maxima_differ`;
  - `unrecorded_target_parameter_refused` (was `targetWidth_parameter_refused`),
    `unrecorded_target_admits_no_argument`: fail-closed with no record;
  - `target_width_nonzero_net_refused`: at either width, or none;
  - `parameterDecision_atMost_iff`: the table's number is the evidence's;
  - `width_maximum_is_type_maximum`, `emitted_target_count_is_covered`: an
    admitted argument runs the modelled loop without overflow, inside the
    summary checked at the same width.
- **Binding**: `parameter_decision` has 15 rows (was 3), each with its maximum,
  and covers all 13 scalar types. `target_argument_admitted` is new, with 20
  rows.
- **Source route**: 32 and 64 bit maxima, no target, nonzero-net and
  non-identity bodies. One body with two allocations an iteration is admitted
  for a 32-bit `usize` and refused at Q200 for a 64-bit one.
- **Native runs, at the host's 64 bits only**: `usize` at 0, 1 and 1000, `isize`
  at -5, 0, 1 and 1000, under ASan/UBSan, each equal to the reference trace.
- **CT mapping**: none added.

## Boundaries

- Nothing was run at 32 bits. For that width the evidence is the model, the
  vectors, the emitted text, and a host compiler that refuses the program at its
  assertion.
- Neither type's maximum was run natively.
- The theorems are about the model. None relates the emitted C to it.
- A 64-bit `usize` maximum is `u64`'s, so one more allocation anywhere in the
  same function or its caller overflows the total and is refused at Q200, as it
  already was for `u64`. `isize` and 32-bit `usize` leave room.
- A constant `let` is an `i32` and is still not converted to `isize` (Q020).

## Mutations

[`scripts/mutate.py`](scripts/mutate.py) applies 15 mutations to a scratch copy,
one at a time, in four batches. All 15 are caught by a failing test. The
unmutated baseline passes on its own first, and before and after each batch
([`mutations.log`](mutations.log)).

**All of these results are from a rerun.** The first run (2026-12-27, 03:50 to
04:09 JST) used a scratch directory that a sibling card had also unpacked into
and mutated in until 03:49. This card had copied its files over that directory
without clearing it, so the sibling's extra files were still there. That run is
discarded, baselines included. The rerun (06:55 to 07:11 JST) used a fresh
export of commit `bb827ef9c` in this card's own worktree, with a file list equal
to the commit's. Every mutation is caught by the same tests as in the first run.

## Row edit for the integrator (not applied)

R06 `remaining_boundary`: replace "a fixed-width integer parameter is
AtMost(TYPE::MAX), with nonzero-net maxima refused at Q200" with:

> an integer parameter is AtMost(TYPE::MAX), the maximum of isize and usize
> being the recorded target's (LOOP-SUMMARY-TARGET-WIDTH: 32 and 64 bits, Q098
> with no recorded target; native runs at the 64-bit host's width and small
> counts only, so 32 bits and both maxima are model and emitted-text evidence),
> with nonzero-net maxima refused at Q200

and replace "isize/usize parameter bounds (LOOP-SUMMARY-TARGET-WIDTH) and loops
in branch arms (LOOP-SUMMARY-IN-ARM) are refused" with "loops in branch arms
(LOOP-SUMMARY-IN-ARM) are refused". R06 `support.source.note`: replace "A
fixed-width integer parameter is AtMost(TYPE::MAX)" with "An integer parameter
is AtMost(TYPE::MAX), at the recorded target's width for isize and usize". The
status word does not change.

## Files likely to conflict

`crates/qcore-verification/src/driver.rs`, `driver/loop_summary.rs` (one call and
two texts; `lower_exact_iterations` is untouched), `crates/qcore-core/src/{bounded_call,c_emit}.rs`,
`compiler/tests/source_loop_{summary,emission}.rs`, both vector files and their
Lean modules, spec §L10, §L20 and §L21, grammar G02, `docs/reports/INDEX.md`.

`docs/reports/loop-summary-emission/scripts/mutate.py` belongs to its own tip:
the text of its `argument-range` mutation was replaced here.

## Gate

`scripts/gate_scope.py --base 376d81b6d` on `bb827ef9c`. Later commits change
this directory only.

| step | exit | count |
|---|---|---|
| submodules | 0 | 1 |
| fmt | 0 | |
| clippy (host, all targets) | 0 | |
| Lean audits (scoped) | 0 | 2 |
| Python suite | 0 | 939 |
| Rust suite | 0 | 12779 passed, 0 failed, 28 ignored, 870 units |
| two re-evaluation probes | 0 | |
| all Lean audits, run separately | 0 | 744 |
| clippy, `x86_64-pc-windows-msvc`, the four changed crates | 0 | |
| LLP64 scan of the changed tests | 0 | 0 found |
| `gen_decision_vectors.py --check` | 0 | |

The Windows tests were linted and not run. The provider workspace was not
tested: the scoped gate leaves it to the landing gate, although
`qcore-provider-conformance` depends on `qcore-core`.
