# TA-VEC2-INTEGRATION: integration decisions for three vector-migration cards

This page records what the integrator changed while assembling
`integrate/ta-vec2`, beyond merging the cards, and the landing gate.

## Contents

| Card | Change | Verdict movement |
|---|---|---|
| [TA-VCV](../test-arch-vc-vectors/README.md) | the six remaining `QCore.ValueConnectives` tables (39 rows) moved to `value_connectives.vectors.json`; `decision-vectors/1` gains `lean_kind: "option_bool"` and `expected_count`; three hand-copied Rust tables retired | none |
| [TA-SEAV](../test-arch-se-admission-vectors/README.md) | `QCore.StatementExpressions.admissionVectors` (10 rows) moved to `statement_expressions.vectors.json`; its Rust copy retired | none |
| [TA-CPCA](../test-arch-cpca-admission-vectors/README.md) | `QCore.CellProtocolCloseActual.admissionVectors` (10 rows) moved to rule-38's `tests/vectors/`; its Rust copy retired, the rule test reads the JSON | none |

All three are tests and proof data only: no verdict lock changed, and the
Lean audit count is 627 before and after. Parity was archived before each
deletion as Parts E, F and G of the
[pilot parity report](../test-arch-pilot-parity/README.md), with 0 diffs.

Each card was written by a headless Antigravity (`agy -p`) session from
base `0253d0df8` and ran only its scoped card gate. They merged with
`--no-ff` onto main `79319ed52`.

USER DECISIONS 2026-12-11/12: "Launch a card to migrate the remaining
ValueConnectives vectors"; "Launch a card to migrate StatementExpressions
admissionVectors"; "Launch a card to migrate CellProtocolCloseActual
admissionVectors"; "Land it when the gate passes and clean up".

## Decisions

- **Union merge of the vector meta-test.** All three cards edited
  `scripts/tests/test_decision_vectors.py`. The merged file keeps every
  card's retired Lean tables, TA-VCV's and TA-SEAV's retired Rust modules,
  TA-CPCA's retired Rust constant (its module stays enrolled because
  `READING_VECTORS` remains), and every self-test. The legacy allowlist ends
  at 102 modules.
- **Parity sections renamed.** TA-VCV and TA-SEAV both appended a "Part E",
  and TA-CPCA an unlettered section. They are Parts E, F and G in merge
  order, and the TA-SEAV report and amendment say Part F.
- **Supervisor review.** For each migrated table the generated rows equal
  the deleted ones value for value, and each generated theorem restates the
  deleted one over the same function and every row
  (`admission_vectors_hold` three times, `composed_vectors_hold`,
  `footprint_vectors_count`). Each audit now prints the generated theorems.
  TA-CPCA's rule test additionally checks that its rows are `ADMITTED` and
  single-field departures from it, which nothing checked before.

## Landing gate

The full landing gate ran through `private/toolchain/env.sh` as
`scripts/gate_scope.py --base origin/main --full --landing` on `5d1c8796d`
(base `79319ed52`). All 8 steps exit 0:

- Rust: 756 units, 11,003 passed, 0 failed, 25 ignored.
- fmt, Clippy and both reevaluation examples.
- Python: 914 tests, run with `QUIRIN_LANDING_GATE=1`.
- Lean: 627 audits.

The provider gate was not selected (no `providers/` change), so
`provider_tests` 223 is carried from the cg06 landing gate. The
[gate record](integration/gate.json) holds the figures.

## For the user

- **Follow-ups.**
  - `QCore.CellProtocolCloseActual.readingVectors` / `READING_VECTORS`
    (needs enum constructors with arguments in the schema).
  - `QCore.StatementExpressions.lifetimeVectors`, and
    `QCore.ElaboratorCallFootprints.footprintVectors`.
  - TA-CPCA's rule-38 test carries its own strict JSON reader (about 480
    lines), because the rule crate has no JSON dependency; a shared reader
    for rule crates would remove that duplicate.
  - 102 legacy vector modules and 303 unlocked gateway suites remain.
