# FQ-85: a target-width declared outcome needs the recorded target

Card FQ-85 discharges follow-up `W48-QR-EXTERN-TARGET-WIDTH-OUTCOME`
(recorded by W48-QR-SCALAR-TYPES-R3, triaged by FT-2, effort S, area
frontend). Base `482b74789`; implementation commit
`03b166fad`. Nothing here is a verified bug, an `Unsafe`
claim or an upstream defect claim; no gateway verdict is involved.

## Increment

On the extern route (`source.extern-call.v1`, and the composed
`source.std-io-extern.v1`, which reads the same checker), a `let x =
callee(…) succeeds INTEGER;` whose callee returns `isize` or `usize` had its
outcome carried unchecked when no recorded target was supplied. Every other
declared outcome was range-checked against the declared result. The outcome
is now range-checked in every case. Without a record, a target-width outcome
is refused at `Q024` for want of the width (`ValueRefusal::NoRecordedTarget`,
"takes its width from a recorded target … the width is never guessed").
With a record it is checked at the recorded width, as before. The Lean model,
`QCore.ScalarPositions.outcomeAdmitted t ty n := fits t ty n`, already said
this: `fits none .usize n` is `false`. The Rust checker diverged from it at
exactly this case. The divergence is now closed, and a vector table binds the
two.

## Check before building

At base the gap was still open. In `crates/qcore-core/src/extern_call.rs`,
the scalar-binding arm returned `Ok(outcome)` for `ty.is_target_width() &&
target.is_none()` and recorded the outcome as known, without a range check.

**Census.** No tracked fixture can move. Among the tracked `.qr`/`.qrlib`
files, 34 contain `succeeds`. None declares an extern function whose result
is `isize` or `usize`. The only target-width declarations in them are `size:
usize` *parameters*. The 43 tracked `.qv` files with a target-width result
are contract modules, and the extern route never checks them. In the Rust
tests, the only inline source that declares a target-width outcome is
`scalar_extern_values.rs::target_width_values_need_the_recorded_target`.
That source was already refused without a target, at the `a + 1` statement.
It is now refused one step earlier, at the outcome, with the same code
(`Q024`) and the same "recorded target" text that the test asserts. The
generated tables in `scalar_extern_values.rs` and `qrlib_linkage.rs` that do
declare outcomes compile under a recorded target, or use floats only.

**Choice.** The follow-up offered two options: refuse without a record, or
check against the narrowest width. This card refuses. That is what the Lean
definition already states. It also matches every other target-width position
of the language (fields, conversions, value statements and renderings all
refuse without the record), and the census shows the refusal moves nothing.
A narrowest-width check would have needed a new semantic definition: "a value
at every supported pointer width", where the supported widths are 32 and 64.
It would also admit a program whose meaning depends on a width that nobody
recorded.

## What changed

- `crates/qcore-core/src/extern_call.rs`: the unchecked branch is removed.
  Without a target, a target-width outcome now takes the same `typing.range`
  path as every integer outcome. `scalar_values::Decider::range` returns
  `NoRecordedTarget` for it, and with a target it records the width read
  (`used_target`, so the certificate's `target_assumption` is published as
  before). The comment states the new rule.
- `proof/QCore/ScalarPositions.lean`: new theorems and a vector table (see
  below). `proof/AuditScalarPositions.lean` adds the three `#print axioms`
  lines.
- `compiler/tests/scalar_extern_values.rs`: two new tests (see below).
- `docs/QCORE_IMPLEMENTED_GRAMMARS_r0_3.md`, §G02d scalar result bindings:
  states that an `isize`/`usize` outcome reads the width from
  `--recorded-target` and is refused without one.

No change under `compiler/src`. The one change under `crates/*/src` is the
refusal above, a fail-closed narrowing: a module that was admitted becomes
refused, and nothing that was refused becomes admitted.

## Theorems (`QCore.ScalarPositions`, audited in `AuditScalarPositions.lean`)

- `outcomeAdmitted_in_range`: an admitted outcome lies in the declared
  type's range at the width the checker read. No admitted outcome is
  unchecked.
- `outcomeAdmitted_no_target`: for `isize` or `usize`, `outcomeAdmitted none
  ty n = false` for every `n`. Without a recorded target, every target-width
  outcome is refused.
- `outcomeAgreement_holds` (by `decide`): the 14-row table `outcomeAgreement`
  of `(width, type, outcome, admitted)`. It covers no target (`usize`/`isize`
  refused; `u8` and `i64` still checked), 32-bit and 64-bit boundaries of both
  target-width types, and negative `usize`.

All three use no `sorry` and no project axiom. The axiom footprint is
`propext` for the two structural theorems and nothing for the `decide` table.

## Rust binding and controls

