# FQ3-INTEGRATION: five named follow-ups (FQ batch 3)

This page records what the integrator did while assembling `integrate/fq3`,
beyond merging the cards, and the landing gate.

## Contents

Five cards merged with `--no-ff` onto main `31a4bc13c`:

| Card | Base | Follow-up | Outcome |
|---|---|---|---|
| [FQ-11](../fq-11-k6-return-identity-cast/README.md) | `bfdd25118` | `K6-RETURN-IDENTITY-CAST` | Rule 10k (2) reads an identity-preserving explicit cast of a returned pointer read as its operand |
| [FQ-12](../fq-12-cg10-w44-typedef-defining-base-actual/README.md) | `bfdd25118` | `CG10-W44-TYPEDEF-DEFINING-BASE-ACTUAL` | Rule 61a reads `B->F` through a defining struct alias; three librdkafka compressor rows Unknown → Safe; integration fix below |
| [FQ-13](../fq-13-retention-file-scope-object-address/README.md) | `bfdd25118` | `RETENTION-FILE-SCOPE-OBJECT-ADDRESS` | Rule 12t reads `&G` of a file-scope static object as static storage; Onigmo `compile_fluent_bit` re-pinned Safe |
| [FQ-14](../fq-14-otel-proto-phase-b1-caller-prediction/README.md) | `bfdd25118` | `OTEL-PROTO-PHASE-B1-CALLER-PREDICTION` | Native ASan/LSan witness for ctraces `set_spans`/`set_scope_spans`; registers `OTEL-SCOPE-SPANS-CLEANUP-COUNT` |
| [FQ-15](../fq-15-p0-unit-test-assertion-path-leaks/README.md) | `b5b08dea4` | `P0-UNIT-TEST-ASSERTION-PATH-LEAKS` | librdkafka `ut_ack_get_type` contract; no status move |

USER DECISIONS 2026-12-13/14: "Use Claude subagents for the remaining cards
up to 5 cards"; "Land it when the gate passes and clean up".

## Decisions

- **Hand-resolved merge conflicts.** Beyond the regenerated generated files:
  - `docs/agents/rules/10k.md`: FL-05's amendment of (3) (casts at call
    actuals, already on main) and FQ-11's amendment of (2) (casts at returns)
    both appended a paragraph. Both are kept; FQ-11's sentence naming the
    owners of the call-actual position now also names FL-05's amendment.
  - `crates/qcore-c-gateway/tests/fixtures/adversarial_never_safe.json`: the
    union by case id of main's cases (FQ-05's rule 74va) and FQ-12's two
    rule 61a cases, written in the file's own JSON format.
  - `crates/qcore-c-gateway/tests/support/rule_entry_points.rs`: both entry
    points kept (74va, then 61a).
- **Integration defect and fix (`901401725`).** The first landing gate on the
  merged tip `dd17d6893` failed FL-05's
  `fl_05_typed_actual_cast_sizeof` (2 tests): the control
  `d_len((mtx_t *)t->data)` (typedef'd union pointee) and the punned
  `d_len((int *)t->next)`, both through a typedef-spelled base `t_t *t`,
  became Safe. FQ-12 branched before FL-05 landed, so its card gate never ran
  these controls. Bisected to FQ-12's merge (`9b9ae6a21`; `7aa82fa47` passes).
  Cause: hook H-U (rule 12h (3)) removes the cast and lowers the uncast
  statement, and rule 61a then admitted the bare `t->data`. Fix: rule 61a reads
  no alias inside H-U's uncast statement; three locked controls in FQ-12's
  suite; two Lean theorems in `QCore.TypedefAliasActual`; FQ-12's report
  records the fix ("Integration fix (FL-05 cast boundary)").
- **Recorded divergence.** Through the keyword spelling `struct t *t`, both
  casts are Safe on main under rule 12h (3)'s table, which admits punned views
  and union pointees at a call actual. USER DECISION 2026-12-14: "Yes, make a
  card to narrow rule 12h (3)"; the card (R12H-NARROW) follows this landing.
- **Lean count.** 657 → 660 (FQ-12, FQ-13 and FQ-14 add audited modules); the
  STATUS row now cites this gate, and the acceptance matrix was regenerated.

## Landing gate

`scripts/gate_scope.py --base 56f0bf31b --full --landing` through
`private/toolchain/env.sh` on the fixed tip `901401725`:

- Rust: 770 units, 11,178 passed, 0 failed, 25 ignored.
- Providers: 224 passed, 0 failed, 1 ignored; provider fmt, Clippy, package
  build and verify exit 0.
- Lean: 660 audits.
- fmt, Clippy and both reevaluation examples exit 0.
- Python: 933 tests, 1 failure, the expected
  `test_the_derived_facts_are_recomputed_rather_than_carried` (the Lean count
  moved); after the matrix was regenerated on the records commit the suite was
  rerun with `QUIRIN_LANDING_GATE=1`.

The [gate record](integration/gate.json) holds the figures.
