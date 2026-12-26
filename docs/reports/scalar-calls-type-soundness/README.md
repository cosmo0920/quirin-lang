# SCALAR-CALLS-TYPE-SOUNDNESS: type soundness for a scalar-calls fragment

Row R04. Base `376d81b6d`.

**Increment.** Lean now has a checker, a typing relation and an evaluator for a
fragment of `source.scalar-calls.v1`. It proves that every call of an accepted
program returns a value of its declared result type, raises a named arithmetic
error, or reaches the step or call bound. It is never stuck. The Rust checker
and evaluator are compared with these definitions on 798 programs, 439 of them
refused.

The theorem is about the Lean definitions. That the Rust functions compute them
is a premise, tested on those programs and not proved. No compiler behaviour,
verdict, digest, lock or matrix row changed.

## The fragment

- **Types:** `bool`, `i8` to `i64`, `u8` to `u64`, `isize` and `usize` (under a
  recorded width), and `unit` as a result.
- **Statements:** `let` with or without a type annotation, a discarded call, and
  one final `return`.
- **Expressions:** integer and `bool` literals, locals and parameters, unary
  minus, `+ - * / %`, the six comparisons, `EXPR as TYPE`, and direct calls.
- **Modules:** 1 to 256 functions, in any order, called or not. The call graph
  is acyclic and no call chain has more than 64 functions.

### Outside the fragment

| Construct | Note |
| --- | --- |
| `throws<ArithmeticError>`, `?`, `match`, `raise` | used only as a test instrument, see below |
| `print(…)`, `print dec\|hex`, `log`, `flush`, and the `io` row | |
| `f32`, `f64`, and the `partial_eq` and `partial_ord` rows | |
| records, field reads and writes, and the `mut` row | |
| recursion | Lean's `check` refuses every cycle; the compiler admits some under the rules `QCore.ScalarCallRecursion` models |
| explicit `effects` rows and contract blocks | |
| the compiler's size limits: 16384 nodes and tokens, syntax depth 64 | the Lean checker has none, so it accepts deeper programs than Rust does |
| the lexer, the parser and the emitted C | |

## What was proved

`proof/QCore/ScalarCallsTyping.lean`:

| Theorem | Statement |
| --- | --- |
| `check_sound` | If `check t p = some tp`, every function of `tp` satisfies the typing relation `HasTy`/`BodyTyped`, signatures are the declared ones, and no function reaches a call cycle. |
| `checked_program_is_sound` | For an accepted program, any function of it, any arguments of its parameter types and any step and call bounds: the run returns a value of the declared result type, or ends in `fault e` with `e` a named `ArithError`, or reaches a bound that was set. |
| `checked_program_is_total` | Without bounds, only the first two outcomes remain. |
| `arithmetic_fault_is_genuine` | A fault of a typed operation means a zero divisor, an exact result outside the type, or `MIN / -1` or `MIN % -1`. |
| `decideCase_never_stuck` | The function the vectors compare never answers `stuck` or `depth`. |
| `untyped_terms_get_stuck` | The evaluator does get stuck on terms the checker does not produce, so the statement is not vacuous. |
| `recursion_reaches_the_nesting_bound` | Without the call-graph rule the statement is false. |

Values carry their type in Lean and are bare numbers in Rust. The Lean evaluator
is therefore stricter: it stops as `stuck` where Rust would compute with a
number of the wrong type.

`QCore.ScalarTypes`, `QCore.ScalarTypedErrors` and the bounds of
`QCore.ScalarCallRecursion` are reused unchanged. The evaluation relation in
`QCore.ScalarCalls` is not: it covers `i32` and `unit` only and has no outcome
for a refusal or a stuck state. No theorem relates it to the new evaluator.

## How it is bound to Rust

`crates/qcore-core/tests/vectors/scalar_calls_typing.vectors.json` has 798 rows
from the deterministic `scripts/make_vectors.py`:

| Rows | Programs |
| --- | --- |
| 340 | every expression with at most one operator over five operands, returned at four types |
| 100 | each operation at each integer type, one boundary fault and one success |
| 100 | a conversion between each two integer types, at a boundary value |
| 80 | generated programs of 2 to 4 functions, half returning and half raising |
| 80 | one edit away from a generated program, 60 of them refused |
| 58 | named boundaries |

Outcomes: 439 refused, 190 returned, 166 raised (68 overflow, 31 division by
zero, 67 out of range) and 3 with wrong arguments. Lean decides every row as a
theorem. `compiler/tests/scalar_calls_typing_vectors.rs` checks each row three
ways:

1. `check_for_target` accepts what Lean accepts, and `invoke` ends as Lean says.
2. The refusal text of an operation is "overflow or division by zero", so it
   does not say which happened. A copy of the program in which every function
   throws and every call uses `?` must raise the exact variant Lean names.
