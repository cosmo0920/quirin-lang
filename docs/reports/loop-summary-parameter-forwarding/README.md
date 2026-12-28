# LOOP-SUMMARY-PARAMETER-FORWARDING: a count passes through two calls

Follow-up `LOOP-SUMMARY-PARAMETER-FORWARDING` (recorded by
`LOOP-SUMMARY-EMISSION`), requirement row R06. Base `6db2669db`, implementation
commit `7d38ac417`; `748d1de99` adds one control.

**Increment.** A function may now pass its own parameter as the count of a
summarized loop in the function it calls. The types decide: the callee's
parameter must hold every value of the caller's. The intermediate function is
emitted, and the reference trace is the caller's with the callee's steps in
place.

## What is admitted

```text
fn helper(n: u16) -> unit { [| #summarize |] for i in 0..n { … } return; }
fn forward(m: u8) -> unit { helper(m); return; }
fn main() -> i32 { forward(255); return 0; }
```

- **The rule.** The range of the caller's type is inside the range of the
  callee's, at the recorded width for `isize` and `usize`. It never looks at the
  value, because `forward` is emitted once for every value.
- **The forwarding function** may have its own acquisitions, drops and summarized
  loops, several parameters in any order, and a literal or an `i32` constant
  beside the forwarded parameter. It is checked where it is declared, called or
  not.
- **The composed call** has one trace, one event ceiling, one epoch and one set of
  identities, exactly as if the callee's steps were written in the caller. The
  emitted `forward` hands on the epoch it is given.
- **The summary** charged to both callers is the callee's, for its type's maximum.

## What keeps its refusal

| shape | code |
|---|---|
| a narrowing (`u16` to `u8`, `i64` to `i32`) or a change of sign (`i8` to `u8`, `i32` to `u64`, `u8` to `i8`, `u64` to `i64`), at any argument | Q500 |
| `isize` or `usize` against a type the recorded width does not cover | Q500 |
| a chain of three calls, only declared or called; the middle function with and without a loop of its own | Q500 |
| recursion, of one function and of two | Q500 |
| a called function that passes a literal only | Q500 |
| one acquiring callee called twice by a forwarding function, or an identity both write | Q500 |
| a forward in an arm, an expression, a resource, a local of the parameter's name, a wrong count, a result, a second error, a check beside it | Q500 |
| an argument the outer parameter cannot hold | Q020 |
| more than 262144 events | Q098 |
| an identity the composed call computes twice; one the entry writes | Q099; Q202 |
| a nonzero-net loop in the callee | Q200 |

Each has a control in `compiler/tests/source_loop_emission.rs`.

## What moves

- **Newly admitted:** programs and libraries with a forwarding call of the shape
  above, `Q500` before. One control of the base, "a forwarded parameter" from `u8`
  to `u8`, is now a positive case.
- **Emitted bytes, traces and refusals of everything else: none.** The 516 tracked
  `.qr` files and ten programs that call a summarized loop directly give the same
  C, observation and diagnostics at the base and here; 218 of the 526 emit C.
- **No** verdict lock, golden or contract pin.

## Evidence, by kind

- **Source route and native runs** (`source_loop_emission.rs`, ASan and UBSan,
  nine new tests; Linux host, 64 bits):
  - 14 runs through both calls: `u8` at 0, 1, 128 and 255; the maxima of `i8` and
    `u16`; `u8` to `u16` and `i16`, `i8` to `i64`, `u16` to `i32`, `u32` to `u64`.
    Each native trace is the reference, and the reference is the direct call's;
  - `i32`'s maximum with an empty body;
  - one binary whose counts come from volatile storage;
  - a forwarding function with its own steps, called twice around a direct call;
  - an allocator that refuses in the forwarded loop: all three functions release
    what they hold.
- **Unit tests** (`bounded_call`, three new): the rule over all 64 fixed-width
  pairs, the composed call against its inlined twin, and every construction
  refusal. `ForwardChain` is reached here only: the route refuses a longer chain
  before it builds one.
- **Model** (`QCore.SourceLoopEmission`, 11 new theorems). It models
  `BoundedFunction::runs`. It is not a refinement of the emitted C.
  - `forward_admitted_iff`: between integer types with known ranges, a forward is
    admitted exactly when no value is lost; `forwarded_argument_is_held`,
    `lossy_forward_refused`, `unrecorded_target_forwards_nothing`;
  - `wrapped_forward_changes_the_count`: why nothing is converted;
  - `forwarded_count_is_covered`: the composed count is the outer argument's, does
    not overflow the callee's counter and is inside the callee's summary;
  - `forwarded_call_is_inlined`, `substitute_eval`: two calls run what the inlined
    function runs, at every argument;
  - `forwarded_trace`, `forwarded_call_preserves_custody`: the trace and the ledger;
  - `forwardedCount_eq`: what the vectors bind.
