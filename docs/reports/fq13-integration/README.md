# FQ13-INTEGRATION: FQ-55, FQ-57, FQ-58 and FQ-59

This page records what the integrator did while assembling `integrate/fq13`,
beyond merging the cards, and the landing gate.

## Contents

Four branches merged with `--no-ff` onto main `8e7729404`:

| Card | Follow-up | Outcome |
|---|---|---|
| [FQ-55](../fq-55-token-route-else-if-recursion-stack/README.md) | `TOKEN-ROUTE-ELSE-IF-RECURSION-STACK` | The token route reads an else-if chain in a loop (rule 13za); registers `TOKEN-ROUTE-STATEMENT-NESTING-STACK` |
| [FQ-57](../fq-57-w44-resource-view-refusal-unclassified/README.md) | `W44-RESOURCE-VIEW-REFUSAL-UNCLASSIFIED` | Resource-view refusals are classified; an unclassified owned module fails `contracts.py sync`/`check` |
| [FQ-58](../fq-58-cg22-callback-open-actuals/README.md) | `CG22-CALLBACK-OPEN-ACTUALS` | Two of rule 11p's open callback actuals closed |
| [FQ-59](../fq-59-proof-gated-liveness-check-file-scoped/README.md) | `PROOF-GATED-LIVENESS-CHECK-FILE-SCOPED` | The proof-leg liveness check is scoped to the named test and refuses `cfg` |

USER DECISIONS 2026-12-13/16: "Use Claude subagents for the remaining cards
up to 5 cards"; "Land it when the gate passes and clean up"; "Next 25 from
queue"; "Land 4, narrow FQ-56".

## Decisions

- **FQ-56 held back.** Merged, FQ-56 turned two pinned Safe callers
  (`flb_input_name`, `flb_output_name`) Unknown: its `Derived` declared /
  `None` derived withdrawal removes a correct declaration that W4 cannot
  derive through a field load. The batch was rebuilt without it, and the card
  is being narrowed to keep its `Borrowed`/`Owned` withdrawals; it lands in a
  later batch.
- **FQ-55 × main (`legacy_c.rs`).** FQ-55 moved the `if` arm of
  `parse_statement` into `parse_if_head`, `read_if_arms` and
  `parse_if_recursively`. The merge carries main's two hooks over in main's
  order: FQ-26's `bare_connective_null_plan` (rule 5h) at the end of
  `parse_if_head`, and FQ-28's `is_pass_test`/`note_pass_test` (rule 11aa)
  inlined around the then-body in both readers, adding no stack frame per
  nesting level.
- **FQ-57 exclusions.** `providers/contracts.py sync` and `check` exit 0 on
  the merged tip; no module needed a new exclusion.
- **FQ-50 × FQ-59.** `ct07_proof_leg`, `ct_corpus` and
  `qcore_contract_corpus` pass together.
- **Lean count.** 687 → 690; the STATUS row now cites this gate, and the
  acceptance matrix was regenerated.

## Landing gate

`scripts/gate_scope.py --base 56f0bf31b --full --landing` through
`private/toolchain/env.sh` on `be1f5f79b`:

- Rust: 11,453 passed, 0 failed, 27 ignored.
- Providers: 228 passed, 0 failed, 1 ignored; provider fmt, Clippy, package
  build and verify exit 0.
- Lean: 690 audits.
- fmt, Clippy and both reevaluation examples exit 0.
- Python: 938 tests, 1 failure, the expected
  `test_the_derived_facts_are_recomputed_rather_than_carried` (the Lean count
  moved); after the matrix was regenerated on the records commit the suite was
  rerun with `QUIRIN_LANDING_GATE=1`.

The [gate record](integration/gate.json) holds the figures.
