# LITERAL-READER-THEOREM: integer literals from spelling to C

Row R07 ("signed decimal minimum literals"). Base `376d81b6d`. This card
discharges `LITERAL-READER-THEOREM` and its sibling `LITERAL-C-RENDERING`, both
registered by [CONF-SOURCE-TRACE-REFINEMENT](../conf-source-trace-refinement/README.md).

**Increment.** Lean now defines a reader from the text of a decimal literal to
its value. It proves that a text is accepted exactly when the number it spells is
in range. This holds for `i8` to `i64`, `u8` to `u64`, and `isize`/`usize` at
recorded widths 32 and 64. The signed minimum, written as a negated literal, is
included. A second module proves that the C constant written for the value denotes
that value, under a declared reading of C constants. The compiler's readers and
renderers are compared with both on shared vectors.

These are theorems about Lean definitions plus a measured comparison. They are not
a refinement of the Rust code. No compiler source, verdict, lock or existing pin
changed, and floating literals are outside.

## What was proved

`proof/QCore/LiteralReader.lean`:

| Theorem | Statement |
| --- | --- |
| `read_iff` | For any carrier, target, type and text: the reader returns `v` exactly when the text spells `v`, `v` is a value of the type, and the carrier can hold `v`. |
| `covered_read_iff`, `covered_refusal_iff` | Where the carrier holds the whole type, acceptance and refusal are the range rule itself. |
| `wide_reader_is_the_range_rule` | The instance for the compiler's `i128` readers, at every integer type and both widths. |
| `wide_reader_extrema` | Minimum and maximum are read; one below and one above are refused. |
| `i32_readers_are_the_range_rule` | The task and buffer routes' own `i32` readers follow the same rule. |
| `extern_argument_reader_iff` | The extern argument reader is the range rule cut at the largest `i64` (finding 1). |
| `spell_denotes`, `spelled_number_is_read_iff` | Every integer has a spelling, and it is accepted exactly when the integer is in range. |
| `denotes_unique` | A text spells at most one number. |
| `no_target_no_literal` | Without a recorded target no `isize`/`usize` literal is read. |

A spelling is an optional `-` and one or more ASCII digits. Its value is defined
by place value, separately from the reader. Leading zeros and `-0` are spellings,
as in the compiler. The *carrier* is the machine integer a site parses into; the
reader refuses at the first digit that overflows it, as Rust's `parse` does.

`proof/QCore/LiteralRendering.lean`:

| Theorem | Form | Statement |
| --- | --- | --- |
| `scalar_literal_denotes` | `scalar_types::c_literal` | the rendered expression has type `ty` and value `v`, at every integer type and width |
| `bool_literal_denotes` | the same, at `bool` | `true`/`false` are the `int` constants 1 and 0 |
| `source_i32_denotes` | `c_emit::c_i32` | value `v` at `int32_t`, `INT32_MIN` included |
| `task_i32_denotes`, `calls_i32_denotes` | the task route's and scalar-calls' `i32` | the same |
| `plain_i32_denotes` | `INT32_C(v)` | every `i32` except the minimum |
| `bare_denotes` | the undecorated number | every `v` above the `i64` minimum and up to its maximum |
| `plain_i32_minimum_has_no_reading`, `bare_i64_minimum_has_no_reading` | the last two forms | the minimum has no reading (findings 2 and 3) |
| `read_literal_is_rendered` | reader and `c_literal` together | an accepted text spells the value its C constant denotes |

**The declared C reading** is a definition in that file, not a validated C
semantics. One point goes beyond C11's words. `INT64_C(-5)` puts a sign inside a
macro whose argument should be an unsuffixed constant (7.20.4.1p2). The reading
takes the sign as applying to the suffixed constant, which is how implementations
define the macro.

## How it is bound to Rust

All in `compiler/tests/r07_signed_literal_routes.rs`, beside CONF-19's tests:

