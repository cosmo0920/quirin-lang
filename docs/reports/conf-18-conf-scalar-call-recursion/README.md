# CONF-18: recursion and field writes on `source.scalar-calls.v1`

Card CONF-18, rank 13 of the r0.3 conformance queue
(`docs/reviews/r0_3/acceptance.json` `open_followups`, area
`CONF-SCALAR-CALL-RECURSION`, row R04). Base `ee7b6e8ae`, branch
`card/conf-18-conf-scalar-call-recursion`.

**Increment.** `source.scalar-calls.v1` now admits recursion (a self-call or a
cycle of calls) under a checked **budget rule**. The module must be
executable, its closed entry run must complete within the route's bounds (call
depth 64, at most 100,000 invocations and at most 100,000 evaluated
expressions), and that run must invoke every recursive function. The emitted C
repeats that same closed run. A recursive function in a `module library;` still
refuses, because no closed run bounds it, and so does one the run never
invokes. The same card admits the scalar field write `NAME.PATH = EXPR;` on a
record local. The write derives `mut`, which propagates to callers as `io`
does: it is inferred when the row is absent, and an explicit row must list it.
Closure values are recorded as outside this profile. Lean:
`QCore.ScalarCallRecursion` and `QCore.ScalarCallsFieldWrite`, each bound by
decision vectors (Lean audits +2).

## Check before building

At base, all three trackers were open as stated:

- `crates/qcore-core/src/scalar_calls.rs::check_for_target`'s DFS refused any
  cycle with "recursive scalar calls are unsupported".
- `crates/qcore-frontend/src/source_scalar_calls.rs` refused `p.x = e;` by name
  (`W48-QR-SCALAR-CALLS-FIELD-WRITE`), pinned by
  `compiler/tests/usable_records.rs::the_scalar_calls_record_boundaries_refuse`.
- The route has no function values at all. A call is `FUNCTION_NAME(...)`,
  resolved by name at parse time.

## Design

**Budget rule, not a termination measure.** On this route every executable
behaviour is a closed run: an executable entry takes no parameter, and a
library module emits no C (`compile_scalar_calls` sets `c_source: None`). The
evaluator already ran that closed run at check time, with a depth bound and a
step bound. So the sound rule is to admit a cycle exactly when that bounded
run completes, and to emit only that run. The rule needs no termination
argument over unknown inputs. Its decision is
`scalar_calls::recursion_decision(recursive, executable, run_completed,
every_recursive_reached)`:

