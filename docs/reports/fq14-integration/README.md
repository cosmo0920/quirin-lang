# FQ14-INTEGRATION: FQ-60, CB2 planned guards and the source-review soundness cards

This page records what the integrator did while assembling `integrate/fq14`,
beyond merging the cards, and the landing gate.

## Contents

Five branches merged with `--no-ff` onto main `0dbbac43c`:

| Card | Follow-up | Outcome |
|---|---|---|
| [FQ-60](../fq-60-w45-sr5-pending-inventory-arm-undriven/README.md) | `W45-SR5-PENDING-INVENTORY-ARM-UNDRIVEN` | Fixtures drive the audit's inventory arms; registers `AUDIT-WITHHELD-SAFE-UNITS-SHADOWED` |
| [CB2-PLANNED-GUARD-NODES](../cb2-planned-guard-nodes/README.md) | `CB2-PLANNED-GUARD-NODES` | A planned `if` is a CB-2 guard (false-Unsafe precision regression fixed); registers `CB2-PLANNED-NEGATED-DECIDER` |
| [SOURCE-REVIEW-RELATIONAL-STATUS-WITNESS](../source-review-status-witness/README.md) | `SOURCE-REVIEW-RELATIONAL-STATUS-WITNESS` | Rule 11rb: the source review keys a relational status only on a protected witness |
| [SOURCE-REVIEW-FOR-INCREMENT-ORDER](../source-review-for-increment-order/README.md) | `SOURCE-REVIEW-FOR-INCREMENT-ORDER` | Rule 11rc: `for` read in execution order; `do`-`continue` and `for`-exit gaps closed; registers `SOURCE-REVIEW-FOR-INCREMENT-PRECISION` |
| [SOURCE-REVIEW-GUARD-WITNESS-ALIAS](../source-review-guard-witness-alias/README.md) | `SOURCE-REVIEW-GUARD-WITNESS-ALIAS` | Rule 11rb clause 3: a correlated guard is keyed only on a protected local or parameter, never through `->` |

USER DECISIONS 2026-12-13/16: "Use Claude subagents for the remaining cards
up to 5 cards"; "Land it when the gate passes and clean up"; "We have some
custody breakage paths so we need to fix them".

## Decisions

- **CB2 × FQ-55 (`legacy_cfg_builder.rs`).** FQ-55 moved the `Statement::If`
  arm into `compile_if_chain`/`compile_if_node`. The merge keeps that
  structure and places CB2's planned-guard insertion right after
  `compile_planned_if`, with `first` still taken before it, and its
  `GuardNode::branch` for the plain branch node, both in `compile_if_node`.
- **The source-review children.** Both build on the status-witness card and
  edit `source_observations.rs`; the merged code keeps both narrowings. The
  guard drop sits in `drop_loop_written_statuses`, which every loop arm of
  rule 11rc calls; the `++`/`--`/compound invalidation is reached by both
  increment walks; and `State::join` intersects guards and statuses, so no
  join restores a dropped guard. Every locked suite passes at its pins.
- **Amendments.** The status-witness card registers
  `SOURCE-REVIEW-FOR-INCREMENT-ORDER` and `SOURCE-REVIEW-GUARD-WITNESS-ALIAS`;
  each child's own duplicate `register` was dropped at application and its
  `retire` kept.
- **Lean count.** 690 → 692; the STATUS row now cites this gate, and the
  acceptance matrix was regenerated.

## Landing gate

`scripts/gate_scope.py --base 56f0bf31b --full --landing` through
`private/toolchain/env.sh` on `2c5cbda41`:

- Rust: 11,481 passed, 0 failed, 27 ignored.
- Providers: 228 passed, 0 failed, 1 ignored; provider fmt, Clippy, package
  build and verify exit 0.
- Lean: 692 audits.
- fmt, Clippy and both reevaluation examples exit 0.
- Python: 938 tests, 1 failure, the expected
  `test_the_derived_facts_are_recomputed_rather_than_carried` (the Lean count
  moved); after the matrix was regenerated on the records commit the suite was
  rerun with `QUIRIN_LANDING_GATE=1`.

The [gate record](integration/gate.json) holds the figures.
