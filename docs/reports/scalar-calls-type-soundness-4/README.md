# SCALAR-CALLS-TYPE-SOUNDNESS, fourth slice: `f32`, `f64` and the comparison effects

Row R04. Base `7745d77e0`. The earlier slices are
[scalar-calls-type-soundness](../scalar-calls-type-soundness/README.md),
[scalar-calls-type-soundness-2](../scalar-calls-type-soundness-2/README.md) and
[scalar-calls-type-soundness-3](../scalar-calls-type-soundness-3/README.md).

**Increment.** The checker, the typing relation, the evaluator and the soundness
theorem of `QCore.ScalarCallsTyping` now also cover `f32` and `f64`: literals,
arithmetic, negation, comparisons under the `partial_eq` and `partial_ord` rows,
conversions and the `hex` text. An accepted program with floats never gets stuck, and no
function reaches a float comparison whose effect its row omits. A literal is the nearest
value of its type, and is refused exactly when it overflows or underflows. The Rust
checker, evaluator and compiler are compared with these definitions on 1060 more
programs, a NaN as a NaN, and the admission rules on 8. The 2327 earlier rows are
unchanged.

A `dec` line of a float is the one form of `source.scalar-calls.v1` that stays outside.
The Lean decision names it `outside`, not `refused`; the compiler accepts it.

The theorems are about the Lean definitions. That the Rust functions compute them is a
premise, tested on those programs and not proved. No compiler behaviour, verdict,
digest, lock or matrix row changed.

## What was proved

`proof/QCore/ScalarCallsTyping.lean`, the same names now meaning the larger fragment:

| Theorem | Statement |
| --- | --- |
| `check_sound` | Adds: the derived comparison effects are closed under calls and admitted by every declared row. |
| `checked_program_is_sound`, `checked_program_is_total` | The outcomes of the third slice, now for programs with floats. |
| `undeclared_comparison_cannot_happen` | Nothing a function of an accepted program reaches compares floats with an effect the function's row omits. An absent row omits both. |

The evaluator is `stuck` on a float comparison that the row of the running function or of
one of its callers omits, and on a `dec` line of a float, so soundness says something
about both. `a_forbidden_comparison_gets_stuck` shows it.

`proof/QCore/ScalarCallsFloats.lean` joins `QCore.Ieee754Ops` to the scalar types:

| Theorem | Statement |
| --- | --- |
| `arith_fits`, `negate_fits`, `convert_fits` | A result is a value of its type. |
| `floats_never_fault`, `convert_fault` | No float operation faults. Only a conversion to an integer does, with `OutOfRange`. |
| `compare_total`, `render_total` | Every float comparison has an answer, and every float value a `hex` text. |
| `nan_is_not_observed` | Operands that are the same value, two NaNs included, give the same arithmetic result, comparison, conversion and text, and negations that are the same value. |

`nan_is_not_observed` is about one operation. The matching statement about whole
programs is not proved.

`proof/QCore/FloatText.lean` defines what a literal denotes and the `hex` text:

| Theorem | Statement |
| --- | --- |
| `readLiteral_spelled` | `WHOLE.FRACTION`, with or without an exponent, denotes its digits times that power of ten. |
| `literalBits_nearest` | An accepted literal is the nearest value of the type, ties to even, rounded once. |
| `literalBits_overflows_iff`, `literalBits_underflows_iff` | The two refusals: exactly a number at or past the largest finite value plus half a unit, and exactly a nonzero number of at most half the least subnormal. |
| `hexText_value`, `hexText_exponent` | The digits and the exponent of a finite nonzero value's text denote that value exactly. |

`proof/QCore/ScalarCallsFloatPrograms.lean` defines `observeFloats`, which the vectors
compare. `canonical_eq_iff` states that it identifies two values exactly when they are
equal or both NaN. `accepted_is_admitted` derives `QCore.FloatTypes.Admitted`, the effect
rule stated earlier for a bare call graph, from acceptance. `check_is_a_restriction`
shows that leaving `dec` lines out only refuses more. `defective_floats_are_refused` has
one refused program per rule.

`proof/QCore/ScalarCallsAdmission.lean` holds for the larger fragment with the same
statements. A float parameter is no termination measure.

## How it is bound to Rust

`compiler/tests/scalar_calls_typing_vectors.rs` runs the new file
`scalar_calls_floats.vectors.json`. Lean decides each row as a theorem. The expected
values come from a third source, `scripts/float_model.py`, which rounds exact fractions
and uses no floating-point arithmetic of the host.

| Tables | Rows | Programs |
| --- | --- | --- |
| `literals` | 104 | spellings, ties, both limits, both refusals, at each type and by default |
| `texts` | 52 | `hex` of every kind of value; `dec` lines |
| `operations` | 238 | arithmetic and negation over chosen pairs |
| `comparisons` | 120 | the six comparisons over chosen pairs, NaN and both zeros included |
| `conversions` | 177 | to, from and between floats, at the limits of each integer type |
| `effects` | 80 | a comparison, own or a callee's, under each row |
| `named` | 59 | typing rules, records, errors, recursion, `print(EXPR);` beside floats |
| `random`, `edited` | 110, 120 | generated programs, and one edit away from one |
| `admissions` | 8 | recursive libraries with a float beside the measure |

No range of a type is enumerated: values are chosen or sampled.

Outcomes of the 1060 runs: 759 returned, 36 raised, 57 faults, 193 refused, 13 outside
and 2 with a wrong argument. For each row the test requires:

