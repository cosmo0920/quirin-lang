# LOOP-CALL-TRACE-IDENTITY: a called loop's trace names allocations

Follow-up `LOOP-CALL-TRACE-IDENTITY` (recorded by
`LOOP-SUMMARY-ITERATION-IDENTITY`), requirement row R06. Base `93f777dc8`,
implementation commit `2cd3beecf`. It also discharges `LOOP-SUMMARY-LOOP-SCOPE`.

**Increment.** A function with a parameter-bounded loop is emitted once and run
by any number of calls. Every allocation it makes now has its own identity in
the run, computed from the run-time counter and the call by the emitted C and by
`BoundedCall::trace` alike. What would wrap or repeat is refused by name.

## The scheme and its bound

The *epoch* of an identity is its upper 32 bits. Where the source writes `ID`:

```text
iteration k of a call that starts at epoch e    ID + (e + k) * 2^32
a statement outside the callee's loops          the same with k = 0
```

- The run's first call starts at epoch 0, so its first iteration keeps the
  literal. Each later call starts after the last epoch the earlier ones used, so
  calls of one function, or of different functions, cannot meet.
- **Bound.** `count` iterations of `ID` need `e + ⌊ID / 2^32⌋ + count <= 2^32`.
  Under it every identity is below `2^64`, and the C's `uint64_t` arithmetic does
  not wrap.
- **At the largest counts.** `u32`'s maximum fits from epoch 0 or 1. No count
  above `2^32` fits, `i64`'s and `u64`'s maxima included. In a program the limit
  of 262144 published events (`Q098`) refuses an acquiring loop long before
  either, so those counts are model and unit-test evidence, not runs.

| refused | code |
|---|---|
| an epoch past the last (reached from source by a callee that writes `2^64 - 1` and is called twice) | Q099 |
| a loop literal of `2^32` or more that runs more than once, as in an exact loop | Q099 |
| two acquisitions of one call with one identity | Q099 |
| a caller literal that is the callee's, or that a call computes, before or after the call | Q202 |

The literal of an iteration that does not run is free, as for an exact loop.
`SourceProgram` and `TypedCfg` each check the caller's identities and the calls'
epochs again, on their own.

## What moves

- **Emitted bytes and traces** of a program that calls a function whose
  parameter-bounded loop acquires: the function takes `uint64_t q_epoch` and
  computes each identity.
- **Emitted bytes** of a program that calls, more than once, a function that
  acquires only outside its loops, when an earlier call used an epoch. Such calls
  repeated the function's literals, so keeping the text would keep the defect.
- **Nothing else.** The C of six programs without an acquiring bounded loop is
  the same file at the base and here: an empty bounded loop called once
  and twice, an acquisition beside an empty loop, an exact loop in the callee, one
  in the caller, and a callee that is not called.
- **Newly refused** programs: the four rows above, except a caller that writes the
  callee's own literal, which was refused before. Under the scheme each would
  repeat an identity or need one that does not exist.
- **Newly admitted** programs: two summarized loops of one function that bind one
  name (`Q103` or `Q099` before). Their identities were always checked apart, and
  still are.
- **No** verdict lock, golden or contract pin moves.

## Evidence, by kind

- **Source route and native runs** (`compiler/tests/source_loop_emission.rs`, ASan
  and UBSan):
  - two calls in one run at (0, 0), (0, 1), (1, 1), (128, 3) and (255, 255) of
    `u8`, and at `i8`'s maximum: the native trace is the reference, and allocation
    `k` is `2 + k * 2^32`, computed in the test on its own;
  - single calls at 0, 1, 128 and 255 of `u8`, and at the `i8` and `u16` maxima;
  - one binary whose counts come from volatile storage, seven calls;
  - two functions that write one literal, one of them with an exact loop, called
    in turn;
  - an allocator that refuses in the second iteration: the cleanup releases that
    iteration's identity;
  - every refusal above, and its admitted neighbour.
