# LOOP-SUMMARY-ITERATION-IDENTITY: an exact loop whose body acquires runs more than once

Follow-up `LOOP-SUMMARY-ITERATION-IDENTITY` (recorded by CONF-14), requirement
row R06. Base `376d81b6d`, implementation commit `198b41ec3`.

**Increment.** On the sequential route,
`[| #summarize |] for i in 0..3 { let y = qcore_acquire(2, true, E); drop y; }`
is admitted, emitted and run. Each iteration acquires its own resource
identity, so the loop is the program that writes the three acquisitions by
hand: same reference observation, same C text. The follow-up is discharged. No
existing verdict, pin, lock or golden moves.

## The scheme

Where the body writes `qcore_acquire(ID, …)`:

```text
iteration 0       acquires ID
iteration k >= 1  acquires ID + k * 2^32      (ID < 2^32, else refused)
```

The number is an ordinary identity. No model has a second kind of identity to
learn: `record_iteration` hands it to the existing `record_acquisition`, which
feeds the cleanup lowering, ownership, typed-error, usage and flow models, and
the reference interpreter and the C emitter read the lowered program. It is
injective over admitted sites and counts and fits `u64`.

A program can still write a literal that a later iteration takes. The scheme
does not prevent that; the duplicate gates refuse it.

## Before and after

The base column is the base's one gate, `count > 1` over a body with an
acquisition, which the base suite pinned at `Q099`.

| program | base | now |
|---|---|---|
| `0..2`, `0..3`, `0..40`, `0..4096` of acquire and drop | Q099 | admitted |
| a body that leaks one of its acquisitions, `0..2` | Q099 | Q099 |
| a body that releases twice, or releases an outer resource, `0..2` | Q099 | Q099 |
| the literal iteration 1 takes, acquired before the loop | Q099 | Q099 |
| the same literal, acquired after the loop | Q099 | Q202, the lowering's duplicate gate |
| one identity at two sites of a repeating body, or in two repeating loops | Q099 | Q099 |
| an `ID` of `2^32` or more, `0..2` | Q099 | Q099 |
| any of these at `0..1` | unchanged | unchanged |

A repeating body that acquires must pass `iteration_is_custody_identity`, the
gate a parameter-bounded body already passes. Without it such a body would
still be refused, by the lowering, at `Q202`.

## Evidence, by kind

- **Source route**: `compiler/tests/source_loop_emission.rs`. The loop equals
  its unrolled twin at 2, 3 and 40 iterations of two overlapping acquisitions
  inside an outer one (observation and C text); 4096 iterations are checked and
  interpreted.
- **Native runs** (same file, ASan and UBSan): the traces at 2, 3 and 40 equal
  the reference; an allocator that refuses in the second iteration releases
  that iteration's identity and then the outer one; an exact loop inside a
  called function runs. The 4096 case is not compiled as C.
- **Model** (`QCore.SourceLoopIteration`, `proof/AuditSourceLoopIteration.lean`,
  one new audit). A model of the scheme and of the checked unrolling, not a
  refinement of the emitted C.
  - `identity_injective`, `identity_fits_u64`, `wide_site_refused`,
    `first_iteration_keeps_literal`, `written_literal_can_collide`;
  - `acquired_identity_refused`: the duplicate gate;
    `literal_identity_fails_at_second_iteration`: why the literal cannot repeat;
  - `unrolled_loop_runs`, `identity_body_admitted_at_every_count`: a body that
    releases what it acquires leaves the live ledger it found, at every count;
  - `leaking_body_never_restores_the_ledger`: a leaking body is not admitted at
    any positive count.
- **Binding**: `source_loop_iteration.vectors.json`, 9 identity rows against
  `iteration_identity` and 36 rows (12 bodies at counts 1, 2 and 3) against the
  compiler's admission of the source program.
- **CT mapping**: none added.

## What changed

