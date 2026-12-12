# CGP-INTEGRATION: integration decisions for two missing-proof cards

This page records what the integrator changed while assembling
`integrate/cgp`, beyond merging the cards, and the landing gate.

## Contents

| Card | Change | Verdict movement |
|---|---|---|
| [CTP-6](../ctp-6-ct14-ct15/README.md) | CT14 and CT15 proof stages `unassessed` to `executed`: CT case-bound proof 47/50 to 49/50. CT14 gets its own artifact (route c), CT15 is bound to its lowered CFG and emitted C (route b) | none |
| [CG20-LEAN](../cg20-range-transfer-lean/README.md) | `binary_interval`, `unary_interval` and `convert_interval` result ranges proved in Lean for every width and signedness, bound to the Rust kernel by 71 `decision-vectors/1` rows | none |

Neither card changed anything under `crates/*/src` or `compiler/src`. The
Lean audit count moves from 627 to 630.

Each card was written by a headless Antigravity (`agy -p`) session from base
`9bda386d5` and ran only its scoped card gate. They merged with `--no-ff`
onto main `9bda386d5` without conflicts.

USER DECISIONS 2026-12-12: "Launch a card to fill conformance of missing CG
proofs", scoped to both gaps ("Both, two cards"); "Land it when the gate
passes and clean up".

## Decisions

- **CT14 artifact identity.** CTP-6 gave CT14 a distinct program: its worker
  writes 42 into a buffer created with 7. CT14 leaves the CT01/CT12
  byte-identical group, and distinct source-fixture programs move from 48 to
  49. CT14's expected outcome, native observations and Q600 refusal controls
  are unchanged. `ct12_ct14_proof_reach.rs` was updated to assert the new
  identity, per constraint 24.
- **CT15 is a partial row.** Its leg binds the join-failure invariant (no
  quiescence, no reclamation, no publication) to CT15's own lowered
  `TaskModule` CFG and to the emitted C's abort-before-read-and-free order.
  `TaskExecutionScript` still has no join-failure transition, so the reference
  run is not bound; that is registered as
  `CT15-PROOF-REFERENCE-TRANSITION-UNMODELED` and STATUS lists CT15 among the
  partial rows.
- **CG20 retirement.** `CG20-RESULT-RANGE-TRANSFER-LEAN` is retired: the
  soundness theorems quantify over all widths and signednesses, and the
  width-8 exhaustive Rust test is kept as independent evidence.
  `decision-vectors/1` gains the `int` and `pair_int` kinds with a
  fail-closed self-test.

## Landing gate

The full landing gate ran through `private/toolchain/env.sh` as
`scripts/gate_scope.py --base 9bda386d5 --full --landing` on `a4755810a`.
Seven of 8 steps exit 0 on the first run:

- Rust: 758 units, 11,008 passed, 0 failed, 25 ignored.
- fmt, Clippy and both reevaluation examples.
- Lean: 630 audits.

Python ran 915 tests with 2 failures, both expected before these records
existed: the matrix's Lean count (627 against 630 on disk) and the stale
report index. Both were regenerated with these records, and the Python step
was rerun with `QUIRIN_LANDING_GATE=1` on the records commit. The provider
gate was not selected (no `providers/` change), so `provider_tests` 223 is
carried from the cg06 landing gate. The [gate record](integration/gate.json)
holds the figures.
