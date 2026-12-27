# INTEGER-LITERAL-EXTREMA: integer literals at the ends of their types

Row R07 ("signed decimal minimum literals"). Base `93f777dc8`. This card discharges
the three follow-ups that
[LITERAL-READER-THEOREM](../literal-reader-theorem/README.md) registered:
`EXTERN-ARGUMENT-U64-RANGE`, `EXTERN-ARGUMENT-I64-MIN-RENDERING` and
`INT32-C-MINIMUM-RENDERING`.

**Increment.** An integer literal argument of an extern call is now accepted exactly
when it is a value of the declared parameter type, `u64` and 64-bit `usize` included.
The `i64` minimum, values past the largest `i64`, and the `i32` minimum are written in
C forms that have the right type and value on LP64 and LLP64. Every other constant
keeps its bytes. Checking the argument path also found integer literals that were
never range-checked, in an extern error arm; they are now.

The Lean results are theorems about Lean definitions, compared with Rust on vectors.
They are not a refinement of the Rust code. The native runs are measurements of one
host's Clang.

## What changed

### Extern arguments past the largest `i64`

`source_extern.rs` read an argument as `i64`. It now uses the route's `i128` reader,
`wide_signed_integer`, and `ExternArgument::Data` holds an `i128`. The range check
moved into one function, `ValueTyping::integer_argument` in `extern_call.rs`.

Consumers of the argument, each checked:

| Consumer | Result |
| --- | --- |
| success-path range check | compared at `i128`, as before |
| error-arm check | had none; now the same function (see below) |
| observation (`d:VALUE`) | prints the number; tested at every type |
| C rendering | next section |
| certificate, value namespace, custody, effects | never read the number |

No contract predicate reads an argument's value on this route.

One case is not the range rule. With **no recorded target**, `isize` and `usize` have
no range. The literal is passed on unchecked as before, still only within `i64`;
past it the refusal stays Q024. `EXTERN-ARGUMENT-NO-TARGET-RANGE` tracks this.

One past either end is refused at Q024, as before. For `u64`, `i64` and the 64-bit
target types the message changes from "does not fit the model" to "is not a value of
`u64`", which every other type already had.

### The `i64` minimum as an argument

`extern_c_emit.rs` `integer_argument` writes `INT64_MIN` at the minimum and
`UINT64_C(v)` past the largest `i64`. Everything between stays the bare number.
The follow-up proposed `scalar_types::c_literal` for all arguments. That would have
changed every emitted argument, so it was not used.

### The `i32` minimum

`scalar_types::c_i32_constant` returns `INT32_MIN` at the minimum and `INT32_C(v)`
elsewhere. It is `task_mutex_c_emit`'s correct private helper, moved and shared.
`c_emit::c_i32` could not be the shared form, because it writes `(-INT32_C(7))` for
`-7` and would have moved bytes.

It is used by `std_io`, `std_buffer`, `std_string`, `std_socket`, `resource_calls`,
`task_mutex` and `extern` (the last for `let n = LITERAL;`). `mutex_c_emit` was
checked and writes no source `i32`. Constants that cannot be negative (extents, loop
counts, received bytes) were left alone.

`resource_calls` and `task_mutex` read no negative literal from source, so their
minimum is reachable only through the checked model.

## What moves

**Emitted C.** `scripts/emission_corpus.py` emits every tracked `.qr` with the base and
the new binary: 516 programs, 1458 runs (plain, with a recorded target, and with the
contracts beside the program). 207 programs are emitted in at least one run. All 434
emissions and all 1024 refusals, messages included, are identical. **No tracked
program moves**, and no digest pin or lock moved.
The comparison can see a move: with extra parentheses in `c_i32_constant`, 131 runs
differ.

A program outside the corpus moves only if it writes one of the values above.

**Verdicts.**

| Case | Before | After | Reason |
| --- | --- | --- | --- |
| `u64` or 64-bit `usize` argument, `2^63` to `2^64-1` | Q024 | admitted | a value of the type; proved and run |
| error-arm argument outside its type (`300` or `-1` at `u8`, `2` at `bool`, `-5` at `usize` with a target) | **admitted** | Q024 | unfounded: C converted it silently |
| integer literal at an `f64` or `f32` parameter in an error arm | **admitted** | Q024 | the success path already refused it |

The two lower rows are a wrong acceptance found by this card. Leaving them would have
let the wider reader pass even larger numbers there. No tracked program has either.

## Lean

`proof/QCore/LiteralReader.lean`: `Reader.externArgument`, with the two theorems that
stated its cut at the largest `i64`, is gone. `externArgumentAt` replaces it.

| Theorem | Statement |
| --- | --- |
| `extern_argument_is_the_range_rule` | under a recorded width, at every type including `bool`, a literal is read as `v` exactly when it spells `v` and `v` is in range |
| `extern_argument_is_the_wide_reader` | it equals the other `i128` sites' reader |
| `extern_argument_extrema` | both ends read, one past each refused |
| `extern_argument_without_target` | without a target, `isize`/`usize` take exactly what an `i64` holds |

`proof/QCore/LiteralRendering.lean`: the forms `sharedI32` and `externArgument`.

