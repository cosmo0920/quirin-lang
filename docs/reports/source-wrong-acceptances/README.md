# SOURCE-WRONG-ACCEPTANCES: three programs the compiler should refuse

Row R07. Base `b21383924`. This card discharges `FUNCTION-TAIL-BLOCK-IS-DISCARDED`
(found by [AXIS-DECLARATION-GRAMMAR](../axis-declaration-grammar/README.md)),
`EXTERN-ERROR-ARM-VALUE-TYPE` and `EXTERN-ARGUMENT-NO-TARGET-RANGE` (found by
[INTEGER-LITERAL-EXTREMA](../integer-literal-extrema/README.md)).

**Increment.** The compiler now refuses three things it used to accept: a function
with a second body or with stray tokens around its body, a bound scalar of the
wrong type in an extern error arm, and an `isize` or `usize` extern literal that is
not a value at both target widths when no target is recorded. No refusal became an
acceptance, and no C emitted from a tracked program changed.

The Lean results are theorems about Lean definitions, compared with Rust on
vectors. They are not a refinement of the Rust code.

## 1. One body per function

`fn main() -> i32 effects { } { return 3; } { return 0; }` compiled and returned 0.
`SourceParser::function_body` took the last brace group before a declaration or the
end of the file. Everything before it counted as signature, and nothing read it.

It now reads forward from the `->`: one result type, then at most one `effects` and
one `contract` clause in either order, then the body. The end of the file or a
declaration must follow. Anything else is refused at its own span, with `Q000`.

- The rule is in the parser, so `parse_source_program`, `elaborate_source`, the
  driver and the contract loader all get it. Without an `effects` clause only the
  driver refused before (`Q020`).
- The swallowed function is covered: in
  `fn a() -> i32 { return 1; } axis fn main() …` the refusal points at `axis`.
- A second `effects` clause is refused too. The second row was dropped unread.
- `result_type_end` finds where one result type ends. It does not decide which
  types a function may return; each route still does. It reads every shape that
  tracked sources write, those that the routes refuse included.
- `alias …` and `[[quant #platform …]]` after a body were refused before and still are.

`QCore.FunctionTail` models the items after the `->`:

| Theorem | Statement |
| --- | --- |
| `reading_iff` | a tail is read with its body at `n` exactly when it is a type, one of the five clause lists, and a block, followed by nothing or a declaration |
| `blocks_before_the_body_are_clauses` | before the body there are as many blocks as clause words and no other token, so no block is discarded |
| `stray_after_body_is_refused`, `second_block_is_refused`, `stray_before_body_is_refused` | each is refused at its own index |

Premises: the lexer, the delimiter matching, and the extent of a result type.

`compiler/tests/function_tail.rs` compares the parser with Lean on 934 item lists:
every list of at most three items, and every single edit of the ten accepted forms.
A list is spelled with 14 result types and 8 stray tokens. The refusal's position is
compared, not only that there is one. Thirteen whole programs that dropped something, and three that must stay refused,
are refused by the parser and by the driver at the marked byte.

## 2. The error arm checks a bound scalar's type

With `let n = 300;`, `else q_close(move a, n) raise Failure` at a `u8` parameter was
admitted, and C passed 44. The success path's check is now
`ValueTyping::bound_argument`, and both paths call it. The refusal is the success
path's: `Q024`, naming both types.

`QCore.ScalarPositions.boundArgumentAdmitted` is the rule;
`bound_argument_fits_the_parameter` says that an admitted value is a value of the
parameter's type. All 121 pairs of integer types and `bool` are compared with Lean,
each in a call and in an error arm. The 48 pairs with a float are tested in Rust
only, because the Lean table has no float type.

## 3. A target-width literal with no recorded target

Choice: **admit a literal only if it is a value of the type at both 32 and 64
bits.** Refusing every such literal, as declared outcomes do, would refuse the
fixtures that pass small sizes such as `8`. The message says what is wrong:

| Literal, no target | Before | After |
| --- | --- | --- |
| `8` at `usize`, `-5` at `isize` | admitted | admitted |
| `-5` at `usize` | **admitted** | `Q024`, "`-5` is not a value of `usize`" |
| `4294967296` at `usize`, `2147483648` at `isize` | **admitted** | `Q024`, a recorded target is required |

`extern_argument_without_target_is_every_target` proves that a literal is admitted
without a target exactly when every target admits it, with the same value.
`extern_argument_without_target_is_the_32_bit_rule` proves this is the 32-bit range.
The vectors have ten rows for each of the two types without a target.

## What moves

