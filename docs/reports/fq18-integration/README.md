# FQ18-INTEGRATION: FQ-67, FQ-70, FQ-71, FQ-73, FQ-74 and the scalar-flag loop replay fix

This page records what the integrator did while assembling `integrate/fq18`,
beyond merging the cards, and the landing gate.

## Contents

Six branches merged with `--no-ff` onto main `482b74789`, in this order:

| Card | Follow-up | Outcome |
|---|---|---|
| [FQ-74](../fq-74-return-refusal-leak-report-premise/README.md) | `RETURN-REFUSAL-LEAK-REPORT-PREMISE` | A refused exit still runs `report_leaks`; the texts that said a refusal hides a leak are corrected and `QCore.ReturnPositionEscape` models the leak report separately from the residual |
| [FQ-71](../fq-71-return-position-premise-contract-route/README.md) | `RETURN-POSITION-PREMISE-CONTRACT-ROUTE` | A Stored/Removed declaration is measured not to be a second route to falsifying rule 5b's `TrackedBasesAreBound`; registers `REFUSED-REMOVED-RESULT-STORE-ACCUSATION` |
| [FQ-67](../fq-67-borrowed-result-summary-conflict/README.md) | `BORROWED-RESULT-SUMMARY-CONFLICT` | W4 decides a borrowed-result declaration's conflict against the validated derived-result summary; rule 119 gains `base->field + K` |
| [FQ-70](../fq-70-gapo-uncast-actuals-after-later-lowering/README.md) | `GAPO-UNCAST-ACTUALS-AFTER-LATER-LOWERINGS` | Rule 12h reads a hidden place through any chain of object views and after later lowerings; registers `FQ70-VIEW-CHAIN-PRECISION`, `FQ70-RETURN-FALLBACK-HIDDEN-PLACES` and `FQ70-FIRST-CLASSIFICATION-NO-NODE` |
| [FQ-73](../fq-73-member-candidate-dependencies-unlisted/README.md) | `MEMBER-CANDIDATE-DEPENDENCIES-UNLISTED` | The two transfer-time candidate reads record the candidates as the row's contract dependencies; the follow-up is amended, not retired |
| [FIX-SCALAR-FLAG-LOOP-REPLAY](../fix-scalar-flag-loop-replay/README.md) | — | Regression fix for main's `fa88eb594`: rule 84's replay applies the scalar-flag correlation and `bf3bc6e91`'s `apply_interior`, and P3 is checked in every build; registers `LEAK-WITNESS-CENSUS-REPLAY-DRIFT` and `SCALAR-FLAG-ACQUIRE-BEFORE-FLAG-WRITE` |

USER DIRECTION 2026-12-13 (recorded by FQ-67 and FQ-71): "launch one card per
remaining named follow-up".

## Decisions

- **Merges.** Every conflict was in the generated indexes and in appended
  cases of `adversarial_never_safe.json`, merged by case id (67 cases at the
  cards' bases, 71 on main, 78 after). No source conflict and no integration
  fix commit.
- **Amendments.** All six `integration-amendments.json` files applied in
  merge order with `--profiles-base origin/main`, unfiltered: no register
  duplicated an id already registered or retired. Four follow-ups retired
  (`RETURN-REFUSAL-LEAK-REPORT-PREMISE`,
  `RETURN-POSITION-PREMISE-CONTRACT-ROUTE`,
  `BORROWED-RESULT-SUMMARY-CONFLICT`,
  `GAPO-UNCAST-ACTUALS-AFTER-LATER-LOWERINGS`), six registered
  (`REFUSED-REMOVED-RESULT-STORE-ACCUSATION`, `FQ70-VIEW-CHAIN-PRECISION`,
  `FQ70-RETURN-FALLBACK-HIDDEN-PLACES`, `FQ70-FIRST-CLASSIFICATION-NO-NODE`,
  `LEAK-WITNESS-CENSUS-REPLAY-DRIFT`,
  `SCALAR-FLAG-ACQUIRE-BEFORE-FLAG-WRITE`) and one amended in place
  (`MEMBER-CANDIDATE-DEPENDENCIES-UNLISTED`); the matrix holds 1,143
  follow-ups before and 1,145 after. STATUS's registered follow-ups are
  re-derived as `len(named_followups)`, the reading of
  [`rederive.py`](../status-compact/scripts/rederive.py): 1,145.
- **Suspected false `Unsafe`.** FQ-71 registered
  `REFUSED-REMOVED-RESULT-STORE-ACCUSATION`: a refused member store of a
  Removed contract result skips the detach, so a later correct release of
  the item is accused `CustodyConflict` and the function reads `Unsafe`
  (row `removed_result_formal_member_never_safe` of the locked suite
  `return_position_contract_route`). The row is pinned as measured, not as
  correct: it is a provisional `Unsafe` that constraint 2 does not admit as
  validated, and it is no upstream defect claim.
- **Unlisted discharge for the fq19 integrator.** FIX-SCALAR-FLAG-LOOP-REPLAY
  discharges `FQ78-SCALAR-FLAG-LOOP-REPLAY-ASSERT`, which the unlanded card
  FQ-78 registers; it is not in the ledger yet, so nothing retires it here.
  The integrator who lands FQ-78 drops that register from FQ-78's amendments
  (or retires it in the same records commit).
- **Lean count.** 696 → 698 (`AuditReturnPositionContractRoute`, FQ-71;
  `AuditUncastLaterLowerings`, FQ-70; FQ-67, FQ-73 and FQ-74 extend existing
  modules); the STATUS row now cites this gate, and the acceptance matrix was
  regenerated.
- **Card gates.** FQ-73's and FQ-67's card gates did not complete their
  rust-suite and provider-test steps (they stayed in the shared slot queue).
  The card gates of FQ-67, FQ-70 and FQ-74 had only pre-existing failures or
  failures the card fixed itself. This full gate covers all of them.
- **Host load.** While this gate ran, another card (FQ-84) ran about 96
  busy-loop processes for load testing on the same host. The gate passed
  regardless; its step durations are not timing evidence.

## Landing gate

`scripts/gate_scope.py --base 56f0bf31b --full --landing` through
`private/toolchain/env.sh` on `d3a88d86e`:

- Rust: 807 units, 11,591 passed, 0 failed, 27 ignored.
- fmt, Clippy, both reevaluation examples and the submodule check exit 0.
- Lean: 698 audits.
- Provider fmt, Clippy, package build, verify-all and verify exit 0.
- Provider tests: 231 passed, 0 failed, 1 ignored.
- Python: 938 tests, 1 failure: the expected
  `test_the_derived_facts_are_recomputed_rather_than_carried` (the Lean count
  moved). After the matrix was regenerated on the records commit the suite was
  rerun with `QUIRIN_LANDING_GATE=1`.

The [gate record](integration/gate.json) holds the figures; the raw record is
`private/fq18-gates/full/gate.json` and the gate's stdout
`private/fq18-gate.stdout.log`. `land.py publish` is owed.
