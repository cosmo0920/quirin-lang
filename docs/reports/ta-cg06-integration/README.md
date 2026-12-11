# TA-CG06-INTEGRATION: integration decisions for the cg06 mergeVectors migration

This page records what the integrator changed while assembling
`integrate/ta-cg06`, beyond merging the card, and the landing gate.

## Contents

| Card | Change | Verdict movement |
|---|---|---|
| [TA-CG06MV](../test-arch-cg06-merge-vectors/README.md) | [parity](../test-arch-pilot-parity/README.md) of the 5 `mergeVectors` rows archived (0 diffs); the rows moved to `value_connectives.vectors.json` and the generated `QCore.Vectors.ValueConnectivesVectors`; `decision-vectors/1` gained `call_style: "data"` and `lean_kind: "string"`; the hand-written Lean table deleted | none (tests and proof data only; cg06 lock byte-identical; 627 Lean audits before and after) |

The card was written by a headless Antigravity (`agy -p`) session from
base `b58a27459` and ran only its scoped card gate. Main moved to
`83982c4ef` (three provider-contract commits, no file in common), and the
card merged onto it with `--no-ff` without conflicts.

USER DECISIONS 2026-12-11: "Launch a card to move cg06 mergeVectors to
decision-vectors/1"; "Land it when the gate passes and clean up".

## Decisions

- **No integration edits.** The integrator changed nothing beyond these
  records.
- **Gate scope.** The landing gate was scoped from the card's base
  `b58a27459`, not from `origin/main`, so it also selected the provider gate
  for main's new provider contracts. `provider_tests` is therefore measured
  (223), not carried.
- **Supervisor review.** The 5 C sources in the generated Lean are
  identical to the deleted table, with the same expected values. The
  route-G test still checks every row and the row count; the lock test
  still records `lean_merge_vector_1..5` and checks 54 cases, and the lock
  file is unchanged. The schema extension keeps existing vector files
  valid: a data table may not name a Lean function, and the other call
  styles still must.

## Landing gate

The full landing gate ran through `private/toolchain/env.sh` as
`scripts/gate_scope.py --base b58a27459 --full --landing` on `0253d0df8`.
All 14 steps exit 0:

- Rust: 756 units, 10,997 passed, 0 failed, 25 ignored.
- fmt, Clippy and both reevaluation examples.
- Python: 908 tests, run with `QUIRIN_LANDING_GATE=1`.
- Lean: 627 audits.
- Providers: fmt, Clippy, package build and verify; 223 tests passed,
  1 ignored.

The [gate record](integration/gate.json) holds the figures.

## For the user

- **Follow-ups.** The other six `QCore.ValueConnectives` tables, and the
  `admissionVectors` tables of `QCore.StatementExpressions` and
  `QCore.CellProtocolCloseActual`, are migrating in follow-up cards.
