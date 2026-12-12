# TA-CPCAR-INTEGRATION: integration decisions for the rule-38 JSON reader retirement

This page records what the integrator changed while assembling
`integrate/ta-cpcar`, beyond merging the card, and the landing gate.

## Contents

| Card | Change | Verdict movement |
|---|---|---|
| [TA-CPCA-READER](../test-arch-cpca-reader/README.md) | rule 38's hand-written JSON parser and decision-vectors reader in `close_actual.rs` retired; the CellProtocolCloseActual admission-vector check now runs in `qcore-c-gateway`'s `tests/unit/rule_hosts.rs` on the shared serde harness | none |

Tests only: no production code, manifest, lockfile or layering change. The
vector file and the generated Lean are byte-identical. Parity was archived
before the deletion as Part H of the
[pilot parity report](../test-arch-pilot-parity/README.md), with 0 diffs.
Net Rust change: -315 lines.

The card was written by a headless Antigravity (`agy -p`) session from base
`13be7f2d2` and merged with `--no-ff` onto main `13be7f2d2` without
conflicts.

USER DECISIONS 2026-12-12: "Launch a card to retire the CellProtocolCloseActual
JSON reader duplicate"; "Land it when the gate passes and clean up".

## Decisions

- **Route (a) accepted.** The rule's `Site` types, `ADMITTED` and `admits`
  were already public, so hosting the check in the gateway, which already
  depends on rule 38 and on serde, needed no exposure change and keeps rule
  packages on the rule API only.
- **Checks preserved.** The `ADMITTED` row and the nine single-field
  departures are checked, and the JSON-drift mutation test is kept. The four
  old self-tests map to shared-harness rejections, plus new fail-closed tests
  for a missing field, unknown enum variant, duplicate id, bad schema version
  and bad field type. A Python guard fails if the hand-written parser
  reappears.
- **Follow-up registered.** The reading-vector migration had no named
  follow-up. This integration registers `TA-CPCA-READING-VECTORS` through
  [its amendment](integration-amendments.json).

## Landing gate

The full landing gate ran through `private/toolchain/env.sh` as
`scripts/gate_scope.py --base 13be7f2d2 --full --landing` on `9b11ac8cd`.
All 7 steps exit 0:

- Rust: 758 units, 11,013 passed, 0 failed, 25 ignored.
- fmt, Clippy and both reevaluation examples.
- Python: 917 tests.

The Lean step was not selected (no `proof/` change), so `lean_audits` 631 is
carried from the CTP-7 landing gate; the provider gate was not selected (no
`providers/` change), so `provider_tests` 223 is carried from the cg06
landing gate. The [gate record](integration/gate.json) holds the figures.
