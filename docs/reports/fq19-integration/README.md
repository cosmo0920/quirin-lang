# FQ19-INTEGRATION: FQ-75, FQ-76, FQ-77, FQ-78 and FQ-79

This page records what the integrator did while assembling `integrate/fq19`,
beyond merging the cards, and the landing gate.

## Contents

Five branches merged with `--no-ff` onto main `0be5d30d6`, in this order:

| Card | Follow-up | Outcome |
|---|---|---|
| [FQ-76](../fq-76-handoff-invoker-converted-result/README.md) | `HANDOFF-INVOKER-CONVERTED-RESULT` | Already discharged in code by main's `a5e4d39d8`; binds `check_path` and `direct_admission` to `QCore.ReturnCodeHandOff.siteAdmitted` through single-source vectors and enrols a never-Safe case; registers `HANDOFF-BRANCH-OWNER-VECTORS-HAND-COPIED` |
| [FQ-77](../fq-77-scalar-route-branch-pruning-unproved/README.md) | `SCALAR-ROUTE-BRANCH-PRUNING-UNPROVED` | `QCore.ScalarRouteBranchPruning` proves `refine_pointer_null`'s pruning sound under `AbstractionSound`; amends `SCALAR-ROUTE-BACK-EDGE-UNDEFENDED`; registers `FQ77-PRUNING-NARROWS-INFERRED-RELEASE` and `FQ77-NOPRUNE-MOVES-WITHOUT-CENSUS-ROW` |
| [FQ-75](../fq-75-w47-parenthesised-write-readers/README.md) | `W47-PARENTHESISED-WRITE-READERS` | The token-adjacency write readers take parenthesised writes as written; two cursor fixtures move `Safe` → `Unknown` by design; registers `FQ75-OTHER-ADJACENCY-WRITE-READERS` |
| [FQ-78](../fq-78-w47-publication-nested-store-reader/README.md) | `W47-PUBLICATION-NESTED-STORE-READER` | The continued-access publication record reads nested stores through rule 10o's token reader; no verdict head moves |
| [FQ-79](../fq-79-null-member-copy-test-path/README.md) | `NULL-MEMBER-COPY-TEST-PATH` | The null walk links a tracked copy to its memory path, so a tested copy discharges rule 14z's scope-entry check; the follow-up is amended, not retired |

USER DIRECTION 2026-12-13: "launch one card per remaining named follow-up".

## Decisions

- **Merges.** Every conflict was in an appended list or a generated file:
  appended cases of `adversarial_never_safe.json`, merged by case id (78 on
  main, 84 after), the appended `rule_entry_points.rs` list (unioned), and
  generated indexes (regenerated). No source conflict and no integration fix
  commit.
- **Amendments.** All five `integration-amendments.json` files applied in
  merge order with `--profiles-base origin/main`. FQ-76's, FQ-75's and
  FQ-79's applied unfiltered; FQ-77's and FQ-78's through filtered copies
  under `private/amend/` that drop one register each and keep every other
  entry:
  - FQ-77's register of `JOINED-LEAK-REPLAY-DIVERGES-AT-BASE` and
  - FQ-78's register of `FQ78-SCALAR-FLAG-LOOP-REPLAY-ASSERT`.

  Both describe the same regression: the seven tests broken by main's
  `fa88eb594` at the joined-leak replay's debug assertion. It was fixed and
  recorded on main by
  [FIX-SCALAR-FLAG-LOOP-REPLAY](../fix-scalar-flag-loop-replay/README.md),
  landed with [fq18](../fq18-integration/README.md), whose record asked
  this integrator to drop FQ-78's register. No other register duplicated an
  id already in the ledger. Four follow-ups retired
  (`HANDOFF-INVOKER-CONVERTED-RESULT`,
  `SCALAR-ROUTE-BRANCH-PRUNING-UNPROVED`,
  `W47-PARENTHESISED-WRITE-READERS`,
  `W47-PUBLICATION-NESTED-STORE-READER`), four registered
  (`HANDOFF-BRANCH-OWNER-VECTORS-HAND-COPIED`,
  `FQ77-PRUNING-NARROWS-INFERRED-RELEASE`,
  `FQ77-NOPRUNE-MOVES-WITHOUT-CENSUS-ROW`,
  `FQ75-OTHER-ADJACENCY-WRITE-READERS`) and two amended in place
  (`SCALAR-ROUTE-BACK-EDGE-UNDEFENDED`, `NULL-MEMBER-COPY-TEST-PATH`); the
  matrix holds 1,145 follow-ups before and after. STATUS's registered
  follow-ups are re-derived as `len(named_followups)`, the reading of
  [`rederive.py`](../status-compact/scripts/rederive.py): 1,145.
- **Intended verdict moves.** FQ-75 moves two fixtures of its locked suite
  `fq75_parenthesised_write_readers` from `Safe` to `Unknown`: a body
  writing its intrusive-list cursor as `(it) = it->next`, which the
  iteration route had admitted on a false P-ILI-BODY premise. This is a
  move toward fail-closed; no existing lock moved.
- **FQ-79 slice re-measurement.** Not run (queue-bound); the card amends
  `NULL-MEMBER-COPY-TEST-PATH` to that measurement and does not retire it.
- **Lean count.** 698 → 702 (`AuditScalarRouteBranchPruning`, FQ-77;
  `AuditParenthesisedWriteReaders`, FQ-75;
  `AuditPublicationNestedStoreReader`, FQ-78; `AuditNullMemberCopy`, FQ-79;
  FQ-76 extends `AuditReturnCodeHandOff`); the STATUS row now cites this
  gate, and the acceptance matrix was regenerated.
- **Card gates.** FQ-75's, FQ-76's and FQ-79's card gates never ran their
  rust-suite step (they stayed in the shared slot queue). FQ-77's and
  FQ-78's card gates failed only on the seven tests broken by `fa88eb594`,
  fixed on main by FIX-SCALAR-FLAG-LOOP-REPLAY before this batch's base.
  This full gate covers all of them, with no failure.

## Landing gate

`scripts/gate_scope.py --base 56f0bf31b --full --landing` through
`private/toolchain/env.sh` on `7e16d1fe3`:

- Rust: 810 units, 11,633 passed, 0 failed, 27 ignored.
- fmt, Clippy, both reevaluation examples and the submodule check exit 0.
- Lean: 702 audits.
- Provider fmt, Clippy, package build, verify-all and verify exit 0.
- Provider tests: 231 passed, 0 failed, 1 ignored.
- Python: 938 tests, 1 failure: the expected
  `test_the_derived_facts_are_recomputed_rather_than_carried` (the Lean count
  moved). After the matrix was regenerated on the records commit the suite was
  rerun with `QUIRIN_LANDING_GATE=1`.

The [gate record](integration/gate.json) holds the figures; the raw record is
`private/fq19-gates/full/gate.json` and the gate's stdout
`private/fq19-gate.stdout.log`. `land.py publish` is owed.