| recursive | executable | run completed | every recursive fn invoked | decision |
|---|---|---|---|---|
| no | no (library) | not read | not read | admitted (as before) |
| yes | no (library) | not read | not read | **refuseLibrary** |
| any | yes | no | not read | refuseRun (the run's own refusal, as before) |
| yes | yes | yes | no | **refuseUnreached** |
| otherwise | | | | admitted |

The "every recursive function invoked" clause keeps the base test
`every_function_is_checked_including_uncalled_bodies` meaningful. An uncalled
`fn bad() -> i32 { return bad() + 1; }` still refuses, now because no run
bounds it.

**A call-count bound (`MAX_CALLS = 100000`).** A `match` scrutinee call with
no arguments evaluates no expression, so the step bound never charged it. At
base, a chain of zero-argument `match` calls could therefore make 2^k calls at
static depth k: a check-time hang, bounded only by depth 64. The evaluator now
counts invocations in `call()`. This tightens behaviour for every program
(finding F1 below).

**Effects over a cyclic graph.** The call graph's strongly connected
components (Tarjan) collapse to their least member. The depth bound and the
effect order then run over that acyclic condensation. On an acyclic module the
condensation is the graph itself, sorted by the same key, so every refusal
keeps its function and its text. A recursive component derives its effects as
a unit: `io`, `mut`, and the float comparison effects. Each member is then
checked against its own declared row. After propagation, `effects_closed`
verifies that the rows are closed on every call edge, and a failure refuses
(Lean `closedCheck`).

**Field write.** `Statement::Write(slot, path, expr)` and
`TStatement::Write(slot, field indices, texpr)`. The local must be a record.
The path must name a declared field, and that field must be a scalar: a
whole-record field stays `W48-QR-RECORD-FIELD-WHOLE-WRITE`. The value is
elaborated at the field's type, so constant folding, range checks and checked
arithmetic apply. The evaluator replaces the one leaf, after a range backstop.
The C emitter writes `vSLOT.f_A.f_B = VALUE;`. Records cross calls by value,
so a callee writes its own copy. `mut` follows `io` (task route: `mut` is
required for a field write, `Q300`). The scalar-calls rule differs from the
task route in one way: when no row is written, `mut` is inferred here, as
`io` already is on this route.

## What changed, file by file

- `crates/qcore-core/src/scalar_calls.rs`:
  - `MAX_CALLS`, plus `Output.calls`/`invoked`.
  - `Checked::{recursive, observe_admitted, admit_library, mut_functions}`.
  - `RecursionDecision`, `recursion_decision` and `mut_row_admitted`.
  - `components` (Tarjan), the condensation-based depth/effect pass and
    `effects_closed`.
  - The field write in the checker, the evaluator and the target/float scans.
  - `Function.declares_mut`.
- `crates/qcore-core/src/scalar_calls_c_emit.rs`:
  - `entry_body` runs `observe_admitted`.
  - The `Write` statement, using the emitter's per-function `locals`.
- `crates/qcore-frontend/src/source_scalar_calls.rs`: `mut` in the effect row;
  the field-write statement, which replaces the by-name refusal.
- `crates/qcore-verification/src/driver.rs` (`compile_scalar_calls`): executable
  modules call `observe_admitted`, and library modules call `admit_library`.
- `compiler/tests/scalar_call_recursion.rs` (new, 13 tests): the controls below
  and both vector bindings.
- `compiler/tests/usable_records.rs`: one needle. The same program, whose
  entry is `effects { io }` with `p.x = 3;`, still refuses at `Q020`. The reason
  is now "derives `mut`", where it was the tracker name.
- `crates/qcore-core/tests/vectors/scalar_call_recursion.vectors.json` (16 rows)
  and `scalar_calls_field_write.vectors.json` (8 rows). Their generated
  modules are under `proof/QCore/Vectors/`, and `proof/QCore.lean` is
  regenerated.
- `proof/QCore/ScalarCallRecursion.lean`, `proof/QCore/ScalarCallsFieldWrite.lean`
  and their `Audit*.lean`. `proof/QCore/ScalarCalls.lean` has a comment-only
  note on `callsAdmitted`: the rank is now over the condensation.
- `docs/QCORE_IMPLEMENTED_GRAMMARS_r0_3.md` G02s (EBNF `mut` and the field
  write, the recursion and `mut` side conditions, the invocation bound, the
  records bullet, the record route table row) and `docs/QCORE_SPEC_r0_3.md`
  (the profile table row and the route-specific record boundaries).

## Theorems (no `sorry`, no project axioms)

`QCore.ScalarCallRecursion`:
- `admitted_recursion_is_bounded`: an admitted recursive module is
  executable, its run completed, and every recursive function was invoked.
- `library_recursion_refused`, `incomplete_run_refused`,
  `unreached_recursion_refused`: these cases fail closed.
- `acyclic_decides_as_before`: an acyclic module decides as at base.
- `admitted_iff`: the complete admission characterisation.
- `charge` models the evaluator's per-invocation charge (depth checked first,
  then count). `charge_some_sound` and `charge_some_within_calls` say a
  completed run counted every invocation and stayed within both bounds.
  `charge_refuses_deep` and `charge_refuses_long` say a deeper or surplus
  invocation refuses. `charge_completes` is the converse. The route instance
  is `admitted_run_within_route_bounds`.
- `sumCalls_length`, `sumCalls_bounded`, `sumCalls_deepest`, `sum_62_admitted`
  and `sum_63_refused` state the depth controls' boundary exactly.
- `closedCheck_sound`, `closed_along_paths`, `cycle_members_agree`,
  `self_call_closed` and `io_reaches_through_cycle` concern effect closure:
  an effect travels back along every call path, around cycles included, and
  cycle members derive alike.
- `recursion_decision_vectors_hold` / `_count` (16 rows).

