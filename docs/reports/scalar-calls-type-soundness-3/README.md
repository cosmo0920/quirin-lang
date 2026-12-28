# SCALAR-CALLS-TYPE-SOUNDNESS, third slice: printing and the `io` row

Row R04. Base `6db2669db`. The earlier slices are
[scalar-calls-type-soundness](../scalar-calls-type-soundness/README.md) and
[scalar-calls-type-soundness-2](../scalar-calls-type-soundness-2/README.md).

**Increment.** The checker, the typing relation, the evaluator and the soundness
theorem of `QCore.ScalarCallsTyping` now also cover `print(EXPR);`, the line statements
`print dec|hex X;` and `log LEVEL dec|hex X;`, `flush;` and the `io` row. An accepted
program that prints never gets stuck, a function whose row does not list `io` writes
nothing, itself or through a callee, and every line is the text of a value. The Rust
checker, evaluator and compiler are compared with these definitions on 556 more
programs, output included. The 1771 earlier rows are unchanged.

The theorems are about the Lean definitions. That the Rust functions compute them is a
premise, tested on those programs and not proved. No compiler behaviour, verdict,
digest, lock or matrix row changed.

`f32` and `f64` are not in the fragment. No axiom blocks them; see
[What remains](#what-remains).

## What was proved

`proof/QCore/ScalarCallsTyping.lean`, the same names now meaning the larger fragment:

| Theorem | Statement |
| --- | --- |
| `check_sound` | Adds: the derived `io` rows are closed under calls and admitted by every declared row. |
| `checked_program_is_sound`, `checked_program_is_total` | The five outcomes of the second slice, now for programs that print. |
| `undeclared_output_cannot_happen` | A run of a function whose row is there and does not list `io` leaves the output as it was, for any arguments and bounds. |
| `run_output` | Every run, checked or not, keeps the lines written before it and adds only numbers and texts that `render` gives a value of some type. |

The evaluator is `stuck` on a line that no row permits and on a value without the
rendering, so soundness says something about both. `a_forbidden_print_gets_stuck` and
`an_unprintable_value_gets_stuck` show it.

`proof/QCore/ScalarCallsOutput.lean` defines the texts:

| Theorem | Statement |
| --- | --- |
| `render_total`, `render_fits` | Exactly the values of a type have a text; `bool` has none in `hex`. |
| `render_dec_value` | The `dec` text of an integer is a minus sign if it is negative, then decimal digits that denote its magnitude. |
| `render_hex_value` | The `hex` text is `0x`, then as many digits as the type's width needs, denoting the value modulo that width. |

`proof/QCore/ScalarCallsPrinting.lean` defines `observe`, the outcome of a run and its
lines, which the vectors compare. `observe_never_stuck` and `observe_silent` carry the
theorems over. `output_is_ordered_and_kept` and `a_fault_loses_the_output` fix the order,
the lines before a raised error and the loss at a fault. `defective_prints_are_refused`
has one refused program per rule.

`proof/QCore/ScalarCallsAdmission.lean` holds for the larger fragment with the same
statements.

`print(EXPR);` is refused in a module that uses anything newer than `i32`. `printOk`
states that rule. It is part of the decision the vectors compare, and soundness does not
need it.

## How it is bound to Rust

`compiler/tests/scalar_calls_typing_vectors.rs` runs the new file
`scalar_calls_printing.vectors.json`. Lean decides each row as a theorem.

| Tables | Rows | Programs |
| --- | --- | --- |
| `texts` | 168 | every integer type and `bool`, both renderings, both limits and small values; every sink |
| `rows` | 100 | each printing statement, in the function or in a callee, under each row |
| `numbers` | 26 | `print(EXPR);` beside each newer construct |
| `named` | 42 | order, errors, faults, bounds and operand types |
| `random`, `edited` | 100, 120 | generated programs that print, and one edit away from one |

Outcomes: 316 returned, 50 raised, 20 faults, 169 refused, 1 with a wrong argument. 335
rows have output: 453 lines and 33 numbers.

For each row the test requires:

- `check_for_target` accepts what Lean accepts, and `invoke` ends the same way.
- `observe_values` gives the same numbers and lines, in order. The test adds the
  stream and the `[LEVEL] ` tag, which Lean leaves out.
- The rendered source lowers to the same `Program`, and the compiler accepts what Lean
  accepts. A closed entry publishes the same result and lines.

The source spells the operand of a line statement as a literal or a name only, so 13 rows
have no source. Of the other 543, 525 lower to the same program and 18 are refused while
reading, as Lean refuses them. The compiler decides 495, of which 206 are closed entries.

### Mutations

`scripts/mutations.py` applies one change at a time, restores the bytes and ends with a
green baseline. The log is [mutations.log](mutations.log).

| Group | Mutants |
| --- | --- |
| Rust, caught by the vectors | 18: the `io` row ignored, lost from a callee or not derived (5), the rules about newer forms and `bool` (4), order, level and loss of lines (4), texts (3), the reader and the published lines (2) |
| Lean definitions, caught by the vectors | 7 |
| Lean proofs that break | 6 |

## Findings

1. **No mismatch.** Rust and Lean agreed on every row at the first comparison.
2. **The numbers of `print(EXPR);` are not published.** The compiler publishes a closed
   entry's lines (`extern_observation`), but the numbers only reach
   `Observation::stdout`. They are therefore compared at the core only. This is the
   recorded behaviour of the route, not a change.
3. **A vector generator exhausted the host's memory.** The first version of
   `make_vectors.py` built a set over the whole range of `i64`. It now compares with the
   limits; it runs in under a second.

## What remains

`f32`, `f64` and the `partial_eq` and `partial_ord` rows. Their arithmetic, comparisons
and conversions need no new axiom and no claim about the target: `QCore.Ieee754Ops`
defines them on bit patterns, and `compiler/tests/float_ieee_vectors.rs` compares them
with the Rust kernel. This slice did not take them for want of these parts:

| Part | State |
| --- | --- |
| Arithmetic, negation, comparison, conversions | Defined (`arithBits`, `negBits`, `cmpBits`, `ofIntBits`, `convertBits`, `toIntBits`); not joined to the checker, the evaluator or the soundness proof |
| A literal's value at its type, and the refusal of one that overflows or underflows | No Lean definition of `parse_literal`; `Ieee754.round` is the rounding it needs |
| The `partial_eq` and `partial_ord` rows | `QCore.FloatTypes.Admitted` states them for a bare call graph, not for typed programs |
| `hex` text | No Lean definition |
| `dec` text | No Lean definition of the shortest-digit search; tracked as `W48-QR-FLOAT-RENDER-ROUNDTRIP-PROOF` |

Only the last part is hard. Floats without `dec` lines are a sound next slice. NaN
payloads are unspecified, so its vectors must compare a NaN as a NaN (`sameValue`).

Also outside, as before: contract blocks, the compiler's size limits, the lexer, the
parser and the emitted C. No native run of a vector program was made, so the C renderers
are not covered here.

## Proposed row text (not applied)

R04, replacing the sentences about the scalar-calls fragment:

> Type soundness is proved for the Lean checker and evaluator of a scalar-calls
> fragment (`QCore.ScalarCallsTyping`: integer types, `bool`, `unit` and records of
> them, lets, checked arithmetic, comparisons, conversions, calls,
> `throws<ArithmeticError>` with `?`, `match` and `raise`, field reads and writes with
> the `mut` row, recursion, and printing by `print`, line statements and `flush` with
> the `io` row). A function whose row does not list `io` writes nothing.
> `QCore.ScalarCallsAdmission` proves that a library the budget and measure rules admit
> never reaches the nesting bound. The Rust checker, evaluator and admission are
> compared with them on 2327 vectors, output included, not proved equal. `f32` and `f64`
> are outside the fragment. No type-checker soundness theorem covers any other source
> checker, and there is no whole-compiler refinement theorem.

The row's status does not move.

## Files

- `proof/QCore/ScalarCallsTyping.lean`, `proof/QCore/ScalarCallsAdmission.lean`: the
  statements, the `io` row and the output added.
- `proof/QCore/ScalarCallsOutput.lean`, `proof/QCore/ScalarCallsPrinting.lean`,
  `proof/AuditScalarCallsPrinting.lean`: new. `proof/AuditScalarCallsTyping.lean`: the
  new theorems.
- `proof/QCore/Vectors/ScalarCallsPrintingVectors.lean`, `proof/QCore.lean`: generated.
- `crates/qcore-core/tests/vectors/scalar_calls_printing.vectors.json`: new.
- `compiler/tests/scalar_calls_typing_vectors.rs`: decodes, renders and compares it.
- `docs/reports/scalar-calls-type-soundness-3/`.

Nothing under `crates/*/src` or `compiler/src` changed. Likely to conflict:
`proof/QCore.lean` and `docs/reports/INDEX.md`. Regenerate them.

## Gate

Scoped gate at `c46950f9f` against base `6db2669db`. The commit after it changes only this
section and the amendments' `measured_tip`. Logs are private, under `private/gate/`,
`private/gate.log`, `private/clippy.log`, `private/winclippy.log`, `private/lean35.log`
and `private/lean37.log`.

| Step | Exit | Result |
| --- | --- | --- |
| submodules | 0 | 1 checked out |
| `cargo fmt --all -- --check` | 0 | |
| `cargo clippy --all-targets -- -D warnings` | 0 | |
| Lean audits, 4.35.0 | 0 | 770 audits; this card adds 1 |
| Python suite | 0 | 939 tests, 0 skipped |
| Rust suite | 0 | 13055 passed, 0 failed, 28 ignored |
| two reevaluation probes | 0, 0 | |
| `qcore-core` and `qcore-compiler` Clippy with 1.100.0, host and `x86_64-pc-windows-msvc` | 0, 0 | |
| the scalar-calls modules and their 4 audits, 4.35.0 and 4.37.1 | 0, 0 | |

Not run: the native C of any vector program, the LLP64 fixture scan (no C fixture was
added), the provider gate, the full Fluent Bit audit, and the full or landing gate.
