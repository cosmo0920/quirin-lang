# CONF-19: R07's fixed-width and float literal routes, inventoried and pinned

Card CONF-19 discharges tracker **CONF-R07-LITERAL-ROUTES** (conformance queue
rank 14, row R07; [conformance reconciliation](../conformance-reconciliation/README.md)).
Base `ee7b6e8ae`.

**Increment.** R07 ("signed decimal minimum literals") inventoried V06's four
signed literal routes, all `i32` or `i128`. The fixed-width cards
(`W48-QR-SCALAR-TYPES` and R2 to R6) and `W48-QR-FLOATING-POINT` later added
literals of `i8`, `i16`, `i64`, `isize`, `f32` and `f64`, and `i32` at new
positions. R07 did not list them, and no test checked them at their extrema.
This card lists 14 positions over seven reading sites. A new workspace test,
[`compiler/tests/r07_signed_literal_routes.rs`](../../../compiler/tests/r07_signed_literal_routes.rs),
checks each signed type at each position:

- `MIN` and `MAX` are admitted.
- `MIN - 1` and `MAX + 1` are refused.
- Both recorded pointer widths (32 and 64) are checked.
- Each refusal's code and message are pinned.

Nothing under `crates/*/src` or `compiler/src` changed. No verdict, lock,
contract or pinned expectation moved, and no Lean changed. This card is
inventory and tests only, with no semantic change.

## Check before build

The tracker was still open at base. `acceptance_matrix.json`'s R07
`remaining_boundary` ended with "The fixed-width and floating-point literal
routes added since are not inventoried under this requirement." The other
half of the tracker text, R07's stale constant-arithmetic sentence, was already
fixed at base. CONF-01's row edit had been applied, so the boundary already
names the source return route's checked `i32` arithmetic (V06 rows A10, A11 and
A25), and CONF-01's V06 replay pins those rows. That leaves the inventory
itself, which this card implements.

## The inventory

A **site** is one function that reads a signed literal at the type its
context gives it and decides whether the literal is a value of that type. A
**position** is a source form that reaches a site. The test checks one or more
positions per site. The positions in the "also" column reach the same function
(read from the code at base) and are not exercised separately.