`QCore.ScalarCallsFieldWrite`:
- `write_reads_back`, `write_preserves_others`, `write_preserves_length`,
  `write_outside_is_identity` and `write_other_slot` cover the leaf write.
- `explicit_row_without_mut_refuses_write`, `absent_row_infers_mut`,
  `declared_mut_admits` and `no_write_needs_no_mut` cover the row.
- `callee_write_refuses_caller_row`: a callee's write reaches its caller
  through the closed row.
- `mut_row_admitted_vectors_hold` / `_count` (8 rows).

Review premises, as in `QCore.ScalarCalls`: the frontend-to-IR correspondence,
and the correspondence between the emitted C's invocation sequence and the
evaluator's.

## Controls (`compiler/tests/scalar_call_recursion.rs`)

| program | base | tip |
|---|---|---|
| `sum(10)` (self-recursion, base case on a `guard` `Err` arm) | Q020 recursive | admitted, `out: 55`; native ASan/UBSan run prints `55` |
| `sum(62)` (depth 64) / `sum(63)` (depth 65) | Q020 recursive / Q020 recursive | admitted, native `1953` / **Q020** call depth exceeded |
| `even`/`odd` mutual recursion | Q020 recursive | admitted, `1`, `0`, native equal |
| `down(n)` without a base case; `a`↔`b` | Q020 recursive | **Q020** call depth exceeded |
| uncalled `bad()`; `spin` only in an untaken arm | Q020 recursive | **Q020** never invokes it |
| recursive `sum` in `module library;` | Q020 recursive | **Q020** library module publishes no closed run |
| `noisy`↔`quiet` cycle, `quiet` row without `io` | Q020 recursive | **Q020** io not permitted; with `io`: `2`,`1`,`0` |
| float `partial_ord` across a cycle, relay row without it | Q020 recursive | **Q020** derive `partial_ord`; declared: value 7 |
| `doubling(15)` (65,536 zero-step invocations) | admitted (reasoned, not measured at base) | admitted |
| `doubling(16)` (131,072 zero-step invocations) | admitted (reasoned, not measured at base) | **Q020** call count bound |
| field writes `p.x`, `p.inner.b`, in callee and caller, `mut` declared/inferred | Q020 by name | admitted, `108`,`1`,`42`,`3`, native equal |
| write under `effects { io }`; callee write, caller without `mut` | Q020 by name | **Q020** derives `mut` |
| `u8` field = 300; `i32` field = `true`; `p.inner = In{…}`; `p.z`; scalar local `n.x` | Q020 by name | Q020 with the specific reason |
| constant and run-time overflow in the written value | Q020 by name | Q020 i32 arithmetic overflow |

Every existing scalar-calls test (`source_scalar_calls`, `scalar_types`,
`float_types`, `scalar_typed_errors`, `usable_records`, `source_record`,
`qr_print_route_*`, `qr_lexical_selector_census`, `unread_annotations`,
`source_contract_gate`, `diagnostic_goldens`, `examples_suite`) passes
unchanged, except for the one needle above. The removed message "recursive
scalar calls are unsupported" was pinned nowhere outside archived reports.

## Verdict movement

No gateway verdict, contract lock, golden or digest moved: the change touches
only the `source.scalar-calls.v1` route. On that route:

- Refusal to admission, under the proved rule: bounded recursive modules
  and field writes under `mut`. In each case the published observation is
  the completed closed run.
- Admission to refusal (fail-closed): a run over 100,000 invocations (F1).
- Same refusal, new reason: the `usable_records` field-write row.

## Boundaries and what stays open

- **Closure values (`W48-QR-CLOSURE-VALUES`)**: these stay outside this profile.
  `source.scalar-calls.v1` is the direct-call route. It has no function-typed
  value, parameter or call through a value, and a closure is a task-route
  construct (a spawn target lifted to a hidden worker). The tracker stays open
  for the task route, amended to say so.
- **Recursion over unknown inputs**
  (`SCALAR-CALL-RECURSION-TERMINATION-MEASURE`): a library module, or any
  future route that emits a function for callers with arbitrary arguments,
  needs a checked termination measure. A typical one is a decreasing
  parameter with a base case reached by a guard. The closed-run budget cannot
  supply that.
