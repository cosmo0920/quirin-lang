# CONF07-INTEGRATION: CONF-07

This page records what the integrator did while assembling `integrate/conf07`,
beyond merging the card, and the landing gate.

## Contents

One branch merged with `--no-ff` onto main `9034c93cd`:

| Card | Follow-up | Outcome |
|---|---|---|
| [CONF-07](../conf-07-conf-pinned-route-configuration/README.md) | `CONF-PINNED-ROUTE-CONFIGURATION` | The pinned Cycle 19 route analyses a multi-configuration unit only under the configuration declared in `contract/profiles/fluent-bit/pinned-configurations.json` (`src/flb_input_chunk.c`: `fluent-bit-static`) and refuses an undeclared, unmatched or ambiguous one (`QCore.PinnedConfigurationSelection`); the 185-unit pinned artifacts were re-measured at base and tip with every row, verdict and count identical; registers `CONF-PINNED-ROUTE-CONFIGURATION-RECORD` |

## Decisions

- **Merge.** The conflicts were in the generated `docs/reports/INDEX.md` and
  `docs/reports/README.md` (regenerated); `proof/QCore.lean` auto-merged. No
  source conflict and no integration commit.
- **Amendments.** CONF-07's `integration-amendments.json` applied unchanged
  with `--profiles-base origin/main`; it re-registers no id already present,
  so no filtered copy was needed. One follow-up retired
  (`CONF-PINNED-ROUTE-CONFIGURATION`) and one registered
  (`CONF-PINNED-ROUTE-CONFIGURATION-RECORD`); the matrix holds 1,142
  follow-ups before and 1,142 after. STATUS's registered follow-ups are
  re-derived as `len(named_followups)`: 1,142, unchanged.
- **Requirement rows.** The amendments schema has no operation for them, so
  the card's stated edits (its section 6) were made by hand, in the card's
  words:
  - R10's pinned-route sentence in `docs/reviews/r0_3/acceptance_matrix.json`
    and its mirror in `docs/reviews/r0_3/acceptance.json`.
  - W05's `remaining_boundary` in `acceptance_matrix.json` (W05 has no mirror
    in `acceptance.json`).
  - The rank-6 queue entry (`CONF-PINNED-ROUTE-CONFIGURATION`) leaves
    `open_followups` and is closed in `closed_followups` by CONF-07, with
    `CONF-PINNED-ROUTE-CONFIGURATION-RECORD` as residual tracker. No other
    queue entry is renumbered.
  - **Reconciliation.** Every edit found its expected text exactly once and
    none had already been applied. The card's report was not added to R10's
    or W05's evidence lists, since the card did not ask for it (W05's new
    sentence cites the report directly). The `reconciled_2026_12_17` records
    (W05's cause, R10's standing sentence, the reconciliation's
    `followups_added` list) are historical and left as written, as the card
    says.
- **Intended verdict moves.** None. The declared configuration is the record
  the Cycle 19 evidence analysed, so no pinned row, verdict or count moves;
  only build and checkout-path digests differ in the re-measured artifacts.
- **Lean count.** 706 → 707: CONF-07's `AuditPinnedConfigurationSelection`.
  The STATUS row now cites this gate.

## Landing gate

`scripts/gate_scope.py --base 56f0bf31b --full --landing` through
`private/toolchain/env.sh` on `c5eafd56c`, overall exit 1:

| Step | Exit | Counts |
|---|---:|---|
| submodules | 0 | 1 |
| fmt, Clippy | 0 | |
| rust-suite | 0 | 823 units, 11,769 passed, 0 failed, 27 ignored |
| reevaluation_probe, reevaluation_followup | 0 | |
| Lean | 0 | 707 audits |
| Python | 1 | 938 tests; one failure, `test_build_matrix_sections.test_the_derived_facts_are_recomputed_rather_than_carried` (committed matrix 706 Lean audits, 707 on disk), fixed by this records commit |
| provider package build, verify-all, verify, fmt, Clippy | 0 | |
| provider-test | 0 | 237 passed, 0 failed, 1 ignored |

Python is rerun on the records commit with `QUIRIN_LANDING_GATE=1`.

The [gate record](integration/gate.json) holds the figures; the raw record is
`private/conf07-gates/full/gate.json` and the gate's stdout
`private/conf07-gate.stdout.log`. `land.py publish` is owed.