- `crates/qcore-core/src/iteration_identity.rs` (new): the scheme. Its unit
  tests include a leak on any single iteration, refused by that iteration's own
  identity, and the ownership and lowering duplicate gates.
- `crates/qcore-verification/src/driver/loop_summary.rs`: `record_iteration`
  takes the iteration's identity; the blanket `Q099` is replaced by the custody
  gate, shared with the parameter-bounded path as `one_iteration_is_identity`.
- `crates/qcore-core/src/bounded_call.rs`: one comment.
- `compiler/tests/source_loop_summary.rs`: the assertion that `0..2` of acquire
  and drop is refused is removed, because that is what this card admits.
- Spec §L10 and §L21, grammar G02.

`cleanup_lowering.rs`, `ownership.rs`, `typed_errors.rs`, `cfg.rs` and
`c_emit.rs` are unchanged.

## Mutations

[`scripts/mutate.py`](scripts/mutate.py) applies 11 mutations to a scratch copy
and runs the three suites. Ten are caught and one survives; the baseline passes
before and after ([`mutations.log`](mutations.log)).

The survivor, `driver-outer-drop`, disables the test that names an outer
resource the body releases. That test was in the parameter-bounded path at the
base. It cannot decide anything on its own: releasing an outer resource changes
the custody signature, so `iteration_is_custody_identity` has already refused
the body. It is kept as it was.

## What stays open

- `LOOP-CALL-TRACE-IDENTITY` (new): a parameter-bounded loop still repeats its
  literal in every iteration and call, so its trace names acquisition sites.
- `LOOP-SUMMARY-LOOP-SCOPE` (new finding, present at the base): two summarized
  loops of one function may not reuse a body binding name, because the scoped
  name `y#0` does not name the loop. `BindingAlreadyExists` refuses it. A
  precision limit; pinned by a test here.

## Row edit for the integrator (not applied)

R06 `remaining_boundary`: replace "An exact body that acquires runs at most once
(LOOP-SUMMARY-ITERATION-IDENTITY);" with:

> An exact body that acquires and releases runs up to 4096 times, iteration k
> acquiring ID + k * 2^32 (LOOP-SUMMARY-ITERATION-IDENTITY: observation and C
> equal to the unrolled twin's, native runs at 2, 3 and 40; the Lean model is not
> a refinement of the emitted C, and a parameter-bounded loop still repeats its
> literal, LOOP-CALL-TRACE-IDENTITY);

R06 `entry_points`: add
`crates/qcore-core/src/iteration_identity.rs::iteration_identity`.
`support.mechanized.test_stage`: add "proof/AuditSourceLoopIteration.lean
(QCore.SourceLoopIteration, decision vectors source_loop_iteration.vectors.json)".
The status word does not change. `docs/reviews/r0_3/acceptance.json` carries the
same boundary sentence and lists the follow-up id.

## Files likely to conflict

`crates/qcore-verification/src/driver/loop_summary.rs`,
`crates/qcore-core/src/lib.rs`, spec §L10 and §L21, grammar G02, and generated
`proof/QCore.lean` and `docs/reports/INDEX.md`.

## Gate

`scripts/gate_scope.py --base 376d81b6d` on `cdcf57de0`: 8 steps passed, exit
0. The later commit changes this file only.

| step | exit | count |
|---|---|---|
| submodules, fmt, clippy (host, all targets) | 0 | |
| Lean audits | 0 | 745 |
| Python suite | 0 | 939 |
| Rust suite | 0 | 12781 passed, 0 failed, 28 ignored, 870 units |
| two re-evaluation probes | 0 | |
| clippy, `x86_64-pc-windows-msvc`, the two changed crates and `qcore-compiler` | 0 | |
| LLP64 scan of the changed tests | 0 | 0 found |
| `gen_decision_vectors.py --check` | 0 | 95 files |

The Windows tests were linted and not run. The provider workspace was not
tested: the scoped gate leaves it to the landing gate, although
`qcore-provider-conformance` depends on `qcore-core`.
