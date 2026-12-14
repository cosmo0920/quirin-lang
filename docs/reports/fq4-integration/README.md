# FQ4-INTEGRATION: five named follow-ups (FQ batch 4)

This page records what the integrator did while assembling `integrate/fq4`,
beyond merging the cards, and the landing gate.

## Contents

Five cards merged with `--no-ff` onto main `7990ad584`:

| Card | Base | Follow-up | Outcome |
|---|---|---|---|
| [FQ-16](../fq-16-rk-op-err-destroy-contract/README.md) | `b5b08dea4` | `RK-OP-ERR-DESTROY-CONTRACT` | librdkafka `rd_kafka_op_err_destroy` contract, its premise stated undecomposed; registers `RK-MOCK-NESTED-RETURN-MEMBER-ACTUAL` and `RK-OP-DESTROY-FORMAL-IDENTITY` |
| [FQ-17](../fq-17-k3-self-or-literal-errmsg-store/README.md) | `b5b08dea4` | `K3-SELF-OR-LITERAL-ERRMSG-STORE` | Rule 10v reads `P = P ? P : N` as self-or-neutral; nanopb `decode_pointer_field` Unknown → Safe; cg08 moves to a verdict lock |
| [FQ-18](../fq-18-ag3-errno-return/README.md) | `b5b08dea4` | `AG3-ERRNO-RETURN` | `return errno;` read as a scalar accessor return; registers `AG3-ERRNO-RETURN-READING-BINDING` and `AG3-ERRNO-RETURN-BARE-SPELLING` |
| [FQ-19](../fq-19-tokenizer-negative-operand-decrement/README.md) | `b5b08dea4` | `TOKENIZER-NEGATIVE-OPERAND-DECREMENT` | A negative operand is no decrement; registers `TOKENIZER-STEP-ADJACENCY-OTHER-READERS` |
| [FQ-20](../fq-20-scalar-forms-for-clause-comma/README.md) | `1e576b48c` | `SCALAR-FORMS-FOR-CLAUSE-COMMA` | Rule 41 reads a for-clause comma as its operands in order; `scalar_statement_forms` moves to a verdict lock |

USER DECISIONS 2026-12-13/14: "Use Claude subagents for the remaining cards
up to 5 cards"; "Land it when the gate passes and clean up".

## Decisions

- **Hand-resolved merge conflicts.** Beyond the regenerated generated files:
  - `providers/qcore-provider-librdkafka/src/main.rs`: FQ-15 (on main, 224
    premises) and FQ-16 (one more premise) both moved the premise count
    assertion. The merge keeps both comments and asserts 225;
    `providers/contracts.py check` exits 0 and `sync` writes nothing.
  - `crates/qcore-c-gateway/tests/scalar_statement_forms.rs`: FQ-20 migrated
    the suite to a verdict lock while FQ-19 appended two legacy-pinned tests
    (`a_negative_operand_is_not_a_decrement`,
    `an_adjacent_sign_pair_stays_a_step`). Both tests are kept and replayed
    through FQ-20's lock (commit `9e5cefa6e`); the lock now holds 26 cases, and
    its four new entries reproduce FQ-19's pins (Unknown `llabs`, Safe,
    Unknown step, Safe).
  - `docs/reports/libc-reading-site-evidence/bindings.json`: FQ-19 and FQ-20
    each re-pinned the scalar-reader digest for their own edit; the merged
    file's whole-file digest is pinned
    (`37c4809204b58728ca8e69922e2d17fd253feb4bca06d7c1a2d8d0b1d0fb8752`).
- **Stale status edit.** FQ-17's amendment moved the STATUS Lean row 656 →
  657 from its base; main read 660 at merge time. The edit was rewritten to
  660 → 663, the merged tip's audited count.
- **Lean count.** 660 → 663; the STATUS row now cites this gate, and the
  acceptance matrix was regenerated.

## Landing gate

`scripts/gate_scope.py --base 56f0bf31b --full --landing` through
`private/toolchain/env.sh` on `9e5cefa6e`:

- Rust: 772 units, 11,221 passed, 0 failed, 25 ignored.
- Providers: 224 passed, 0 failed, 1 ignored; provider fmt, Clippy, package
  build and verify exit 0.
- Lean: 663 audits.
- fmt, Clippy and both reevaluation examples exit 0.
- Python: 933 tests, 1 failure, the expected
  `test_the_derived_facts_are_recomputed_rather_than_carried` (the Lean count
  moved); after the matrix was regenerated on the records commit the suite was
  rerun with `QUIRIN_LANDING_GATE=1`.

The [gate record](integration/gate.json) holds the figures.
