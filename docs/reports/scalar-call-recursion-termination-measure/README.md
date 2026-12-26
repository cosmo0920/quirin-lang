# SCALAR-CALL-RECURSION-TERMINATION-MEASURE

Requirement row R04, follow-up registered by
[CONF-18](../conf-18-conf-scalar-call-recursion/README.md). Base `68ec4a45e`.
The follow-up is discharged.

**Increment.** CONF-18 admits recursion on `source.scalar-calls.v1` only when
the module's closed entry run bounds it. A recursive function in a
`module library;`, or one the run never invokes, has unknown arguments and
always refused. It is now admitted when a checked **termination measure** also
caps its nested call depth at 64 for every argument. The budget rule's own
decisions are unchanged.

## The rule

`crates/qcore-core/src/scalar_call_measure.rs`; Lean `QCore.ScalarCallRecursion`,
section "The termination measure".

A recursive function that no closed run bounds is admitted when:

1. it calls itself directly and is in no larger cycle;
2. one fixed-width integer parameter `n` is passed as `n - K` (`K` a positive
   constant) at its own position in every self-call;
3. guards on `n` dominate every self-call and keep `n - K` inside the type;
4. its frames, with those of its deepest callees, are at most 64.

The route has no `if`: its only conditional is a `match` on a call that may
raise. So a guard is a completed call `g(n)`, where `g` has one parameter `q`
and ends by returning one checked operation of `q` and a constant. That
operation raises exactly outside an interval of `q`:

| `g` returns | completion proves |
|---|---|
| `q + C` or `C + q` | `MIN - C <= q <= MAX - C` |
| `q - C` | `MIN + C <= q <= MAX + C` |
| `C / q` or `C % q` | `q != 0`, which moves an end of the interval only when that end is 0 |

An admitted library function:

```qcore
module library;
fn positive(n: u8) -> u8 effects { throws<ArithmeticError> } { return n - 1; }
fn capped(n: u8) -> u8 effects { throws<ArithmeticError> } { return n + (255 - 62); }
fn sum(n: u8) -> i32 effects { throws<ArithmeticError> } {
    let _c = capped(n)?;
    match positive(n) {
        Result::Ok { value: _m } => { let rest = sum(n - 1)?; return (n as i32) + rest; }
        Result::Err { error: _e } => { return 0; }
    }
}
```

## The points the brief asked to settle

| Point | Decision |
|---|---|
| Signed and unsigned | Both, `i8`-`i64` and `u8`-`u64`. The interval is computed over the type's own range. `isize`, `usize` and floats are not measures. |
| Wrap or overflow of the decrement | Every call site needs `low - K >= MIN`, so the decrement neither wraps nor faults. Without a lower guard `low` is `MIN`, so nothing is admitted. For a signed `n`, `1 / n` alone is no base case: a negative `n` passes it down to `MIN`. |
| A guard that does not dominate | A guard narrows only its `Ok` arm, or the statements after `g(n)?`. One after the call, in the same expression, or on the `Err` arm gives nothing. |
| A rebound measure | The argument must read the parameter's own slot. Scalars are immutable and shadowing already refuses, so `let k = n + 1; f(k - 1)` refuses. |
| Mutual recursion | Refuses by name. `mutual_has_no_weight` shows the depth argument used here has no solution for it. |
| Stack depth | At most 64 nested frames, callees included. |

**Why 64.** It is the bound the route already puts on an acyclic call chain
(`MAX_DEPTH`), so a measured recursion nests no deeper than a program the route
admitted before. A measure alone would allow 256 frames for an uncapped `u8` and
2^31 for an `i32`; both refuse, with the proved frame count in the message. The
rule does **not** bound the bytes of a frame or the number of invocations: a
tree recursion can make about 2^62 calls. An acyclic library already has both
gaps. A library module emits no C, so no native stack is used by this admission;
in an executable module the newly admitted function is emitted but never run.

**Scope of the check.** In a library every function is held to the bound,
callers of the recursion included. In an executable module it is every function
the run did not invoke that can reach a recursive function the run did not
invoke. Everything else stays as CONF-18 left it.

## What changed

- `crates/qcore-core/src/scalar_call_measure.rs` (new): `Guard`, `narrow`,
  `measured_frames`, the walk over call sites, and `Depths` over the call graph.
- `crates/qcore-core/src/scalar_calls.rs`: `measured_decision`;
  `observe_admitted` and `admit_library` consult the measure only where
  `recursion_decision` returned `RefuseUnreached` or `RefuseLibrary`; `Checked`
  keeps the call graph. `recursion_decision` and its 16 vectors are untouched.
  The two refusal texts keep their pinned phrases and now add the reason.
- `crates/qcore-core/src/lib.rs` (one line); `crates/qcore-verification/src/driver.rs`
  (comments only).
- `crates/qcore-core/tests/vectors/scalar_call_recursion.vectors.json`: tables
  `narrow` (16 rows), `measured_frames` (17), `measured_decision` (8), and the
  generated Lean vectors.
- `proof/QCore/ScalarCallRecursion.lean`, `proof/AuditScalarCallRecursion.lean`.
- `compiler/tests/scalar_call_recursion.rs`: nine new tests; the vector test
  reads the new tables. The existing controls are unchanged.
