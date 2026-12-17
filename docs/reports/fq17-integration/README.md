# FQ17-INTEGRATION: FQ-64, FQ-66, FQ-68, FQ-69, FQ-72 and the r0.3 conformance reconciliation

This page records what the integrator did while assembling `integrate/fq17`,
beyond merging the cards, and the landing gate.

## Contents

Six branches merged with `--no-ff` onto main `892c0d37b`, in this order:

| Card | Follow-up | Outcome |
|---|---|---|
| [FQ-66](../fq-66-w45-tsan-quiet-wait-enforced-behavioural/README.md) | `W45-TSAN-QUIET-WAIT-ENFORCED-BEHAVIOURALLY` | Every wait loop in the TSan headers is shape-checked to poll quietly; registers `TSAN-LOCK-SPIN-QUIETNESS-UNMEASURED` |
| [FQ-68](../fq-68-return-call-whole-expression-single-witn/README.md) | `RETURN-CALL-WHOLE-EXPRESSION-SINGLE-WITNESS` | A second witness row for `return_call::whole_expression_call`; it goes red under the check's removal on its own |
| [FQ-69](../fq-69-w47-condvar-join-respawn-collapse/README.md) | `W47-CONDVAR-JOIN-RESPAWN-COLLAPSE` | Rule 10q's C5 reader marks a path unresolved when it respawns an entry that may still run; registers `W47-LIFECYCLE-CENSUS-RELEASES-AFTER-DESTROY` |
| [FQ-72](../fq-72-w47-configured-reading-multi-command-own/README.md) | `W47-CONFIGURED-READING-MULTI-COMMAND-OWNED` | Rule 10p's configured reading keeps one `-D` set per compile command instead of intersecting them |
| [FQ-64](../fq-64-null-member-whole-object-writes/README.md) | `NULL-MEMBER-WHOLE-OBJECT-WRITES` | Rule 14t records attributable whole-object writes, which withdraw a member declaration for the run; registers `NULL-MEMBER-ENCLOSING-OBJECT-WRITES` |
| [CONFORMANCE-RECONCILIATION](../conformance-reconciliation/README.md) | — | The r0.3 acceptance record re-read; eleven areas close, full conformance stays false; registers sixteen `CONF-*` trackers and amends `MUTEX-SHARE-CROSS-TASK-BUFFER` and `P03-F-O` |

USER DIRECTION 2026-12-13 (recorded by FQ-68): "launch one card per remaining
named follow-up".

## Decisions

- **Merges.** Every conflict was in the generated indexes and
  `proof/QCore.lean`; all were regenerated. No source conflict and no
  integration fix commit.
- **Amendments.** All six `integration-amendments.json` files applied in
  merge order with `--profiles-base origin/main`, unfiltered: no register
  duplicated an id already registered or retired. Five follow-ups retired
  (`W45-TSAN-QUIET-WAIT-ENFORCED-BEHAVIOURALLY`,
  `RETURN-CALL-WHOLE-EXPRESSION-SINGLE-WITNESS`,
  `W47-CONDVAR-JOIN-RESPAWN-COLLAPSE`,
  `W47-CONFIGURED-READING-MULTI-COMMAND-OWNED`,
  `NULL-MEMBER-WHOLE-OBJECT-WRITES`), nineteen registered
  (`TSAN-LOCK-SPIN-QUIETNESS-UNMEASURED`,
  `W47-LIFECYCLE-CENSUS-RELEASES-AFTER-DESTROY`,
  `NULL-MEMBER-ENCLOSING-OBJECT-WRITES` and the sixteen `CONF-*` trackers)
  and two amended in place (`MUTEX-SHARE-CROSS-TASK-BUFFER`, `P03-F-O`); the
  matrix holds 1,129 follow-ups before and 1,143 after.
- **Registered follow-ups.** CONFORMANCE-RECONCILIATION left STATUS's figure
  for the integrator. It is re-derived as `len(named_followups)` of the
  acceptance matrix, the reading of
  [`rederive.py`](../status-compact/scripts/rederive.py): 1,143. The figure
  it replaces, 1,169, already disagreed with the matrix (1,129) before this
  batch.
- **Lean count.** 695 → 696 (`QCore.NullMemberWholeObject`, FQ-64; FQ-69
  and FQ-72 extend existing audits); the STATUS row now cites this gate, and
  the acceptance matrix was regenerated.
- **Card gates.** FQ-69's scoped card gate failed only on two
  `crates/qcore-audit` c99 dialect tests that still expected `-std=c99` to be
  refused; its base `f1d65b9b5` admitted c99 without updating them. Main
  fixed them in `ab2109b6f`, which this branch contains, and they pass in
  this gate. FQ-72's card gate never ran its rust-suite (it stayed queued in
  the shared slot queue); this full gate covers it.

## Landing gate

`scripts/gate_scope.py --base 56f0bf31b --full --landing` through
`private/toolchain/env.sh` on `2d34eb02a`:

- Rust: 802 units, 11,556 passed, 0 failed, 27 ignored.
- fmt, Clippy, both reevaluation examples and the submodule check exit 0.
- Lean: 696 audits.
- Provider fmt, Clippy, package build, verify-all and verify exit 0.
- Provider tests: 231 passed, 0 failed, 1 ignored.
- Python: 938 tests, 1 failure: the expected
  `test_the_derived_facts_are_recomputed_rather_than_carried` (the Lean count
  moved). After the matrix was regenerated on the records commit the suite was
  rerun with `QUIRIN_LANDING_GATE=1`.

The [gate record](integration/gate.json) holds the figures; the raw record is
`private/fq17-gates/full/gate.json`. `land.py publish` is owed.
