# SCALAR-CALLS-TYPE-SOUNDNESS, second slice: typed errors, records, recursion

Row R04. Base `93f777dc8`. The first slice is
[scalar-calls-type-soundness](../scalar-calls-type-soundness/README.md).

**Increment.** The checker, the typing relation, the evaluator and the soundness
theorem of `QCore.ScalarCallsTyping` now also cover `throws<ArithmeticError>` with
`?`, `match` and `raise`, records with field reads and field writes under the `mut`
row, and recursion. An accepted program never gets stuck, and an error that a
function's row does not declare cannot leave it. A module with recursion that the
budget and measure rules admit as a library never reaches the nesting bound, for
any arguments. The Rust checker, evaluator and admission are compared with these
definitions on 973 more programs. The 798 rows of the first slice are unchanged.

The theorems are about the Lean definitions. That the Rust functions compute them
is a premise, tested on those programs and not proved. No compiler behaviour,
verdict, digest, lock or matrix row changed.

## What was proved

`proof/QCore/ScalarCallsTyping.lean`. The names of the first slice now mean the
whole fragment:

| Theorem | Statement |
| --- | --- |
| `check_sound` | An accepted program satisfies the typing relation, its records have a layout, its `mut` rows are closed under calls, and a function that reaches no call cycle has chains of at most 64 functions. |
| `checked_program_is_sound` | Any call of any function of an accepted program, with arguments of its parameter types and any step and call bounds, (1) returns a value of the declared type, (2) stops at a fault, (3) raises an error, and then the function's own row declares `throws<ArithmeticError>`, (4) reaches a bound that was set, or (5) reaches the nesting bound, and then the function reaches a call cycle. |
| the same | The error of (2) and (3) is in `programErrors`: one that an operation of the program can fault with, or that a `raise ArithmeticError::…` of it names. |
| `undeclared_error_cannot_escape` | A function whose row does not declare the error never raises one. |
| `checked_program_is_total` | Without step and call bounds, a function that reaches no call cycle ends in (1), (2) or (3). |
| `decideIn_never_stuck` | What the vectors compare is never `stuck`. It is `depth` only for an entry that reaches a cycle. |
| `untyped_terms_get_stuck`, `a_forbidden_write_gets_stuck` | The evaluator does get stuck on an unhandled or undeclared error, a wrong field and a write no row permits, so the statement is not vacuous. |

`proof/QCore/ScalarCallsAdmission.lean` connects `QCore.ScalarCallRecursion` to typed
programs. It computes that module's `Body`, guards and call depth from the typed
program, and feeds its `recursionDecision` and `measuredDecision`:

| Theorem | Statement |
| --- | --- |
| `invoke_guard` | When a guard function returns for `n`, its checked operation completed on `n`. |
| `measured_noDepth` | A function with a measured depth never reaches the nesting bound, for any arguments. |
| `admitted_library_is_sound` | In an admitted library outcome (5) does not exist, recursion included. |
| `admitted_library_is_total` | Without step and call bounds, every call of an admitted library ends in (1), (2) or (3). |
| `admitted_run_is_sound` | An admitted entry's closed run ended in a value of its type or a declared error. Every recursive function was invoked by that run or never reaches the nesting bound. |
| `the_measure_rule_is_needed` | The uncapped `sum`, which the rule refuses, does reach the nesting bound. |

An error raised in a function that declares none is a *fault* here: it ends the
run, as the Rust refusal does. The first slice called this outcome "raises".

## How it is bound to Rust

`compiler/tests/scalar_calls_typing_vectors.rs` runs all three files.

| File | Rows | Programs |
| --- | --- | --- |
| `scalar_calls_typing` | 798 | the first slice, unchanged |
| `scalar_calls_constructs` | 714 | 252: every use of a call against every callee and caller row; 64: each operation's errors, raised, propagated and matched; 34 and 104 named boundaries of errors and records; 130 generated; 130 one edit away |
| `scalar_calls_admission` | 259 | 19 recursive runs; 240 modules to publish, of which 95 cross the parts of a measured function, 45 are named and 100 are generated |

Outcomes of the 714: 367 refused, 170 returned (39 of them records), 148 raised, 28
faults, 1 with wrong arguments. Of the 240: 63 admitted, 17 refused by the checker,
119 as a library, 12 for the closed run and 29 for a recursive function that run
does not reach.

Each row is checked in Lean as a theorem, and in Rust as in the first slice:
`check_for_target` with `invoke`, `admit_library` or `observe_admitted`; the
rendered source, which must lower to the same `Program`; and the whole compiler,
which must accept exactly what Lean accepts. Of the 714, 649 lower to the same
program and 65 are refused while reading. The compiler decides 643, of which 63 are
closed entries whose published value or error is compared too. Of the 240 modules
it decides 237. The 19 recursive runs are compared at the core only.

Four outcomes are too deep for a vector row and are fixed by a Lean theorem and a
Rust test side by side: a self-call and a mutual call that reach the nesting bound,
the `sum` library with and without its cap, a record of 256 and 257 leaves, and a
call chain that ends in a cycle.

### Mutations

`scripts/mutations.py` applies one change at a time, restores the bytes and ends
with a green baseline. The log is [mutations.log](mutations.log).

