# FQ-76: HANDOFF-INVOKER-CONVERTED-RESULT

Base `892c0d37b`, implementation `64e4cd88e`. Branch `card/fq-76-handoff-invoker-converted-result`.
Triage: FT-3 (`docs/reports/ft-3-followup-triage/`), effort `S`, area
`gateway`, no dependencies.

## Increment

**FQ-76 (`HANDOFF-INVOKER-CONVERTED-RESULT`).** The follow-up was already
discharged in the code when it was triaged. The user's main commit `a5e4d39d8`
(2026-10-16) made rule 12m's `check_path` refuse a site whose result is stored
through a conversion. That commit also added the Lean field
`Reading.resultConverted`, the theorems `a_converted_result_never_admits`,
`an_admitted_branch_never_converts_the_result` and
`a_converted_direct_call_never_decides`, the Clang test
`an_invoker_that_converts_the_result_refuses` and the spec text. It added no
report, and nobody retired the follow-up. This card retires it with that
evidence and implements the part that was still missing: a binding between
the Rust code and the Lean model. The Lean `admitted`, which includes
`resultConverted`, was not bound to Rust by any vector. The existing
`branchVectors` bind only `admit`, and Rust's `BRANCH_VECTORS` build every
site with `result_converted: false`. A new single-source table,
`site_admission` (9 rows), now binds `QCore.ReturnCodeHandOff.siteAdmitted`
to two Rust functions: `check_path` at the invoker and `direct_admission`.
The card also adds a Lean theorem, `a_converted_site_never_admits`. The
converted-result invoker is enrolled as an adversarial never-Safe case, with
an exact-store Safe pin as its positive control. No production code changes
and no verdict moves.

## Check before building

- `crates/qcore-c-gateway/src/handoff_branch.rs` `check_path` already
  refuses at base with ``"`{name}` stores the result through a
  conversion"``, before it checks the compared constant (`git log -S` finds
  `a5e4d39d8`, which is on main's first-parent line and is an ancestor of
  both the triage base `d861b75a6` and this base).
- The unit test `check_path_refuses_a_converted_result_store` (in the same
  file) and the Clang test `an_invoker_that_converts_the_result_refuses`
  (`tests/return_code_handoff.rs`, `h_converted_serve` stores `h_res_t` into
  `unsigned char`, refused `callback-handoff-unbranched`) exist at base.
- Lean at base: `QCore.ReturnCodeHandOff.admitted` is
  `!rd.resultConverted && admit g rd && branchesOn g rd`, and
  `QCore.HandOffDirect.a_converted_direct_call_never_decides` covers the
  direct reading. Both are audited.
- Measurement ("expected identical"): the combined arbiter of
  FB-EVENT-LOOP-RETENTION-AND-REGISTRATION measured main `aa8d8b030`, which
  is `a5e4d39d8` plus two commits, at corpus 938 / 9 / 3,887, system
  93 / 4 / 351 and slice 52 / 1 / 347 / 4 Pending
  (`docs/reports/archive/contracts-and-premises/fb-event-loop-retention/README.md`,
  "Combined arbiter on the rebased tip"). These are the figures this
  follow-up recorded before the fix, so the totals match. Nobody published a
  per-row comparison across `a5e4d39d8` itself. The follow-up's own census
  (`examples/handoff_census.rs`: every invoker on the read paths stores
  `rd_kafka_op_res_t` into `rd_kafka_op_res_t`) predicts 0 rows. This card
  changes no production code, so it does not measure again.

## What changed

- `proof/QCore/ReturnCodeHandOff.lean`: adds `siteAdmitted ne k c touchesC
  rest converted`. It is `admitted` over a reading with one compared class
  and the result's conversion, which is the shape the Rust binding builds.
  Also adds the theorem `a_converted_site_never_admits` and updates the
  module docstring.
- `crates/qcore-c-gateway/tests/vectors/return_code_handoff.vectors.json`
  (new, `decision-vectors/1`): table `site_admission`, 9 rows. Each row is
  admitted exactly and also refused because it is converted, under both a
  `!=` guard and an `==` guard. The other rows are refused because the rest
  touches under `!=`, because the constant is not the guard's (with and
  without a conversion), or because the class touches (with and without a
  conversion).
- `proof/QCore/Vectors/ReturnCodeHandOffVectors.lean` (generated) holds
  `site_admission_vectors_hold`, by `decide`. `proof/QCore.lean` is
  regenerated.
- `proof/AuditReturnCodeHandOff.lean`: imports the vectors module and
  audits `a_converted_site_never_admits` and `site_admission_vectors_hold`.
- `crates/qcore-c-gateway/src/handoff_branch.rs` (`#[cfg(test)]` only): the
  test `site_admission_vectors_hold`. For each row it builds one site and
  runs `check_path` at the invoker (an object the invoker owns, a `Local`
  actual) and `direct_admission` (a `Direct` site). It asserts that both
  agree with the Lean expectation and that a converted row is refused with
  the conversion reason.
