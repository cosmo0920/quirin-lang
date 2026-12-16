# FQ15-INTEGRATION: FQ-56, the uninitialised-argument census and the out-parameter writers

This page records what the integrator did while assembling `integrate/fq15`,
beyond merging the cards, and the landing gate.

## Contents

Five branches merged with `--no-ff` onto main `21a264a5e`:

| Card | Follow-up | Outcome |
|---|---|---|
| [FQ-56](../fq-56-loader-abi-modes-corpus-property/README.md) | `LOADER-ABI-MODES-CORPUS-PROPERTY` | Constraint 8's mode gate withdraws a non-nullability refinement; a declared `Derived` result is compared against the validated rule 119 route |
| [UNINIT-ARG-CENSUS](../uninit-arg-census/README.md) | — | Census of Fluent Bit's `UninitializedCallArgument` and `FixedArrayWrite` rows; registers six follow-ups |
| [OUT-PARAM-ON-RETURN-INIT](../out-param-on-return-init/README.md) | `OUT-PARAM-ON-RETURN-INIT` | `resource_on_return(OP, K, resource_written(p))` (C04.13.3, rule 123) clears an out-parameter on the correlated return |
| [OUT-PARAM-ON-RETURN-WRITERS-2](../out-param-on-return-writers-2/README.md) | `OUT-PARAM-ON-RETURN-WRITERS-2` | More provider writers declared in the return-correlated form |
| [OUT-PARAM-UNCONDITIONAL-WRITERS](../out-param-unconditional-writers/README.md) | `OUT-PARAM-UNCONDITIONAL-WRITERS` | `ensures normal resource_written(p)` (C04.2) for unconditional writers |

USER DECISIONS 2026-12-15/16: "Yup, we inject both two census and
implementation cards to the current cycle. launch them."; "Land 4, narrow
FQ-56"; "Land it when the gate passes and clean up".

## Decisions

- **FQ-56 narrowed before landing.** Merged at its first tip, FQ-56 turned
  the pinned Safe callers of `flb_input_name` and `flb_output_name` Unknown.
  The landed tip compares a declared `Derived` result over an ordinary `None`
  result against the validated rule 119 route; both pinned tests pass
  unchanged from main, and `LOADER-ABI-MODES-REFINEMENT-ORDERING` is narrowed
  to five withdrawals.
- **Integration fix `946e332d0` — the two `resource_written` forms.** The
  merged loader accepts both the unconditional `ensures normal
  resource_written(p)` and the return-correlated `resource_on_return(...,
  resource_written(p))`, keeping both schema fields (`written`,
  `written_on_return`). A parameter carrying both is refused: the
  unconditional form already covers every return. The on-return card's test
  case that refused the bare form was replaced by the spellings that still
  refuse; a new test covers both forms and their exclusion.
- **Integration fix `2e11d7902` — provider pin lock.** Taking main's side of
  `quirin-provider-cmetrics/contracts.lock` had dropped the writers-2 card's
  four pins; they are restored by a three-way union keyed on function, and
  `contracts.py sync` updated the cmetrics settings and manifest digest. No
  `contract-inventory.lock` moved; no resource-view exclusion was needed.
- **`source_observations.rs`.** The out-parameter clearing sits on main's
  rules 11rb and 11rc; where both supplied protected-witness and loop-drop
  logic, main's is kept, so a named status reaches rule 123's written loop only
  through a protected witness.
- **Amendments.** The on-return card's `register` of
  `SOURCE-REVIEW-RELATIONAL-STATUS-WITNESS` was dropped: FQ14 already
  registered and retired it. `RETURN-CORRELATED-WRITE-FOR-CONDITION` says
  `ForStmt` takes the generic loop arm; on main it has its own rule 11rc arm,
  which still never applies `on_edge` to the condition, so the gap stands.
- **Measured figures.** The out-parameter cards' row counts were measured
  separately against base `7fce426f2`; with main's rule 11rb narrowing and
  all three cards together the merged figures may differ, and were not
  re-measured here.
- **Read census.** The batch's new test units took the gate read census to 51
  unobserved units, over the cap of 50; `b9758c32f` records the 51 (all traced
  ok), 800 of 800.
- **Lean count.** 692 → 693; the STATUS row now cites this gate, and the
  acceptance matrix was regenerated.

## Landing gate

`scripts/gate_scope.py --base 56f0bf31b --full --landing` through
`private/toolchain/env.sh` on `2e11d7902`:

- Rust: 11,518 passed, 0 failed, 27 ignored.
- Providers: 228 passed, 0 failed, 1 ignored; provider fmt, Clippy, package
  build and verify exit 0.
- Lean: 693 audits.
- fmt, Clippy and both reevaluation examples exit 0.
- Python: 938 tests, 2 failures: the expected
  `test_the_derived_facts_are_recomputed_rather_than_carried` (the Lean count
  moved) and `test_the_census_covers_the_suite` (fixed by the census
  refresh). After the matrix was regenerated on the records commit the suite
  was rerun with `QUIRIN_LANDING_GATE=1`.

The [gate record](integration/gate.json) holds the figures.
