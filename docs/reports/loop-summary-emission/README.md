# LOOP-SUMMARY-EMISSION: a parameter-bounded loop is called, emitted and run

Follow-up `LOOP-SUMMARY-EMISSION` (recorded by CONF-14), requirement row R06.
Base `68ec4a45e`, implementation commit `10d5dc9c4`.

**Increment.** On the sequential route, `helper(200);` now reaches a function
whose loop is `[| #summarize |] for i in 0..n { … }`. The argument is checked
against the parameter's type, the emitter writes `helper` once as a C function
with a real loop over its parameter, and native runs at 0, 1, a middle count
and the type's maximum equal the reference trace and stay inside the summary
the check admitted. The follow-up is discharged. No existing verdict, pin,
lock, golden or refusal code moves.

## Before

Measured with `quirin check` built from an export of the base:

| call of a churning `helper` (`n: T`) | base | now |
|---|---|---|
| `helper(3)`, `n: u8` | Q500 "unsupported expression statement" | admitted |
| `helper(-5)`, `n: i32` | Q500 | admitted, no iteration |
| `helper(256)`, `n: u8` | Q500 | Q020, "a `u8` parameter cannot hold" |
| `helper(1)`, `n: usize` | Q098 | Q098 |

## What is admitted

`NAME(ARG, …);` at the top level of a body. `NAME` returns `unit`, takes
fixed-width integers only, calls nothing, and has at least one
parameter-bounded summarized loop. Its other statements are succeeding
acquisitions, drops and summarized loops, naming at most one error.

An argument is an integer literal, which takes the parameter's type, or a
constant `let`, which is an `i32` and passes to an `i32` parameter only. A value
the parameter cannot hold, a constant of another type, and a wrong argument
count are Q020. Nothing wraps, truncates or converts.

The caller is charged the callee's summary, which is the maximum's and not the
argument's. The reference observation is exact. It is capped at 262144 custody
events per caller, and a longer one is refused at Q098. That admits `u16`'s
maximum over one acquisition and one release, and refuses larger counts over a
body with events. An empty body has no events, so it has no such limit.

## The loop at the type's maximum

```c
for (T i = 0; i < n; i++)      /* T is the parameter's own type */
```

The increment runs only after `i < n` held, and `n` is at most `T_MAX`, so the
counter never exceeds `n`. At `n = T_MAX` the loop runs `T_MAX` times and ends.
A negative `n` runs nothing.

The controls are:

- native runs at the maxima of `u8`, `i8` and `u16`, with the full trace compared;
- a native run of 2147483647 iterations of an empty `i32` loop under
  ASan/UBSan, after which the caller continues;
- the same program with `<` replaced by `<=`, which UBSan stops with "signed
  integer overflow";
- a unit test that every fixed-width type gets its own counter type and `<`.

The maxima of `u32`, `i64` and `u64` are **not** run natively. For them the
evidence is the model theorem and the emitted text.

## Evidence, by kind

- **Model** (`QCore.SourceLoopEmission`, `proof/AuditSourceLoopEmission.lean`,
  one new audit). The counter is a number with a maximum, and incrementing past
  it is a separate outcome. This is a model of the loop, not a refinement of
  the emitted C.
  - `emitted_loop_runs_exact_count`, `emitted_loop_never_overflows`,
    `emitted_loop_at_maximum`, `nonpositive_bound_runs_nothing`;
  - `inclusive_loop_overflows_at_maximum`: why the comparison is strict;
  - `argument_admitted_iff`, `argument_above_maximum_refused`,
    `argument_below_minimum_refused`;
  - `emitted_count_is_covered`: an admitted argument's count is covered by the
    admitted summary, through `source_maximum_covers_every_count`;
  - `every_count_preserves_custody`: a body that is the identity on the live
    ledger stays so after any number of iterations, and
    `leaking_body_fails_at_second_iteration`.
- **Binding**: `source_loop_emission.vectors.json` (38 argument rows, 10
  iteration rows) against `bounded_call::{argument_admitted, iterations}`.
- **Source route and native runs**: `compiler/tests/source_loop_emission.rs`
  (14 tests). One of them runs a single emitted binary over seven counts read
  from volatile storage. Another makes the allocator refuse inside the second
  iteration and checks that callee, then caller, release what they hold.
- **CT mapping**: none added.

## What changed

- `crates/qcore-core/src/bounded_call.rs` (new): the checked callee, the checked
  call, its reference trace and its C.
- `crates/qcore-core/src/{cleanup_lowering,cfg,c_emit}.rs`: one operation, one
  terminator and the emission of each callee before its caller. A program
  without such a call emits the same bytes.