- `lean_outcome_vectors_match_the_checker` parses `outcomeAgreement` from the
  Lean source. For each row it compiles a module that declares the outcome and
  passes it on, through `quirin`'s checker, at that row's recorded target
  (none, 32-bit or 64-bit). It asserts admission exactly as Lean says, and
  that every refusal is at `Q024`. It also asserts that there are 14 rows.
- `a_target_width_outcome_needs_the_recorded_target` runs for `usize` and for
  `isize`:
  - *Negative control:* `let a = q_seq_usize() succeeds 7;
    q_expect_usize(a);` with no target. Before this card, nothing read the
    width, so the module was admitted unchecked. It is now refused at `Q024`
    with "takes its width from a recorded target".
  - *Positive control:* the same module under the host target is admitted on
    `ExternCallsV1` and publishes its target assumption.
  - *Range control:* `succeeds 18446744073709551616` under the host target is
    refused at `Q024` as "is not a value of".
- `target_width_values_need_the_recorded_target`, unchanged, still holds. An
  *undeclared* `usize` result passed on unchanged needs no width, and that
  surface stays admitted byte for byte.

## What stays open

- `W48-QR-EXTERN-TARGET-WIDTH-ARGUMENT-LITERAL` (registered): the sibling
  position. At `extern_call.rs`, `(ExternArgument::Data(literal),
  CallParameter::Data(abi))` skips the range check for an `isize`/`usize`
  parameter when no target is recorded. A literal such as
  `qcore_extern_alloc(16)` reaches the emitted C unchecked, where C's
  implicit conversion fixes its value. This position is outside this card's
  follow-up, and unlike the outcome it is used by tracked fixtures:
  `size: usize` parameters with literal arguments appear in at least 20
  tracked `.qr` files under `compiler/tests/fixtures/` and `examples/`. Those
  fixtures would have to be measured before a refusal. A narrowest-width check
  is the likely sound remainder.

## Findings

- The Rust checker diverged from its Lean model (`outcomeAdmitted`) at this
  one case. The earlier vector table, `externAgreement`, replays only
  statements at the 64-bit target, so it could not see the divergence. The
  new table includes `none` rows.

## Files likely to conflict

`crates/qcore-core/src/extern_call.rs` (the scalar-binding arm only),
`proof/QCore/ScalarPositions.lean`, `proof/AuditScalarPositions.lean`,
`compiler/tests/scalar_extern_values.rs`, and
`docs/QCORE_IMPLEMENTED_GRAMMARS_r0_3.md` (one sentence in §G02d). FQ-81
changes `crates/qcore-verification/src/driver.rs` and `source_routes.rs`.
This card touches neither, and the two refusals compose: FQ-81 refuses an
admitted module that declares an unread record, and this card refuses inside
the extern checker, before admission.

## Gate

Scoped card gate, run on `d465e9b5e`:
`sh private/toolchain/env.sh python3 scripts/gate_scope.py --base 482b74789 --out private/gate`.
Logs are under the worktree's `private/gate/`.

| Step | Exit | Counts |
|---|---|---|
| submodules | 0 | 1 submodule |
| fmt (`cargo fmt --all -- --check`) | 0 | |
| clippy (`cargo clippy --all-targets -- -D warnings`) | 0 | |
| lean (`gate_lean.py`, 4 modules) | 0 | 4 audits |
| python (`unittest discover -s scripts/tests`) | 0 | 938 tests, 0 skipped |
| rust-suite (25 packages) | 101 | 802 units; 11,555 passed, **7 failed**, 27 ignored, 152 filtered |
| probes `reevaluation_probe`, `reevaluation_followup` | 0, 0 | |
| **gate** | **1** | only because of the 7 pre-existing failures |

The 7 rust-suite failures all predate this card. Six panic at
`crates/qcore-c-gateway/src/legacy_joined_leak_witness.rs:461`, the debug
assertion in `settle` that main's `fa88eb594` added: `contextual_recursion`
(2), `handoff_direct_call`, `nullable_lazy_constructor`,
`parenthesised_callee` and `relational_postconditions`. The seventh is
`qcore-audit no_build_cli::the_call_boundary_acceptance_fixtures_read_as_recorded`.
A separate card is fixing them. None of them reads the extern route.

Additional runs:

| Command | Exit | Counts |
|---|---|---|
| `gate_slot.py lean -- python3 scripts/check_lean_audits.py` | 0 | 696 Lean audits passed |
| `cargo clippy -p qcore-core -p qcore-compiler --all-targets --target x86_64-pc-windows-msvc --keep-going -- -D warnings` | 0 | |
| `cargo test -p qcore-compiler --test scalar_extern_values` | 0 | 11 passed (2 new) |
| `gate_lean.py --module QCore.ScalarPositions --audit AuditScalarPositions.lean` | 0 | 1 audit, 25 theorems |
| LLP64 fixture scan over the changed files | 0 | 0 counted |
| `apply_amendments.py … --check` | 0 | |
| `check_report_hygiene.py` | 0 | |