| Id | Route (profile of the admitted program) | Position tested | Site | Also reaching it | Refusal pinned |
|---|---|---|---|---|---|
| S1 | `source.scalar-calls.v1` (`ScalarCallsV1`) | `let a: T = LIT;` | `scalar_calls.rs` `Checker::elab` (`Expr::Literal`, `Expr::Float`) | arguments, `return`, operands, record fields of the route | `Q020` "integer literal outside T"; "the float literal `X` is outside T: it rounds to infinity" / "… is nonzero and rounds to zero at T" |
| X1 | extern + std.io (`ComposedStdIoExternV1`) | `q_expect_T(LIT);` | `source_extern.rs` argument reader (an `i64`; a float read once at the parameter's type), then `extern_call.rs`'s argument range | — | `Q024` "`N` is not a value of `T`"; past `i64`: "scalar literal `N` does not fit the model"; floats "the `T` literal `X` rounds to infinity…" / "… is nonzero and rounds to zero…" |
| X2 | same | `let a = q_seq_T() succeeds LIT;` | `source_extern.rs` float outcome reader, then `extern_call.rs`'s declared-outcome range | — | `Q024` "`q_seq_T` declares a `T` result and `succeeds N` is not a value of `T`"; floats "… its outcome literal rounds to infinity…" / "… is nonzero and rounds to zero…" |
| X3 | same | `let z = a + LIT;` | `scalar_values.rs` `Decider::operand` / `Decider::literal_at` (the shared value-statement decision) | `LIT as T`, comparisons | `Q024` "`N` is not a value of `T`"; "this `T` literal rounds to infinity…" |
| X4 | same | `let x = FLOAT;` (`f64`) | the same decision's float reading | — | `Q024`, as X3 |
| T1 | tasks + std.io (`ComposedStdIoTasksV1`) | worker `let y: T = LIT;` | `source_tasks.rs` `fixed_literal` | worker `return LIT;`, `qcore_stack_local(LIT)`, both `qcore_buffer_write` forms | `Q020` "`N` is not a value of `T`"; an `i32` literal is route (a3)'s, `Q500` "integer literal is outside i32" |
| T2 | same | entry `let z = v + LIT;` | the shared decision (X3) | worker value statements | `Q020`, as X3 |
| T3 | tasks (`ScopedReadSharesV1`) | `qcore_buffer_write(b, LIT)` on `Buffer<T>` | `fixed_literal` (T1) | — | as T1 (`i32`: `Q500`) |
| E1 | composed epoch (`ComposedEpochTasksV1`) | creator `let a: T = LIT;` | `fixed_literal` (T1): the task half is checked by the task route | — | as T1 (`i32`: `Q500`) |
| B1 | `source.buffer.v1` (`StandardBufferV1`) | `R { f: LIT }` | `std_buffer.rs` record-field literal check | record-field writes | `Q053` "`N` is not a value of `T`"; floats as X3; an `i32` field keeps the route's own `i32` reader, `Q051` "`R.f` is supplied a value that is not one `source.buffer.v1` decides" |
| B2 | same | `let z = x + LIT;` | the shared decision (X3) | `LIT as T`, loop-body statements | `Q053`, as X3 |
| B3 | same | `let x = FLOAT;` (`f64`) | the shared decision (lowered as `FLOAT as f64`) | — | `Q053`, as X3 |
| C1 | composed `source.string.v1` (`StandardStringV1`) | `let z = n + LIT;` | the shared decision, through `source.buffer.v1`'s reader | — | `Q077`, as X3's messages |
| F1 | `source.ffi.v1` (`FfiV1`) | `struct!` field `Fields { …, f: LIT, … }` | `ffi.rs` `literal_at` | `#c_ffi` arguments, declared outcomes | `Q053` "`N` is not a `T` value, which field `f` takes" (a float shown at its `f64` reading) |

Not a literal route:

- **Counted-loop bounds** (`source_loop::typed_bound`). A bound is a converted
  value of the route's constant tier, and its range is checked by the loop
  decision (`QCore.ScalarLoopBounds`). The literal itself is the `i32` the
  conversion reads.
- **V06's four routes.** The `i32` source return, the emitted constant, route
  (a3) and the `i128` observation predicate are unchanged. R07's existing
  source and observation cells cover them.

**Float extrema.** A float has no integer neighbour, so the test checks these
literals:

- **Extrema.** The largest finite magnitude (`3.4028235e38`,
  `1.7976931348623157e308`) and the smallest subnormal (`1e-45`, `5e-324`).
  Each is also spelled as the 17-digit decimal just inside its rounding tie
  (`3.4028235677973366e38`, `1.7976931348623158e308`,
  `7.0064923216240854e-46`, `2.4703282292062328e-324`).
- **One past.** The 17-digit decimal just outside each tie. This is the first
  literal that rounds to infinity (`3.4028235677973367e38`,
  `1.7976931348623159e308`), or the largest nonzero literal that rounds to zero
  (`7.0064923216240853e-46`, `2.4703282292062327e-324`).

Both signs are checked. `the_float_boundaries_are_the_ieee_extrema_and_their_neighbours`
confirms each boundary with Rust's own IEEE parse before the sites use it.

**Widths.** `isize` takes its range from the recorded target, so every site is
checked under a 32-bit and a 64-bit record. The other types are checked under
both records too. The FFI site is the exception: that route records the
running compiler's layout, so it is checked once, at the host's width.

## Tests

`cargo test -p qcore-compiler --test r07_signed_literal_routes` runs four tests,
all passing:

| Test | Cases |
|---|---:|
| `every_signed_integer_site_admits_its_extrema_and_refuses_one_past` | 460 (11 positions × 2 widths + F1, × 5 types × 4 literals); the count is asserted |
| `every_float_site_admits_its_extrema_and_refuses_one_past` | 600 (11 positions at both float types and X4/B3 at `f64`, × 2 widths, + F1 at both types, × 6 literals × 2 signs); the count is asserted |
| `the_float_boundaries_are_the_ieee_extrema_and_their_neighbours` | 12 literals against the host parse |
| `the_harness_reports_a_moved_outcome_or_message` | control: a pinned refusal now admitted, a pinned admission now refused, and a refusal with another type's message are each reported; `isize`'s width is read from the record |

An admitted case must also land on the pinned profile, so a program that moves
to another route fails the test. The FFI site builds a small C library with
`tests/support/qrlib.rs`, as `float_ffi.rs` does, under a per-test scratch
directory that is removed afterwards. The test writes no output, and its
contract module is spelled `.qv`, so it raises no legacy-extension warning.
The LLP64 fixture scan over the file finds 0. The C header uses `int64_t` and
`ptrdiff_t`, never `long`.

## Findings

1. **A float literal binding cannot be rendered directly on the composed
   extern route.** `let x = 1.5; print dec x;`, with a declared call on the
   same entry, is refused at `Q043`: "`x` is rendered before the statement that
   binds it; a composed rendering reads a value the same entry already bound."
   The binding precedes the rendering, so the reason is wrong. The refusal is
   fail-closed. The same binding read through a value statement
   (`let z = a + x; print dec z;`) is admitted, and that is what X4 tests.
   `source.buffer.v1` renders the same binding directly (B3). Measured on all
   16 admitted X4 cases before the program was adjusted. Registered as
   `EXTERN-FLOAT-BINDING-DIRECT-RENDER`.
2. **The extern argument reader holds an `i64`.** Past `i64` (and past a
   64-bit `isize`), an argument literal is refused before its type's range is
   read: "scalar literal `N` does not fit the model" (`Q024`). The refusal is
   fail-closed. The test pins that message rather than the range message.
3. **Route codes differ per route, as designed.** The shared decision's
   refusals carry each route's own code: `Q024` extern, `Q020` tasks, `Q053`
   buffer, `Q077` composed string. The FFI route reports its literal refusals
   at `Q053`. An `i32` literal on the task route is refused at `Q500` in pass
   `CEmission`, the route (a3) refusal the reconciliation card pinned.
4. **A `Buffer<T>` program with no spawn is selected as `ScopedReadSharesV1`.**
   Recorded as observed and pinned; not a defect claim.

## Records

- [`integration-amendments.json`](integration-amendments.json) retires
  `CONF-R07-LITERAL-ROUTES` and registers `EXTERN-FLOAT-BINDING-DIRECT-RENDER`.
  It makes no STATUS edit. Not applied.
- **Row edits for the integrator.** quirin-amendments/2 has no operation for
  them, so they are carried by [`scripts/r07_row.py`](scripts/r07_row.py). The
  card did not run `--write`. Without `--write`, the script exits 0 at this
  tip. Every edit asserts the text it replaces, and the files keep their own
  serialisation. A dry `--write` on a copy changed 19 lines of the matrix and
  29 of the record. The edits:
  - R07 `remaining_boundary` (matrix and `acceptance.json`'s finding).
    Replaces "The fixed-width and floating-point literal routes added since
    are not inventoried under this requirement." with the inventory sentence
    (14 positions, seven sites, the extrema, the `i32` exceptions, and no new
    Lean).
  - `implemented_profile`. Appends the fixed-width and float literals.
  - `entry_points`. Appends the six reading-site files by function name, not
    line number.
  - `support.source.test_stage` and `note`. Append this test.
  - `wave_evidence` and the finding's `evidence`. Append this report.
  - `acceptance.json`. Removes the rank-14 `open_followups` entry and appends
    a `closed_followups` record with no residual tracker.
- Full conformance stays false, and no row's status changes.

## Files

- `compiler/tests/r07_signed_literal_routes.rs`: new, 4 tests.
- `docs/reports/conf-19-conf-r07-literal-routes/`: this report,
  `integration-amendments.json`, `scripts/r07_row.py`.
- `docs/reports/INDEX.md`, `docs/reports/README.md`: regenerated.

Likely conflicts: only the generated index files. A later card that changes a
pinned literal refusal message on any of these routes must update the pin
here.

## Gate

Scoped card gate, `scripts/gate_scope.py --base ee7b6e8ae --out private/gate`
(never `--full`), at `5fcaac001`. Gate exit 0, 6 steps passed.

| Step | Exit | Counts |
|---|---:|---|
| submodules | 0 | 1 |
| fmt | 0 | |
| Clippy (`qcore-audit` and `qcore-compiler` test targets) | 0 | |
| Python suite | 0 | 938 tests |
| rust-suite (5 selected test targets, including this one) | 0 | 19 passed, 0 failed, 0 ignored |
| Lean | not planned | no `proof/` change |
| provider gate | not planned | no `providers/` change |

Windows-target Clippy (`cargo clippy --target x86_64-pc-windows-msvc -p
qcore-compiler --test r07_signed_literal_routes -- -D warnings`) exits 0. The
LLP64 fixture scan over the new test file counts 0. `apply_amendments.py
--check` and `check_report_hygiene.py` pass, and `scripts/r07_row.py` exits 0
without `--write`.