| Group | Mutants that the vectors catch | Mutants that break the proof |
| --- | --- | --- |
| Typed errors | 6 in Rust: a raise, a `?` or a plain call that skips its row, a `match` on a plain call, an argument's error caught by the `match`, the wrong bound error. 2 in Lean | 2: an undeclared `raise`, a plain call of a function that raises |
| Records | 7 in Rust: a field supplied twice, a returned field and a written value of another type, the `mut` row ignored, a callee's `mut` lost, a write and a read of the wrong leaf. 3 in Lean | 2: no `mut` rows, no type for a field read |
| Recursion | 6 in Rust: no lower guard, a guard on the error arm, a copy as the measure, the callees' depth left out, callers of an unreached cycle left out, every library admitted. 3 in Lean | 3: a guard on the error arm, a copy as the measure, the callees' depth left out |

All 34 were caught. Four earlier attempts survived, and the log keeps them. Three
changed a type check that a second check repeats (finding 5). The fourth showed a
weak vector: the row for a self-call on a guard's error arm was refused for want of
a cap as well. It now has the cap, and the mutant is caught.

## Outside the fragment

- `print(…)`, `print dec|hex`, `log`, `flush` and the `io` row.
- `f32`, `f64` and the `partial_eq` and `partial_ord` rows.
- Contract blocks, and the compiler's size limits (16384 nodes and tokens, syntax
  depth 64), which the Lean checker does not have.
- The lexer, the parser and the emitted C.
- No theorem says that Lean's `recursive` finds every call cycle. The library
  theorems do not use it. `recursive_recurs` proves the other direction.
- The bounds of 100000 steps and calls are not compared with Lean.

## Findings

1. **No mismatch.** Rust and Lean agree on every row, and no wrong acceptance was
   found.
2. **The core checker does not end a `match` arm's scope.** A hand-built `Program`
   whose second arm reads the slot the first arm bound passes
   `scalar_calls::check` and reads 0. Lean's checker refuses it, and so does the
   reader, so no source program gets there. `only_the_reader_scopes_an_arms_names`
   pins it. A checker that scoped the arms itself would not rely on the reader.
3. **A construction evaluates its fields in declared order**, not in the order
   written. It shows when two of them raise different errors. Lean follows the
   compiler, and the row `construct_runs_in_declared_order` pins it.
4. **A record module with one function goes to `source.buffer.v1`**, by the route
   table. Such rows are compared at the core and the reader only.

5. **Some type checks are redundant.** `synth` with its caller and `elab` both refuse
   a field of the wrong type and a `let` whose annotation differs. Dropping one of
   the two alone changes no row. This is defence in depth, not a defect.

## Proposed row text (not applied)

R04, replacing the sentence the first slice proposed:

> Type soundness is proved for the Lean checker and evaluator of a scalar-calls
> fragment (`QCore.ScalarCallsTyping`: integer types, `bool`, `unit` and records of
> them, lets, checked arithmetic, comparisons, conversions, calls,
> `throws<ArithmeticError>` with `?`, `match` and `raise`, field reads and writes
> with the `mut` row, and recursion). `QCore.ScalarCallsAdmission` proves that a
> library the budget and measure rules admit never reaches the nesting bound. The
> Rust checker, evaluator and admission are compared with them on 1771 vectors, not
> proved equal. Printing, `f32` and `f64` are outside the fragment. No type-checker
> soundness theorem covers any other source checker, and there is no whole-compiler
> refinement theorem.

The row's status does not move.

## Files

- `proof/QCore/ScalarCallsTyping.lean`: the constructs added; `check` admits cycles.
- `proof/QCore/ScalarCallsConstructs.lean`, `proof/QCore/ScalarCallsAdmission.lean`: new.
- `proof/AuditScalarCallsTyping.lean`, and one new audit file for each new module.
- `proof/QCore/Vectors/ScalarCallsConstructsVectors.lean`,
  `proof/QCore/Vectors/ScalarCallsAdmissionVectors.lean`, `proof/QCore.lean`: generated.
- `crates/qcore-core/tests/vectors/scalar_calls_constructs.vectors.json`,
  `crates/qcore-core/tests/vectors/scalar_calls_admission.vectors.json`: new.
- `compiler/tests/scalar_calls_typing_vectors.rs`: decodes, renders and compares the
  new files. `bounded_recursion_is_outside_the_fragment` is replaced, because
  recursion is now inside it.
- `docs/reports/scalar-calls-type-soundness-2/`.

Likely to conflict: `proof/QCore.lean` and `docs/reports/INDEX.md`. Regenerate them.

## Gate

Scoped gate at `05d0b8210` against base `93f777dc8`. The commit after it changes
only this section and the amendments' `measured_tip`. Logs are private, under
`private/gate/`, `private/gate.log`, `private/clippy.log` and `private/winclippy.log`.

| Step | Exit | Result |
| --- | --- | --- |
| submodules | 0 | 1 checked out |
| `cargo fmt --all -- --check` | 0 | |
| `cargo clippy --all-targets -- -D warnings` | 0 | |
| Lean audits | 0 | 756 audits; this card adds 2 |
| Python suite | 0 | 939 tests, 0 skipped |
| Rust suite | 0 | 12898 passed, 0 failed, 28 ignored |
| two reevaluation probes | 0, 0 | |
| `qcore-compiler` Clippy with 1.100.0, host and `x86_64-pc-windows-msvc` | 0, 0 | |

Not run: the native C of any vector program, the LLP64 fixture scan (no C fixture
was added), the full Fluent Bit audit, and the full or landing gate.