- `crates/qcore-c-gateway/tests/adversarial_never_safe.rs`: adds the
  contracts profile `clang_gap_return_code_handoff`, which loads
  `fixtures/contracts/return_code_handoff.qv`. On Windows, an enumeration
  return `-> u32` is read as `-> i32`, as in `tests/return_code_handoff.rs`.
- `tests/fixtures/adversarial_never_safe.json`: adds case
  `handoff-invoker-converted-result`, rule refs 12m and
  `QCore.ReturnCodeHandOff`, allowed verdicts Unknown or Unsafe.
  `tests/fixtures/safe_by_design_pins.json`: adds pin
  `handoff-invoker-exact-result-12m`, the same loop storing into `h_res_t`,
  which must stay Safe under the fixture's trusted test contracts.
- `tests/support/rule_entry_points.rs`: adds rule `12m` at
  `handoff_branch::admit`, citing the new case. 12m is in the legacy
  baseline, so this enrolment is additive.

Nothing changes under any `src/` except a `#[cfg(test)]` module.

## Theorems

- `QCore.ReturnCodeHandOff.a_converted_site_never_admits`:
  `siteAdmitted ne k c touchesC rest true = false` for every guard and
  class. A one-class site whose result is stored through a conversion is
  never admitted.
- `QCore.Vectors.ReturnCodeHandOffVectors.site_admission_vectors_hold`:
  `siteAdmitted` returns the table's expected value on all 9 rows. The Rust
  test asserts the same rows against `check_path` and `direct_admission`.

## Controls

| Control | Base | Tip |
| --- | --- | --- |
| `check_path` / `direct_admission`, converted rows (5) | refused (code at base; not vector-bound) | refused, vector-bound to Lean |
| same, exact admitted rows (2) | admitted | admitted, vector-bound |
| adversarial `handoff-invoker-converted-result` | not enrolled (Clang test refuses `callback-handoff-unbranched`) | Unknown required (never Safe) |
| safe pin `handoff-invoker-exact-result-12m` | not enrolled (`use_not_pass` Safe in `tests/return_code_handoff.rs`) | Safe required |

## Open and findings

- New follow-up `HANDOFF-BRANCH-OWNER-VECTORS-HAND-COPIED`. Rust's
  `BRANCH_VECTORS` (`handoff_branch.rs`) and `OWNER_VECTORS`
  (`qcore-schemas/src/handoff.rs`) are duplicated by hand from
  `QCore.ReturnCodeHandOff.branchVectors` and `ownerVectors`, and no test
  compares the two lists. The tables could drift apart without any check
  failing. The fix is to move them into `return_code_handoff.vectors.json`.
  `branchVectors`' list-of-pairs field needs a generator kind
  (`list (Int × Bool)`) that `gen_decision_vectors.py` does not have yet.

## Files likely to conflict

`proof/QCore.lean` (generated: rerun `scripts/gen_decision_vectors.py` or
`scripts/gen_lean_roots.py`), `tests/fixtures/adversarial_never_safe.json`,
`tests/fixtures/safe_by_design_pins.json`,
`tests/support/rule_entry_points.rs` and `tests/adversarial_never_safe.rs`
(appends at the tail and the profile match), `docs/reports/INDEX.md`
(generated).

## Gate

The scoped gate was run at `ff4a7a7ec` with `sh private/toolchain/env.sh python3
scripts/gate_scope.py --base 892c0d37b --out private/gate`. The rust-suite step
never started. It waited about an hour in the shared audit-admission queue
(position 2, behind another worktree's rust-suite, which was itself waiting
on a running audit), so the card stopped the gate as its brief directs.

| Step | Exit | Counts / log |
| --- | --- | --- |
| submodules | 0 | `private/gate/submodules.log` |
| fmt | 0 | `private/gate/fmt.log` |
| clippy | 0 | `private/gate/clippy.log` |
| lean (whole audit run: `proof/` roots changed) | 0 | 695 Lean audits passed, `private/gate/lean.log` |
| python | 0 | 938 tests OK, `private/gate/python.log` |
| rust-suite | not run | stopped while queued, `private/gate/rust-suite.log` |

Targeted Rust tests outside the gate, in the build lane at the
implementation tree (`private/fq76/rust.log`, exit 0):
`qcore-c-gateway --lib handoff_branch` (5 passed, including
`site_admission_vectors_hold`), `--test adversarial_never_safe` (6 passed,
including `adversarial_corpus_never_safe_default_pipeline` and
`safe_by_design_pins_are_safe`), and `--test return_code_handoff`
(7 passed). The scoped Lean build (`gate_lean.py`, three modules, two
audits) exited 0 (`private/fq76/lean.log`). Other checks:
`gen_decision_vectors.py --check` (55 files) passed, the LLP64 scan
counted 0, `check_report_hygiene.py` passed, and
`apply_amendments.py --check` exited 0.