| Test | What it compares |
| --- | --- |
| `every_integer_site_decides_as_the_lean_reader` | 3380 site rows: the twelve integer positions CONF-19 pinned (S1, X1 to X3, T1 to T3, B1, B2, C1, E1, F1), ten types, both widths (F1 at the host's). Same decision, and an admitted literal appears in the emitted C as Lean renders the value. |
| `malformed_spellings_are_refused_at_every_integer_site` | nine texts that are no literal (`""`, `-`, `+1`, `1_0`, `0x1f`, ...) |
| `rendered_integer_literals_match_the_lean_text` | 213 rows: the text of all six forms, nine of them wrong texts |
| `the_host_compiler_reads_rendered_literals_as_lean_does` | 171 rows compiled and run with the host's Clang: value, and C type where the form fixes one. A measurement of one compiler (Unix only). |

`literal_reader.vectors.json` has 657 rows and `literal_rendering.vectors.json`
415; Lean decides every one. Each type has its minimum, maximum, one past each, the
same with leading zeros, `-0`, and values past `i64` and `i128`.

To reach unsigned types, the test's extern contracts and its FFI struct gained
unsigned entries. CONF-19's own cases and counts are unchanged.

Not bound: that the lexer makes one token of a run of digits, and that a site sees
`-` as its own token. Both were read from the code. The four literal routes V06
inventoried are covered only where they appear above (`c_i32`, the task operand);
the `i128` observation predicate keeps its earlier model. `task_mutex_c_emit`'s
`int32_literal` is not compared by a vector.

### Mutations

`scripts/mutations.py`; log in [mutations.log](mutations.log). All ten were caught: six wrong Rust readers or renderers by the tests
above, and four wrong Lean definitions by a proof that no longer holds. The baseline
is green.

## Findings

No reader or emitter was changed. All three are registered as follow-ups.

1. **Extern arguments stop at the largest `i64`** (`EXTERN-ARGUMENT-U64-RANGE`).
   `q_expect_u64(18446744073709551615);` is refused at `Q024`, "does not fit the
   model", though it is a value of the parameter's type. The same holds for 64-bit
   `usize`. This is the only mismatch with the range rule at a pinned site, and it
   is fail-closed.
2. **The `i64` minimum as an extern argument is written as a bare number**
   (`EXTERN-ARGUMENT-I64-MIN-RENDERING`). The emitted
   `q_expect_i64(-9223372036854775808)` uses a constant no signed type holds. Clang
   21 warns (`-Wimplicitly-unsigned-literal`) and reads it as unsigned.
3. **`INT32_C(-2147483648)`** (`INT32-C-MINIMUM-RENDERING`). Six emitters write the
   `i32` minimum this way. On this host the macro gives a `long`, so
   `print dec -2147483648;` on `source.std-io.v1` passes a `long` to `PRId32`.
   Clang 21 warns (`-Wformat`), and C11 leaves the call undefined.

`--1` is refused everywhere except at S1, whose operand is an expression: it is the
negation of `-1`, not a literal.

## Proposed row text (not applied)

R07 `remaining_boundary`, replacing "The Lean model above states the i32/i128 rule
only; CONF-19 adds no Lean.":

> For integers, QCore.LiteralReader proves that a decimal spelling is accepted
> exactly when its value is in range, at i8 to i64, u8 to u64 and isize/usize at
> recorded widths 32 and 64, and QCore.LiteralRendering proves that the rendered C
> constant denotes the value under a declared reading of C constants; the twelve
> integer positions are compared with them on 3380 site rows and 213 rendered rows,
> not proved equal (LITERAL-READER-THEOREM). Extern arguments past the largest i64
> are refused, and two C forms have no reading at their minimum
> (EXTERN-ARGUMENT-U64-RANGE, EXTERN-ARGUMENT-I64-MIN-RENDERING,
> INT32-C-MINIMUM-RENDERING). Float literals have no Lean model of their reading.

R07 `support.mechanized.note`, replacing "reduced model of the signed range rule
with decided examples at the i32 and i128 minimum; no parser or emitter
refinement.":

> integer literal reader and C constant rendering proved over spellings in Lean
> (AuditLiteralReader.lean) and compared with Rust by vectors; the i128 observation
> predicate keeps the reduced model; no parser or emitter refinement.

R07 `implemented_profile` could add u8, u16, u32, u64 and usize to its fixed-width
list, tested here at the same positions. `full_conformance` stays false.

## Files

- `proof/QCore/LiteralReader.lean`, `proof/QCore/LiteralRendering.lean`,
  `proof/AuditLiteralReader.lean`: definitions, proofs, axiom audit.
- `proof/QCore/Vectors/LiteralReaderVectors.lean`,
  `proof/QCore/Vectors/LiteralRenderingVectors.lean`, `proof/QCore.lean`: generated.
- `crates/qcore-core/tests/vectors/literal_reader.vectors.json`,
  `literal_rendering.vectors.json`: written by `scripts/make_vectors.py`.
- `compiler/tests/r07_signed_literal_routes.rs`: the Rust side.
- this directory; `docs/reports/INDEX.md` regenerated.

Likely to conflict: `proof/QCore.lean` and `docs/reports/INDEX.md`. Regenerate them.

## Gate

Scoped gate, `gate_scope.py --base 376d81b6d`, at the first complete commit. It
**exited 1**: Clippy refused one test helper with eight arguments. Every other step
passed. The helper lost two arguments (no change to what it checks), and the steps
that change reaches were rerun alone. The whole gate was not rerun.

| Step | Exit | Result |
| --- | --- | --- |
| submodules, `cargo fmt --check` | 0, 0 | |
| `cargo clippy --all-targets -- -D warnings` | 101 | `too_many_arguments` in the new test |
| the same, after the fix | 0 | |
| Lean audits | 0 | 745 audits; this card adds 1 |
| Python suite | 0 | 939 tests, 0 skipped |
| Rust suite | 0 | 12771 passed, 0 failed, 28 ignored |
| two reevaluation probes | 0, 0 | |
| `r07_signed_literal_routes`, after the fix | 0 | 8 passed |
| Windows-target Clippy on that test, after the fix | 0 | |
| LLP64 fixture scan | 0 | 0 counted |

Logs are private: `private/gate/`, `private/logs/clippy2.log`,
`private/logs/winclippy.log`, `private/logs/r07.log`.
