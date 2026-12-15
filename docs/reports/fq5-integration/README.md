# FQ5-INTEGRATION: custody-breakage cards CB-1 to CB-5

This page records what the integrator did while assembling `integrate/fq5`,
beyond merging the cards, and the landing gate.

## Contents

Five cards merged with `--no-ff` onto main `004c14071`:

| Card | Base | Outcome |
|---|---|---|
| [CB-1](../cb-1-out-parameter-sink/README.md) | `1e576b48c` | Rule 74q: an out-parameter store the contract does not sanction is a refusal; `cm_utils_variant_convert` Unsafe → Unknown |
| [CB-2](../cb-2-correlated-member-store/README.md) | `31a4bc13c` | Rule 11qc: a member store under a guard correlated with the allocation; four rows Unsafe → Unknown |
| [CB-3](../cb-3-variant-adoption/README.md) | `31a4bc13c` | Rule 74aa: a body storing an unbound pointer into a member publishes no derived summary; `copy_object` Unsafe → Unknown |
| [CB-4](../cb-4-vtable-exit-release/README.md) | `31a4bc13c` | Rule 12t amended: a path-held identity is refused at the exit, not accused; `sampling_probabilistic` `cb_init` ×2 Unsafe → Unknown |
| [CB-5](../cb-5-errno-correlation/README.md) | `31a4bc13c` | Rule 5h amended: an uncorrelated errno observation refuses its leak; `new_integer` Unsafe → Unknown |

USER DIRECTION 2026-12-14: "We have some custody breakage paths so we need to
fix them". USER DECISIONS 2026-12-13/14: "Use Claude subagents for the
remaining cards up to 5 cards"; "Land it when the gate passes and clean up".
Every card moves rows from a provisional Unsafe to Unknown only; none adds a
Safe row.

## Decisions

- **Hand-resolved merge conflicts.** Beyond the regenerated generated files:
  - `LegacyCfg` gained three fields from three cards: `correlated_guards`
    (CB-2), `untracked_member_stores` (CB-3) and `scalar_observations`
    (CB-5). Every literal keeps all three, in that order
    (`legacy_c.rs`, `legacy_cfg_builder.rs`, `legacy_joined_provenance.rs`,
    `legacy_storage_duration.rs`, `tests/contract_dependencies.rs`,
    `tests/unit/arm_obligations.rs`, `tests/unit/legacy_c.rs`,
    `tests/unit/legacy_settled_leak.rs`). The builder keeps CB-2's
    `(cfg, builder.guard_nodes)` return and CB-5's
    `scalar_observations: builder.scalar_observations`.
  - `docs/agents/rules/12t.md`: FQ-13's amendment (on main) and CB-4's
    amendment both appended a paragraph; both are kept.
  - `tests/fixtures/adversarial_never_safe.json`: the union by case id
    (32 cases), written in the file's own format.
  - `tests/support/rule_entry_points.rs`: the entry points for 74q, 11qc and
    74aa are all kept. The first CB-3 resolution left a stray delimiter, which
    `7430e6a4b` repairs.
  - `docs/reports/libc-reading-site-evidence/bindings.json`: CB-5 edits
    `legacy_condition_desugar.rs` after FQ-19 and FQ-20; the merged file's
    whole-file digest is pinned
    (`20de417185207c4c4ff3ad155d2b15eedc876b97426ca56a770d84596c704e01`).
- **Pre-gate check.** The library tests, the five CB suites,
  `contract_dependencies` and `adversarial_never_safe` passed on `7430e6a4b`
  before the full gate; `gateway_verdicts.py check --base main` reads 25
  locks, OK.
- **Lean count.** 663 → 668; the STATUS row now cites this gate, and the
  acceptance matrix was regenerated.

## Landing gate

`scripts/gate_scope.py --base 56f0bf31b --full --landing` through
`private/toolchain/env.sh` on `7430e6a4b`:

- Rust: 777 units, 11,254 passed, 0 failed, 25 ignored.
- Providers: 224 passed, 0 failed, 1 ignored; provider fmt, Clippy, package
  build and verify exit 0.
- Lean: 668 audits.
- fmt, Clippy and both reevaluation examples exit 0.
- Python: 933 tests, 1 failure, the expected
  `test_the_derived_facts_are_recomputed_rather_than_carried` (the Lean count
  moved); after the matrix was regenerated on the records commit the suite was
  rerun with `QUIRIN_LANDING_GATE=1`.

The [gate record](integration/gate.json) holds the figures.
