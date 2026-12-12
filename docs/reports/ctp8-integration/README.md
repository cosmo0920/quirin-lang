# CTP8-INTEGRATION: integration decisions for the CT24 case-bound proof

This page records what the integrator checked while assembling
`integrate/ctp8`, beyond merging the card, and the landing gate.

## Contents

| Card | Change | Verdict movement |
|---|---|---|
| [CTP-8](../ctp-8-ct24-proof/README.md) | CT24's proof stage `unassessed` to `executed` (route b): `QCore.Ct24CleanupBeforeJoin` proves a cleanup release of a lent resource refused in every state and every run, bound to CT24's own fixture's Q600 `LoanOutstanding` refusal; controls (cleanup after join, independent owner) admitted | none |

The CT case-bound proof count moves from 49/50 to **50/50**. CT24 is a
partial row: the leg covers the composed cleanup-release refusal rule on the
erased task IR, because the artifact stops before epoch lowering and
emission (`CTP8-CT24-CLEANUP-REFUSAL-SCOPE`). No change under `crates/*/src`
or `compiler/src`. Lean audits move from 631 to 632.

USER DECISIONS 2026-12-12: "We must persue to fill the gap of unproven
custody."; "Land it when the gate passes and clean up".

## Decisions

- **Stale label corrected.** STATUS said CT24 "stays withdrawn (constraint
  25)". Constraint 25 is about the acceptance-matrix generator, and what
  waves 26 and 31 withdrew was CT24's mapping, which card
  CT24-CLEANUP-TASK-COMPOSITION later restored. The label came from a
  supervisor brief for the CT proof batch; the card's amendment removes it.
  Historical reports keep their checkpoint wording.
- **Index conflict.** The merge onto main `679b1e9b1` conflicted only in the
  generated `docs/reports/README.md`, which was regenerated.
- **Raw gate record.** The card committed its scoped `gate.json` under its
  report; that has precedent in archived reports and is kept.

## Landing gate

The full landing gate ran through `private/toolchain/env.sh` as
`scripts/gate_scope.py --base 679b1e9b1 --full --landing` on `4716c2eee`.
Seven of 8 steps exit 0 on the first run:

- Rust: 759 units, 11,019 passed, 0 failed, 25 ignored.
- fmt, Clippy and both reevaluation examples.
- Lean: 632 audits.

Python ran 918 tests with 1 expected failure before these records existed:
the matrix's Lean count (631 against 632 on disk). The matrix was
regenerated with these records and Python rerun with
`QUIRIN_LANDING_GATE=1` on the records commit. The provider gate was not
selected (no `providers/` change); `provider_tests` 223 is carried from the
TA-CPCARD landing gate. The [gate record](integration/gate.json) holds the
figures.