- `check_for_target` accepts what Lean accepts, and `invoke` ends the same way, each NaN
  replaced by the quiet one. Without that replacement 48 rows differ on this host.
- The numbers and lines are the same, in order.
- The rendered source lowers to the same `Program`, and the compiler accepts what Lean
  accepts. 1054 rows have a source; 1038 lower to the same program and the others are
  refused while reading, as Lean refuses them. The compiler decides 1001, of which 12 are
  closed entries.
- For a row outside the fragment, only that Rust accepts the program.

### Mutations

`scripts/mutations.py` applies one change at a time, restores the bytes and ends with a
green baseline. The log is [mutations.log](mutations.log).

| Group | Mutants |
| --- | --- |
| Rust, caught by the vectors | 21: NaN (3), operations (4), literals and their types (6), the comparison effects (5), `hex` text (3) |
| Lean definitions, caught by the vectors | 13 |
| Lean proofs that break | 8 |

`a_nan_is_compared_by_its_bits` is the NaN mutation the entry asked for, in Rust, and
`lean_compares_a_nan_by_its_bits` in Lean. `nan_payload_is_observed` breaks the proof of
`nan_is_not_observed`.

## Findings

1. **No mismatch of a rule.** The first comparison differed on 9 rows, all from the
   vectors: an integer spelling used as a float literal, statements the source grammar
   cannot start with, a cycle without a measure, and closed entries that return a float.
   Those rows were rewritten or are compared at the core only.
2. **The source grammar is narrower than the core.** An expression statement cannot start
   with a sign or a float literal, and a line operand is an integer literal or a name. So
   6 rows have no source. This is recorded behaviour, not a change.

## What remains

Only the `dec` text of a float. It needs the shortest-digit search, tracked as
`W48-QR-FLOAT-RENDER-ROUNDTRIP-PROOF`. `checkWith true` already states the checker's
decision with those lines let in; the missing part is their text in `render`.

Also outside, as before: contract blocks, the compiler's size limits, the lexer, the
parser and the emitted C. No native run of a vector program was made.

## Proposed row text (not applied)

R04, replacing the sentences about the scalar-calls fragment:

> Type soundness is proved for the Lean checker and evaluator of a scalar-calls
> fragment (`QCore.ScalarCallsTyping`: integer types, `f32`, `f64`, `bool`, `unit` and
> records of them, lets, arithmetic, comparisons with the `partial_eq` and `partial_ord`
> rows, conversions, calls, `throws<ArithmeticError>` with `?`, `match` and `raise`,
> field reads and writes with the `mut` row, recursion, and printing with the `io` row).
> A `dec` line of a float is the one form of the profile outside it. A float literal is
> proved to be the nearest value of its type, with exact overflow and underflow
> refusals. The Rust checker, evaluator and admission are compared with the Lean ones on
> 3395 vectors, output included and a NaN as a NaN, not proved equal. No type-checker
> soundness theorem covers any other source checker, and there is no whole-compiler
> refinement theorem.

The row's status does not move.

## Files

- `proof/QCore/FloatText.lean`, `proof/QCore/ScalarCallsFloats.lean`,
  `proof/QCore/ScalarCallsFloatPrograms.lean`, `proof/AuditScalarCallsFloatPrograms.lean`:
  new.
- `proof/QCore/ScalarCallsTyping.lean`, `proof/QCore/ScalarCallsAdmission.lean` and their
  audits: floats and the comparison effects added.
- `proof/QCore/Vectors/ScalarCallsFloatProgramsVectors.lean`, `proof/QCore.lean`:
  generated.
- `crates/qcore-core/tests/vectors/scalar_calls_floats.vectors.json`: new.
- `compiler/tests/scalar_calls_typing_vectors.rs`: decodes, renders and compares it.
- `docs/reports/scalar-calls-type-soundness-4/`.

Nothing under `crates/*/src` or `compiler/src` changed. Likely to conflict:
`proof/QCore.lean` and `docs/reports/INDEX.md`. Regenerate them. The new audit file
changes `lean_audits` and `lean_audit_files` in the matrix; the amendments schema has no
field for them, so they are regenerated at landing.

## Gate

Scoped gate at `86fc44968` against base `7745d77e0`. The commit after it changes only this
section and the amendments' `measured_tip`. Logs are private, under `private/gate/`,
`private/gate.log`, `private/clippy.log`, `private/winclippy.log` and
`private/lean37.log`.

| Step | Exit | Result |
| --- | --- | --- |
| submodules | 0 | 1 checked out |
| `cargo fmt --all -- --check` | 0 | |
| `cargo clippy --all-targets -- -D warnings` | 0 | |
| Lean audits, 4.35.0 | 0 | 777 audits; this card adds 1 |
| Python suite | 0 | 939 tests, 0 skipped |
| Rust suite | 0 | 13181 passed, 0 failed, 28 ignored |
| two reevaluation probes | 0, 0 | |
| `qcore-core` and `qcore-compiler` Clippy with 1.100.0, host and `x86_64-pc-windows-msvc` | 0, 0 | |
| the scalar-calls modules and their 5 audits, Lean 4.37.1 | 0 | no warning |

The mutations ran on `186fcc41d`. The commit after it removed one unreachable arm from
the test file, which Clippy refused, and changed no comparison.

Not run: the native C of any vector program, the LLP64 fixture scan (no C fixture was
added), the provider gate, the full Fluent Bit audit, and the full or landing gate.