| Theorem | Statement |
| --- | --- |
| `shared_i32_denotes` | type `int32_t` and value `v` at every `i32`, minimum included |
| `extern_argument_denotes`, `extern_argument_at_its_parameter` | the expression has value `v`, and converted to the parameter's type it is `v` |
| `shared_i32_keeps_its_text`, `extern_argument_keeps_its_text` | away from the new cases the text is the old one |
| `read_extern_argument_is_rendered` | what the reader accepts is what the callee's parameter receives |

`plain_i32_minimum_has_no_reading` and `bare_i64_minimum_has_no_reading` stay. They
say why the cases are needed. No `sorry`, no project axiom.

## Tests

`compiler/tests/r07_signed_literal_routes.rs`: X1's exceptions (its own reader, form
and refusal message) are deleted, and the direct `INT32_C` and bare-argument forms with
them. X5, the error arm, is a new position. 3674 site rows, 291 text rows, and 104 new
rows for `bool` and for no recorded target.

`compiler/tests/integer_literal_extrema.rs`, new. Everything is built with
`-Wall -Wextra -Werror -pedantic` and UBSan, then run.

| Test | Coverage |
| --- | --- |
| every printing route | five routes at the minimum, minimum + 1, -7, maximum - 1, maximum |
| resource calls, task mutex | the same values, through the checked model |
| every extern argument type | `bool` and ten integer types, both ends and one inside each; the callee prints what it got |
| the former forms | put back, the same flags refuse them (`-Wformat`, `-Wimplicitly-unsigned-literal`) |
| other data models | types only, not run: x86-64 and i686 for Windows (MSVC) and Linux |

### Mutations

`scripts/mutations.py`, log in [mutations.log](mutations.log). All 21 were
caught: 16 in Rust, by the tests above, and 5 in Lean, by a proof that no longer holds.
Both baselines are green.

## Findings left open

1. `EXTERN-ERROR-ARM-VALUE-TYPE`: a bound `i32` holding 300 is admitted at a `u8`
   parameter in an error arm. A wrong acceptance, older than this card.
2. `EXTERN-ARGUMENT-NO-TARGET-RANGE`: described above.
3. `RESOURCE-CALLS-UNUSED-LOAD-WERROR`: a resource-call program that loads no byte
   does not build with `-Werror`.

`source.rc.v1` checks `isize` and `usize` literals against 32 bits even when a 64-bit
target is recorded. Its code says this is deliberate, and it only refuses, so no
follow-up is registered.

## Proposed row text (not applied)

R07 `remaining_boundary`, replacing the sentence from "the twelve integer positions are
compared" to "INT32-C-MINIMUM-RENDERING).":

> the thirteen integer positions are compared with them on 3674 site rows and 291
> rendered rows, not proved equal (LITERAL-READER-THEOREM, INTEGER-LITERAL-EXTREMA).
> Extern arguments follow the range rule of their parameter's type in calls and error
> arms, and the i32 and i64 minima are written in forms with a reading, built with
> -Werror and run at both extremes (INTEGER-LITERAL-EXTREMA). With no recorded target
> an isize/usize argument is bounded by i64 only (EXTERN-ARGUMENT-NO-TARGET-RANGE), and
> a bound scalar's type is not checked in an error arm (EXTERN-ERROR-ARM-VALUE-TYPE).

`support.source.test_stage` could add
`-p qcore-compiler --test integer_literal_extrema`. `full_conformance` stays false.

## Files

- `crates/qcore-core/src/`: `scalar_types.rs`, `extern_call.rs`, and the `_c_emit.rs`
  files of extern, std_io, std_buffer, std_string, std_socket, resource_calls and
  task_mutex; `crates/qcore-frontend/src/source_extern.rs`.
- `proof/QCore/LiteralReader.lean`, `LiteralRendering.lean`, their two vector modules,
  `proof/AuditLiteralReader.lean`; `literal_reader.vectors.json` and
  `literal_rendering.vectors.json`, written by `scripts/make_vectors.py`.
- the two test files above; this directory; `docs/reports/INDEX.md` regenerated.

Likely to conflict: `docs/reports/INDEX.md` (regenerate it), `extern_call.rs` and
`source_extern.rs`.

## Gate

`gate_scope.py --base 93f777dc8` at `236d1d021`. Every step passed.

| Step | Exit | Result |
| --- | --- | --- |
| submodules, `cargo fmt --check`, Clippy | 0, 0, 0 | |
| Lean (this card's modules) | 0 | 1 audit |
| Python suite | 0 | 939 tests, 0 skipped |
| Rust suite | 0 | 12901 passed, 0 failed, 28 ignored |
| two reevaluation probes | 0, 0 | |

Outside the gate: all 754 Lean audits passed. Clippy 1.100.0 on `qcore-core`, `qcore-frontend` and
`qcore-compiler` passed for the host and `x86_64-pc-windows-msvc`; its first Windows run
failed on an unused import, since fixed. The LLP64 fixture scan counted 0. Nothing was
run on Windows or macOS. Logs are private: `private/gate/`, `private/logs/`.