- `docs/QCORE_IMPLEMENTED_GRAMMARS_r0_3.md` G02s and `docs/QCORE_SPEC_r0_3.md`.
  The spec's L10 rule 4 still said this route requires an acyclic call graph,
  stale since CONF-18; it is corrected.

## Evidence, by kind

**Model theorems** (a model of the rule, not a refinement of the Rust):

- `narrow_sound`: a completed guard's operand is in the narrowed interval.
- `measured_call`: for every argument of the type, each self-call lowers the
  measure and its argument stays in the type.
- `measured_depth`: no argument nests more frames than the computed bound.
- `measured_terminates`: no argument starts an endless chain of self-calls.
- `non_decreasing_refused`, `unguarded_decrement_refused`,
  `other_argument_refused`, `guard_after_call_refused`,
  `guard_on_other_arm_refused`, `signed_divisor_guard_refused`: fail closed.
- `stack_within_weight`, `mutual_has_no_weight`: the depth over the call graph.
- `unmeasured_decides_as_budget`, `budget_admission_kept`,
  `measure_never_rescues_a_run`: the CONF-18 decisions stand.

Decision vectors bind `narrow`, `measured_frames` and `measured_decision` to
Rust. The walk that finds call sites and guards (`Walk`, `guard_of`, Lean
`sites`) and `Depths` correspond by review only.

**Source route** (`compiler/tests/scalar_call_recursion.rs`):

- Admitted: the library above, evaluated for all 256 arguments, exactly 64
  frames deep at `n = 62`; a signed `i32` version, evaluated on -70..=70 and
  both extremes; an uncapped `u8` with step 5; a tree recursion.
- Refused: cap 63 (65 frames); no cap; a caller one frame above the bound;
  arguments `n`, `n + 1`, `n - 0`, `n - m`, `n / 2`, `m`, `7`, `1 - n`; a rebound
  value; swapped positions; one call of two not lowered; a float; each
  non-dominating guard; four near-miss guard functions; mutual recursion.
- Executable: an unreached measured recursion is admitted; the same one without
  its base case refuses, and so does one that leans on a recursion only the run
  bounds. A run that refuses stays refused.

**Native run:** the executable control, under ASan and UBSan, prints what the
evaluator observed. It does not run the newly admitted function, which the
closed run never invokes. **CT mapping:** none.

**Mutations:** [`scripts/mutate.py`](scripts/mutate.py) breaks each check in
turn; [`mutations.log`](mutations.log) names the controls that caught each.
All 28 were caught, and the baseline was green before and after. A first run had a
29th mutation that survived: it removed a requirement that a guard have no
statement before its `return`. That requirement adds no safety, because the guard
still completes only when its returned operation does, so it was dropped and an
admitted control added.

## Verdict movement

Only `source.scalar-calls.v1` changes. Library and unreached recursions that
satisfy the rule move from `Q020` to admitted. No admission moves to a refusal,
and no refusal changes its code. No lock, golden or existing vector moved.

## Proposed R04 text

In `remaining_boundary`, replace:

> recursion is admitted in scalar-calls under the closed-run budget rule (CONF-18: executable module, closed run within depth 64 / 100000 calls / 100000 steps, every recursive function invoked; library recursion refuses; QCore.ScalarCallRecursion)

with:

> recursion is admitted in scalar-calls under the closed-run budget rule (CONF-18: executable module, closed run within depth 64 / 100000 calls / 100000 steps, every recursive function invoked) or, for a library module and for a recursive function the closed run never invokes, under a checked termination measure that also caps the nested call depth at 64 for every argument (SCALAR-CALL-RECURSION-TERMINATION-MEASURE: a direct self-call lowering a guarded fixed-width integer parameter by a constant; mutual recursion, any other measure and a deeper bound refuse; invocation count and frame bytes are not bounded; QCore.ScalarCallRecursion)

Evidence: this report. R04 stays `partially_repaired`.

## Boundaries

Refused, and not tracked as gaps because no source asks for them: a halving or
upward-counting measure, a measure passed through a guard's `Ok` binding,
`isize`/`usize` measures, and mutual recursion.

Files likely to conflict: `crates/qcore-core/src/scalar_calls.rs`, the G02s
section of the implemented grammars, `docs/reports/INDEX.md` (generated).

## Gate

`scripts/gate_scope.py --base 68ec4a45e` on `72f83a663` (code `9c087047f`),
exit 0. Only this section changed afterwards. Logs: the worktree's
`private/gate/`.

| step | exit | counts |
|---|---|---|
| submodules, fmt, clippy | 0 | |
| rust-suite | 0 | 859 units; 12511 passed, 0 failed, 27 ignored |
| probe reevaluation_probe / reevaluation_followup | 0 / 0 | |
| lean (scoped) | 0 | 2 audits |
| python | 0 | 939 tests |

A first gate on `a3f88f4cb` exited 1 (12510 passed, 1 failed; logs
`private/gate-first/`). The reworded refusal had lost the word "recursive", which
`source_scalar_calls.rs::every_function_is_checked_including_uncalled_bodies`
pins. The message was corrected in `9c087047f`; the test was not changed.

Outside the gate:

- `check_lean_audits.py` exited 0 with 736 audits (no audit file added).
- `apply_amendments.py --check`, `check_report_hygiene.py` and the LLP64 fixture
  scan exited 0.
- Windows-target Clippy on the four touched crates exited 0. It and the mutation
  run predate `9c087047f`, which changes only that message's text.
