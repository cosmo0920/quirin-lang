# FQ7-INTEGRATION: R12H-NARROW and FQ-26 to FQ-29

This page records what the integrator did while assembling `integrate/fq7`,
beyond merging the cards, and the landing gate.

## Contents

Five cards merged with `--no-ff` onto main `3c96189ec`:

| Card | Base | Follow-up | Outcome |
|---|---|---|---|
| [R12H-NARROW](../r12h-narrow-place-view/README.md) | `7990ad584` | rule 12h (3) divergence (FQ3 integration) | `place_view_at_actual` reads FL-05's classifier; punned and union views at a call actual refuse; no corpus movement; registers `R12H-PLAIN-NAME-VIEW-AT-ACTUAL` |
| [FQ-26](../fq-26-bare-connective-null-leaf-refinement/README.md) | `7990ad584` | `BARE-CONNECTIVE-NULL-LEAF-REFINEMENT` | Rule 5h amended: a call-free `if (!p && n)` refines its null leaf; registers `BARE-CONNECTIVE-NULL-LEAF-LOOP-POSITIONS` |
| [FQ-27](../fq-27-loop-null-store-after-release/README.md) | `7990ad584` | `LOOP-NULL-STORE-AFTER-RELEASE` | A null store after a release on the back edge withdraws the double-release accusation; registers two follow-ups |
| [FQ-28](../fq-28-pass-correlated-loop-allocation/README.md) | `7990ad584` | `PASS-CORRELATED-LOOP-ALLOCATION` | Rule 11aa: a first-pass-only acquisition in a counted loop is refused, not accused |
| [FQ-29](../fq-29-type-group-nested-declarator/README.md) | `7990ad584` | `TYPE-GROUP-NESTED-DECLARATOR` | Rule 74ua: nested-declarator type groups are read; the one non-monotone reader keeps its base reading |

USER DECISIONS 2026-12-13/14: "Use Claude subagents for the remaining cards
up to 5 cards"; "Land it when the gate passes and clean up"; "Yes, make a
card to narrow rule 12h (3)" (R12H-NARROW).

## Decisions

- **Hand-resolved merge conflicts** (by a delegated resolver, reviewed here):
  - `LegacyCfg` gains FQ-28's `pass_guarded_sites` beside the three CB fields
    on main; every literal carries it; the builder keeps CB-2's
    `(cfg, guard_nodes)` return and sets the field from the parser.
  - `legacy_c.rs`'s `if` arm runs FQ-26's plan hook before FQ-28's pass test
    (FQ-26 admits only call-free conditions, so site numbering is unchanged).
  - `docs/agents/rules/5h.md`: CB-5's and FQ-26's amendments both kept.
  - `tests/fixtures/adversarial_never_safe.json` (49 cases, union by id) and
    `tests/support/rule_entry_points.rs` (122 then 74ua) kept whole.
  - No `bindings.json` digest moved (0 mismatches).
- **Exit/leak interaction.** FQ-27's `release_status` only withdraws a double
  release on one maybe-null identity binding; FQ-28's 11aa only adds
  refusals; CB-4's `exit_withheld_sites` only lowers Unsafe to Unknown. Every
  card's locked suite gives its locked verdicts on the merged tip (37 locks,
  no syncs); the whole gateway test set passes.
- **Recorded precision interaction (FQ-26 × CB-2).** FQ-26's plan for an `if`
  returns before CB-2 records it as a guard node, so a CB-2 pair whose first
  test carries a null leaf loses its correlation. The
  [probe](integration/cb2-planned-guard-probe.rs) gives a provisional
  Unsafe leak on the tip and Safe without the FQ-26 hook; the converse shape
  is Safe on the tip and Unsafe without FQ-26. No verdict moves towards Safe
  and no locked or pinned test moved. Landed as is and registered as
  `CB2-PLANNED-GUARD-NODES` ([amendments](integration-amendments.json)); a
  card follows this landing.
- **Lean count.** 673 → 676; the STATUS row now cites this gate, and the
  acceptance matrix was regenerated.

## Landing gate

`scripts/gate_scope.py --base 56f0bf31b --full --landing` through
`private/toolchain/env.sh` on `a43d5c274`:

- Rust: 787 units, 11,335 passed, 0 failed, 25 ignored.
- Providers: 224 passed, 0 failed, 1 ignored; provider fmt, Clippy, package
  build and verify exit 0.
- Lean: 676 audits.
- fmt, Clippy and both reevaluation examples exit 0.
- Python: 933 tests, 1 failure, the expected
  `test_the_derived_facts_are_recomputed_rather_than_carried` (the Lean count
  moved); after the matrix was regenerated on the records commit the suite was
  rerun with `QUIRIN_LANDING_GATE=1`.

The [gate record](integration/gate.json) holds the figures.