**Tracked programs.** Every tracked `.qr` was emitted with the base and the new
binary (`integer-literal-extrema/scripts/emission_corpus.py`): 516 programs, 1463
runs, 207 programs emitted. All 434 emissions are byte-identical. One program moves,
and it was refused before:

| Program | Before | After |
| --- | --- | --- |
| `docs/reports/resource-boundaries-integration/review-probes/qcore-resource-header-bypass.qr` | `Q020` at 19:1 | `Q000` at 19:42, at the stray `use zero` |

**Test programs.** The parser was instrumented (not committed) to save every text it
read while the tests of the six compiler crates ran at the base. One contract test
(`production_symbolic_adoption`) was stopped, so its texts may be missing. The 61,981
texts were parsed and compiled, with default options and no contracts, by both
versions: with no target and with a 64-bit target. Four differ, all refused by the
driver before and after:

| Test | Text | Before | After |
| --- | --- | --- | --- |
| `resource_helper_functions` | `effects { … } use zero` | `Q020` | `Q000` |
| `resource_helper_functions` | two `effects` clauses | `Q020` | `Q000` |
| `task_mutex_route` | `requires true` before the body | `Q600` | `Q000` |
| `task_mutex_route` | `ensures true` before the body | `Q600` | `Q000` |

The parser alone accepted those four. That census has no extern contracts, so sections 2
and 3 rest on the test suite, where no pin or lock moved.

## Mutations

`scripts/mutations.py`, log in [mutations.log](mutations.log): 15 mutations, 11 in Rust and 4 in
Lean, all caught, and both baselines are green. One Rust mutation, a body that anything
may follow, survived the first run: the parser's main loop refuses the same tokens at
the same place, except items of contract modules. Three controls for those were added,
and it is caught since.

## Findings left open

1. `FUNCTION-NAME-TAIL-IS-DISCARDED`: tokens between a function's name and its `(`
   are dropped the same way. `fn main 7 7 () -> i32 …` and `fn main<T>() -> i32 …`
   compile, and so does `unsafe extern fn q_f 7 (x: i32) -> unit;`. It is outside the
   three follow-ups, so it is registered and not fixed.

Stray tokens in an `extern fn`'s result type are refused already (`Q033`), and so are
those after a contract block (the loader refuses the suffix) and in a closure's result
type (`Q020`).

## Proposed row text (not applied)

R07 `remaining_boundary`, replacing the sentence "With no recorded target an
isize/usize argument is bounded by i64 only (EXTERN-ARGUMENT-NO-TARGET-RANGE), and a
bound scalar's type is not checked in an error arm (EXTERN-ERROR-ARM-VALUE-TYPE).":

> With no recorded target an isize/usize argument literal is admitted only if it is a
> value at both 32 and 64 bits, which QCore.LiteralReader proves is what every
> recorded target admits, and a bound scalar is passed at its own type only, in calls
> and in error arms (SOURCE-WRONG-ACCEPTANCES).

`full_conformance` stays false.

## Files

- `crates/qcore-frontend/src/frontend.rs`; `crates/qcore-core/src/extern_call.rs`,
  `scalar_types.rs`.
- `proof/QCore/FunctionTail.lean`, `ScalarPositions.lean`, `LiteralReader.lean`, their
  audits and generated vector modules; `function_tail`, `scalar_positions` and
  `literal_reader` vectors, written by `scripts/make_vectors.py`.
- `compiler/tests/function_tail.rs` (new), `r07_signed_literal_routes.rs`,
  `axis_declaration_grammar_vectors.rs` (a comment).
- The language spec (declaration list, `Q024`) and the implemented grammars.

Likely to conflict: `proof/QCore.lean` and `docs/reports/INDEX.md`
(regenerate them), and `frontend.rs`.

## Gate

`gate_scope.py --base b21383924` at `79aa3e76d`. All eight steps passed.

| Step | Exit | Result |
| --- | --- | --- |
| submodules, `cargo fmt --check`, Clippy | 0, 0, 0 | |
| Lean | 0 | 765 audits |
| Python suite | 0 | 939 tests, 0 skipped |
| Rust suite | 0 | 13007 passed, 0 failed, 28 ignored |
| two reevaluation probes | 0, 0 | |

Outside the gate, Clippy 1.100.0 on `qcore-core`, `qcore-frontend` and
`qcore-compiler` passed for `x86_64-unknown-linux-gnu` and `x86_64-pc-windows-msvc`.
Not run: the full gate, the provider workspace's tests, and any test on Windows or
macOS. The three fix commits were gated together, not one by one. Logs are private:
`private/gate/`, `private/logs/`.