- **Model** (`QCore.SourceLoopIteration`). It models the scheme and the emitted
  arithmetic modulo `2^64`. It is not a refinement of the emitted C.
  - `run_identities_unique`, `program_identities_unique`: in an admitted run no
    two allocations share an identity, across iterations, sites, calls and
    functions, the caller's literals included, and each fits `u64`;
  - `admitted_iteration_has_identity`: the bound is enough;
    `u32_maximum_admitted`, `count_above_epochs_refused`: the largest counts;
  - `emitted_loop_publishes_its_identities`: for an argument its type holds, the
    wrapping C expression over the loop's own counter gives exactly those
    identities;
  - `written_computed_identity_refused`, `one_epoch_repeats_across_calls`: the
    refusal, and why a call needs its epoch;
  - `called_loop_restores_the_ledger`, `epoch_shift_composes`: a body that
    releases what it acquires leaves the ledger it found at every run-time count.
- **Binding** (`source_loop_iteration.vectors.json`): 53 new rows. 18 for
  `identity_epochs`, 9 for `call_identity`, and 18 programs of two calls and 8 of
  two loops compared with the compiler's admission.
- **CT mapping**: none added.

## What changed

- `crates/qcore-core/src/iteration_identity.rs`: `identity_epochs`,
  `call_identity` and the two refusals.
- `crates/qcore-core/src/bounded_call.rs`: a call carries its epochs; the trace
  and the emitted function compute identities; the collision gate.
- `cleanup_lowering.rs`, `cfg.rs`: the caller's identities against the computed
  ones, and calls whose epochs overlap (`CallEpochReused`).
- `c_emit.rs`: which callees compute.
- `crates/qcore-verification/src/driver.rs`, `driver/loop_call.rs`,
  `driver/loop_summary.rs`: the next call's epoch, and the loop in a body
  binding's scoped name.
- Spec §L10 and §L21, grammar G02.

## Mutations

[`scripts/mutate.py`](scripts/mutate.py) applies 23 mutations to a scratch copy.
All 23 are caught, and the baseline passes before and after ([`mutations.log`](mutations.log)).

## What stays open

Nothing of this follow-up. `LOOP-SUMMARY-IN-ARM` and
`LOOP-SUMMARY-PARAMETER-FORWARDING` stay as registered. A call through an
intermediate function would need its epoch passed on; the second already asks for
the composed trace.

## Row edit for the integrator (not applied)

R06 `remaining_boundary`: replace "the Lean model is not a refinement of the
emitted C, and a parameter-bounded loop still repeats its literal,
LOOP-CALL-TRACE-IDENTITY)" with:

> the Lean model is not a refinement of the emitted C); a parameter-bounded loop's
> iteration k in a call that starts at epoch e acquires ID + (e + k) * 2^32
> (LOOP-CALL-TRACE-IDENTITY: the emitted C and the reference trace compute it,
> uniqueness over a run is proved in the model, native runs of two calls at 0, 1, a
> middle count and the u8 maximum; a call that needs an epoch past 2^32 is refused
> at Q099, and the u32, i64 and u64 maxima are model and unit-test evidence only)

R06 `entry_points`: add
`crates/qcore-core/src/iteration_identity.rs::{identity_epochs,call_identity}`.
The status word does not change. `docs/reviews/r0_3/acceptance.json` carries the
same boundary sentence.

## Files likely to conflict

`crates/qcore-verification/src/driver.rs`, `crates/qcore-core/src/c_emit.rs`, spec
§L10 and §L21, grammar G02, and generated `docs/reports/INDEX.md`.

## Gate

`scripts/gate_scope.py --base 93f777dc8` on `31676d3fc`: 8 steps passed, exit 0.
The later commit changes this file only.

| step | exit | count |
|---|---|---|
| submodules, fmt, clippy (host, all targets) | 0 | |
| Lean, scoped | 0 | 1 audit |
| Python suite | 0 | 939 |
| Rust suite | 0 | 12900 passed, 0 failed, 28 ignored, 877 units |
| two re-evaluation probes | 0 | |
| `check_lean_audits.py`, all audits | 0 | 754 |
| clippy 1.100.0, host and `x86_64-pc-windows-msvc`, the two changed crates and `qcore-compiler` | 0 | |
| LLP64 scan of the changed tests | 0 | 0 found |
| `gen_decision_vectors.py --check` | 0 | 102 files |

The Windows tests were linted and not run. The provider workspace was not tested:
the scoped gate leaves it to the landing gate, although
`qcore-provider-conformance` depends on `qcore-core`.