- **Binding** (`source_loop_emission.vectors.json`, 199 new rows): 67 of
  `forward_admitted` and 108 of `target_forward_admitted`, each compared with the
  Rust rule **and** with the compiler's decision on a library; 24 of
  `forwarded_count`, compared with the reference trace.
- **CT mapping**: none added.

The maxima of `u32`, `i64` and `u64`, and every run at 32 bits, are model and
emitted-text evidence only, as for a direct call.

## What changed

- `crates/qcore-core/src/bounded_call.rs`: `BoundedStep::Call`,
  `forward_admitted`, `check_forward`, and one list of runs that the trace, the
  event count and the identities share.
- `crates/qcore-core/src/c_emit.rs`: a forwarded callee is emitted before its
  caller, and the two compute identities together.
- `crates/qcore-verification/src/driver/loop_call.rs`: reads the parameter,
  composes the flow, checks a forwarding function where it is declared.
- `driver.rs`, `driver/loop_summary.rs`: record loops and calls in one list.
- Spec §L10 and §L21, grammar G02.

## Mutations

[`scripts/mutate.py`](scripts/mutate.py) applies 25 mutations to a scratch copy;
24 are caught, and the baseline passes before and after
([`mutations.log`](mutations.log)).

- Run 1 had two survivors. `route-local-hides` let a local of the parameter's name
  be read as the parameter. The check was right and had no control; run 2 catches
  it with the new one.
- `route-representative` still survives. It checks the forwarding function with a
  representative count of 0 instead of 1. The callee was built, so its body is the
  identity on custody and its literals are compared at any count, and every call
  with known arguments checks the composed form again. No admitted or refused
  program is known to change, so it is recorded as equivalent, not as covered.
- `route-forwards-again` and `route-literal-in-callee` abort by stack overflow: the
  two checks are what ends the lowering of a recursive program.

## What stays open

The follow-up is discharged. New: `LOOP-SUMMARY-LONGER-CALL-CHAIN`, a count
through more than two calls and a called function that passes a literal only.
`LOOP-SUMMARY-IN-ARM` stays as registered.

## Row edit for the integrator (not applied)

R06 `remaining_boundary`: replace "a forwarded parameter is refused, and no
refinement theorem relates the emitted C to the model)" with:

> and no refinement theorem relates the emitted C to the model); a function may
> forward its own parameter as that count when the callee's parameter type holds
> every value of it (LOOP-SUMMARY-PARAMETER-FORWARDING: two calls run the caller
> with the callee's steps in place, proved in the model; native runs at 0, 1, a
> middle count and the u8, i8, u16 and, with an empty body, i32 maxima), and a
> narrowing or sign-changing forward and a longer or recursive chain are refused
> at Q500

R06 `entry_points`: add
`crates/qcore-core/src/bounded_call.rs::{forward_admitted,check_forward}`. The
status word does not change. `docs/reviews/r0_3/acceptance.json` carries the same
sentence.

## Files likely to conflict

`crates/qcore-verification/src/driver.rs`, spec §L10 and §L21, grammar G02, and
generated `docs/reports/INDEX.md` and `docs/reports/README.md`.

## Gate

`scripts/gate_scope.py --base 6db2669db` on `748d1de99`: 8 steps passed, exit 0.
The later commit changes this file only.

| step | exit | count |
|---|---|---|
| submodules, fmt, clippy (host, all targets) | 0 | |
| Lean, scoped | 0 | 2 audits |
| Python suite | 0 | 939 |
| Rust suite | 0 | 13064 passed, 0 failed, 28 ignored, 888 units |
| two re-evaluation probes | 0 | |
| `check_lean_audits.py`, all audits | 0 | 769 |
| the changed Lean modules and audit on Lean 4.37.1 | 0 | 1 audit |
| clippy 1.100.0, host and `x86_64-pc-windows-msvc`, the two changed crates and `qcore-compiler` | 0 | |
| LLP64 scan of the changed tests | 0 | 0 found |
| `gen_decision_vectors.py --check` | 0 | 118 files |

The Windows tests were linted and not run. The scoped gate leaves the provider
workspace to the landing gate, although `qcore-provider-conformance` depends on
`qcore-core`.