- **Whole record field write** stays `W48-QR-RECORD-FIELD-WHOLE-WRITE`, which
  is amended to name this route's refusal.

## Findings

- **F1.** At base, a chain of zero-argument `match` calls was not charged by
  the step bound. An acyclic program at static depth k could therefore make
  2^(k+1) invocations at check time, up to about 2^64. `MAX_CALLS` now bounds
  it. `doubling(16)`, which base admits by construction, now refuses.
- **F2.** The LLP64 scan flags `crates/qcore-core/src/scalar_calls_c_emit.rs`'s
  `#include <inttypes.h>`/`<stdlib.h>` (host-include). The same two findings
  appear at base (line 735), unchanged by this card, and they are emitter
  source, not a fixture.

## Row edits for the integrator

R04 `remaining_boundary`, replace:

> recursion (refused in qcore-core scalar_calls), indirect and closure-value calls (W48-QR-CLOSURE-VALUES), mutation in scalar-calls (immutable locals; W48-QR-SCALAR-CALLS-FIELD-WRITE) and general cross-profile composition remain outside.

with:

> recursion is admitted in scalar-calls under the closed-run budget rule (CONF-18: executable module, closed run within depth 64 / 100000 calls / 100000 steps, every recursive function invoked; library recursion refuses; QCore.ScalarCallRecursion) and scalar field writes of record locals under `mut` (CONF-18; QCore.ScalarCallsFieldWrite); indirect and closure-value calls are outside this direct-call profile (closures are the task route's, W48-QR-CLOSURE-VALUES); general cross-profile composition remains outside.

Add `docs/reports/conf-18-conf-scalar-call-recursion/README.md` to R04's
`evidence`, and remove `CONF-SCALAR-CALL-RECURSION` from `open_followups`
(rank 13).

## Files likely to conflict

`crates/qcore-core/src/scalar_calls.rs`, `crates/qcore-core/src/scalar_calls_c_emit.rs`,
`crates/qcore-frontend/src/source_scalar_calls.rs`,
`crates/qcore-verification/src/driver.rs` (`compile_scalar_calls`, two small
hunks), `compiler/tests/usable_records.rs`, `docs/QCORE_IMPLEMENTED_GRAMMARS_r0_3.md`
(G02s), `docs/QCORE_SPEC_r0_3.md`, and the generated `proof/QCore.lean` and
`docs/reports/INDEX.md`.

- **F3.** The scoped gate's rust suite fails 53 tests in 29 `qcore-c-gateway`
  units (for example `const_scalar_cursor`, `neighbours`, `alias_aggregate`).
  The failing set is identical, unit for unit, to CONF-17's scoped gate on the
  same base `ee7b6e8ae`. CONF-17 touches neither this card's files nor the
  gateway's verdict code, so these are base failures. This card changes no
  gateway code, and every `qcore-compiler` unit passes. Left to the integrator.

## Gate

Scoped card gate: `sh private/toolchain/env.sh python3 scripts/gate_scope.py
--base ee7b6e8ae --out private/gate` on tip `81b6c6676` (implementation
`07d4b8d25`). Overall exit 1, from the rust suite's base failures only (F3).
Logs are under the worktree's `private/gate/`.

| step | exit | counts |
|---|---|---|
| submodules | 0 | 1 submodule |
| fmt | 0 | |
| clippy (`--all-targets -D warnings`) | 0 | |
| lean (`check_lean_audits.py`, all) | 0 | 713 audits (base 711, +2) |
| python (`unittest discover -s scripts/tests`) | 0 | 938 tests |
| rust-suite (`run_test_binaries.py`) | 101 | 830 units; 11807 passed, 53 failed (all base, F3), 27 ignored |
| probe reevaluation_probe / reevaluation_followup | 0 / 0 | |

Outside the gate: Windows-target clippy (`--target x86_64-pc-windows-msvc`,
qcore-core/-frontend/-verification/-compiler, `--all-targets -D warnings`)
exited 0. `apply_amendments.py --check` exited 0, `check_report_hygiene.py`
exited 0, and `gen_decision_vectors.py --check` exited 0 (72 files). The
LLP64 scan exited 1, on F2 only.
