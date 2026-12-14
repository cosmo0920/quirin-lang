# FQ-INTEGRATION: five named follow-ups (FQ batch 1)

This page records what the integrator did while assembling `integrate/fq`,
beyond merging the cards, and the landing gate.

## Contents

Five cards, each from base `56f0bf31b`, merged with `--no-ff` onto main
`b5b08dea4`:

| Card | Follow-up | Outcome |
|---|---|---|
| [FQ-01](../fq-01-g1-wm-certificate-model-identity/README.md) | `G1-WM-CERTIFICATE-MODEL-IDENTITY` | Certificates check the memory model's identity |
| [FQ-02](../fq-02-g1-wm-mixed-size-route-control/README.md) | `G1-WM-MIXED-SIZE-ROUTE-CONTROL` | Mixed-size atomic access is refused on the route; follow-up `G1-WM-TYPEDEF-RECORD-MEMBER-PRECISION` registered |
| [FQ-04](../fq-04-return-ast-route-reversed-subscript-dere/README.md) | `RETURN-AST-ROUTE-REVERSED-SUBSCRIPT-DEREF` | Pins and tests only; follow-up `ELABORATION-PATH-REVERSED-SUBSCRIPT` registered |
| [FQ-05](../fq-05-return-call-actual-null-untracked-root/README.md) | `RETURN-CALL-ACTUAL-NULL-UNTRACKED-ROOT` | Gateway rule 74va: a borrowed `ROOT->FIELD` actual needs its root's base obligation; follow-up `RECORD-VALUE-NULL-MEMBER-DEREF` registered |
| [FQ-06](../fq-06-gate-scope-read-census-floor/README.md) | `GATE-SCOPE-READ-CENSUS-FLOOR` | Gate scope checks the read census floor |

Every semantic change is stricter only or tests-only; no pinned verdict moved.

USER DECISIONS 2026-12-13/14: "Launch a card for the remaining named
followups up to 5 cards for the most levaraged way."; "Use Claude subagents
for the remaining cards up to 5 cards"; "Land it when the gate passes and
clean up".

## Decisions

- **Merge conflicts.** Only generated files conflicted (`docs/reports/INDEX.md`,
  `docs/reports/README.md`); each was regenerated. FQ-05's
  `legacy_transfer.rs` change merged without conflict.
- **Lean count.** The merged tip audits 657 (FQ-05 adds
  `QCore.BorrowedActualNullRoot`); the STATUS Lean row is set to 657 and
  cites this gate.

## Landing gate

`scripts/gate_scope.py --base 56f0bf31b --full --landing` through
`private/toolchain/env.sh` on the merged tip `bed4026b3`:

- Rust: 764 units, 11,132 passed, 0 failed, 25 ignored.
- Providers: 224 passed, 0 failed, 1 ignored; provider fmt, Clippy, package
  build and verify exit 0.
- Lean: 657 audits.
- fmt, Clippy and both reevaluation examples exit 0.
- Python: 929 tests, one expected failure (the matrix's Lean count), fixed by
  regenerating the matrix here; the suite is rerun on the records tip with
  `QUIRIN_LANDING_GATE=1`.

The [gate record](integration/gate.json) holds the figures.