- `crates/qcore-verification/src/driver/loop_call.rs` (new): reads the call and
  lowers it into every model the route checks.
- `crates/qcore-verification/src/driver/loop_summary.rs`: records where each
  representative iteration sits, so the emitted form can turn it into a loop.
- `crates/qcore-verification/src/driver.rs`: the hook in `lower_sequence`; the
  emittable-call check skips a callee that `lower_loop_call` already admitted.
  The Q020 message for an unsupported parameter type no longer says the route
  supplies no argument to any parameter. Its code is unchanged.
- `compiler/tests/source_loop_summary.rs`: `a_maximum_count_loop_is_never_emitted`
  is renamed, because the name is no longer true. Its assertions are unchanged.
- Spec §L10 and §L21, grammar G02.

## Kept refusals

Nonzero-net maxima (Q200, also when called with 0 or 1), exact bodies that
acquire more than once (Q099), `isize`/`usize` bounds (Q098), loops in arms
(Q097), and an argument-passing call in an arm, to a function without such a
loop, with an expression or a resource as argument, or forwarding the caller's
own parameter (Q500).

## Boundaries

- A trace identity names an acquisition site, so it repeats across iterations.
  Per-allocation identities stay `LOOP-SUMMARY-ITERATION-IDENTITY`.
- The callee may not share a resource identity with its caller (Q202, reported
  at the function declaration).
- Only the entry's own calls are emitted. An acquiring loop called from an
  intermediate function is refused at Q200.
- A module with neither `qcore_acquire` nor `qcore_check` is still routed to
  `source.scalar-calls.v1`, which does not read `[| #summarize |]`.
- New follow-up `LOOP-SUMMARY-PARAMETER-FORWARDING`: passing on the caller's own
  parameter.

## Mutations

[`scripts/mutate.py`](scripts/mutate.py) applies 18 mutations to a scratch copy,
one at a time, and runs the unit and source suites. All 18 are caught, and the
baseline passes before and after ([`mutations.log`](mutations.log)).

The first run had one survivor. `callee-cleanup` skipped the release of the last
acquisition site, which is never live when an allocation is refused, so that
mutation changed nothing observable. It now skips a resource that is live, and
`callee-cleanup-order` was added for the release order. `callee-that-calls` is
caught by a stack overflow: without its guard a self-calling callee is lowered
forever.

## Row edit for the integrator (not applied)

R06 `remaining_boundary`: replace "maximum-count loops are checked but never
emitted (LOOP-SUMMARY-EMISSION);" with:

> maximum-count loops run when a literal or constant argument reaches the
> parameter (LOOP-SUMMARY-EMISSION: a C loop, native runs at 0, 1, a middle
> count and the u8, i8 and u16 maxima equal to the reference trace and covered
> by the summary; u32, i64 and u64 maxima are model-only, a forwarded parameter
> is refused, and no refinement theorem relates the emitted C to the model);

R06 `support.source.note`: replace "one representative iteration, never emitted"
with "one representative iteration, emitted as a C loop when called with an
argument". R06 `support.source.test_stage`: add "-p qcore-compiler --test
source_loop_emission". `support.mechanized.test_stage`: add
"proof/AuditSourceLoopEmission.lean (QCore.SourceLoopEmission)". The status word
does not change.

## Files likely to conflict

`crates/qcore-verification/src/driver.rs`, `crates/qcore-core/src/{cfg,cleanup_lowering,c_emit}.rs`,
spec §L10 and §L21, grammar G02, and generated `proof/QCore.lean` and
`docs/reports/INDEX.md`.

## Gate

`scripts/gate_scope.py --base 68ec4a45e` on `10d5dc9c4`. Later commits change
this directory and the generated index only.

| step | exit | count |
|---|---|---|
| submodules | 0 | 1 |
| fmt | 0 | |
| clippy (host, all targets) | 0 | |
| Lean audits | 0 | 737 (base 736) |
| Python suite | 0 | 939 |
| Rust suite | 0 | 12523 passed, 0 failed, 27 ignored, 860 units |
| two re-evaluation probes | 0 | |
| clippy, `x86_64-pc-windows-msvc`, the three changed crates | 0 | |
| LLP64 scan of the changed tests | 0 | 0 found |
| `gen_decision_vectors.py --check` | 0 | |

The Windows tests were linted and not run. The provider workspace was not
tested: the scoped gate leaves it to the landing gate, although
`qcore-provider-conformance` depends on `qcore-core`.