3. The row is rendered to source. It must lower to the same `Program`, and the
   whole compiler must accept or refuse it as Lean does, with code
   `Q013` (an unbound name) or `Q020`.

Of the 797 rows with a function, 784 lower to the same program and 13 are refused
while reading (an unbound name or callee, a `unit` parameter or local). The
route's selector takes 796, and 45 of those are closed entries whose published
value is compared too.

Three more tests fix the edges: call chains of 64 and 65 functions, the step and
call bounds, and recursion. The numbers 100000 (steps and calls) are not
compared with Lean, because deciding such a run in the kernel is too slow.

### Mutations

`scripts/mutations.py` applies one change at a time, restores the bytes and ends
with a green baseline. The log is [mutations.log](mutations.log).

| Mutation | Side | What failed |
| --- | --- | --- |
| `as` converts from `bool` | Rust checker | 2 rows |
| a returned local of the wrong type (both guards dropped) | Rust checker | 18 rows |
| `bool` arithmetic (both guards dropped) | Rust checker | 1 row |
| too few arguments | Rust checker | 1 row |
| a literal outside its type | Rust checker | 4 rows |
| an ordering of `bool` | Rust checker | 2 rows |
| a `unit` local | Rust checker | 1 row |
| a constant fault | Rust checker | 4 rows |
| operands swapped | Rust evaluator | 83 rows |
| a conversion without a range check | Rust evaluator | 67 rows |
| `bool` counts as an integer | Lean checker | 7 vector theorems |
| a literal `let` defaults to `i64` | Lean checker | 3 vector theorems |
| constants are not folded | Lean checker | 2 vector theorems |
| operands swapped | Lean evaluator | 11 vector theorems |
| no literal range, no local type, no result type (3 mutants) | Lean checker | the soundness proof |

All 17 were caught. Two earlier mutants survived, and the log keeps them: each
dropped one of two guards that refuse the same programs (finding 2).

## Findings

1. **No mismatch.** The Rust checker and evaluator agree with Lean on every row.
2. **Some checks are redundant.** `synth` and `elab` in `scalar_calls.rs` both
   refuse `bool` arithmetic and a local of the wrong type. Dropping either one
   alone changes no row. This is defence in depth, not a defect.
3. **The refusal text is ambiguous.** An operation in a function without
   `throws` refuses with "overflow or division by zero", so a reader cannot tell
   which. The `throws` path names the variant.
4. **The checker is wider than the grammar.** The Rust and Lean checkers take any
   discarded expression; the parser admits only a call there.

## Proposed row text (not applied)

R04, replacing "No type-checker soundness or whole-compiler refinement theorem.":

> Type soundness is proved for the Lean checker and evaluator of one
> scalar-calls fragment (`QCore.ScalarCallsTyping`: integer types, `bool` and
> `unit`, lets, checked arithmetic, comparisons, conversions and direct acyclic
> calls), and the Rust checker and evaluator are compared with them on 798
> vectors, not proved equal. No type-checker soundness theorem covers a
> construct outside that fragment or any other source checker, and there is no
> whole-compiler refinement theorem.

The row's status does not move.

## Files

- `proof/QCore/ScalarCallsTyping.lean`, `proof/AuditScalarCallsTyping.lean`.
- `proof/QCore/Vectors/ScalarCallsTypingVectors.lean`, `proof/QCore.lean`: generated.
- `crates/qcore-core/tests/vectors/scalar_calls_typing.vectors.json`.
- `compiler/tests/scalar_calls_typing_vectors.rs`.
- `docs/reports/scalar-calls-type-soundness/`.

Likely to conflict: `proof/QCore.lean` and `docs/reports/INDEX.md`. Regenerate them.

## Gate

Scoped gate at `820bde1c5` against base `376d81b6d`. The commit after it changes
only this section and the amendments' `measured_tip`. Logs are private, under
`private/gate/`, `private/gate.log` and `private/winclippy.log`.

| Step | Exit | Result |
| --- | --- | --- |
| submodules | 0 | 1 checked out |
| `cargo fmt --check` | 0 | |
| `cargo clippy --all-targets -- -D warnings` | 0 | |
| Lean audits | 0 | 745 audits; this card adds 1 |
| Python suite | 0 | 939 tests, 0 skipped |
| Rust suite | 0 | 12772 passed, 0 failed, 28 ignored |
| two reevaluation probes | 0, 0 | |
| Windows-target Clippy (`x86_64-pc-windows-msvc`, the new test) | 0 | |

Not run: the native C of any vector program, the LLP64 fixture scan (no C fixture
was added), and the full or landing gate.
