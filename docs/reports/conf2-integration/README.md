# CONF2-INTEGRATION: CONF-09, CONF-10, CONF-08 and CONF-06

This page records what the integrator did while assembling `integrate/conf2`,
beyond merging the cards, and the landing gate.

## Contents

Four branches merged with `--no-ff` onto main `0a17d0991`, in this order:

| Card | Follow-up | Outcome |
|---|---|---|
| [CONF-09](../conf-09-conf-obligation-audits/README.md) | `CONF-OBLIGATION-AUDITS` | E01-F2/F3/F4 and E02-F1/F2/F3 audited for the v3 unit-result, chunk-lifecycle and observation-hook capabilities and the unix process transport (172 rows); the 4 accepted mutations at base (task/inventory mispairing in the W3 replay checkers) are repaired, 0 at tip |
| [CONF-10](../conf-10-mutex-share-cross-task-buffer/README.md) | `MUTEX-SHARE-CROSS-TASK-BUFFER` (amended) | `qcore_core::task_mutex_share` composes `ScopedTaskLedger` with `CheckedMutexInvariantV1` over one trace at the model level (`QCore.TaskMutexShare`); registers `MUTEX-SHARE-CROSS-TASK-BUFFER-SOURCE` for the source half |
| [CONF-08](../conf-08-conf-gateway-file-transport/README.md) | `CONF-GATEWAY-FILE-TRANSPORT` | A declared file's `__builtin_FILE`/`__builtin_FILE_NAME` are answered from its spelled input through `-fmacro-prefix-map` (rule 11ab, `QCore.SourceLocationBuiltins`); registers `CONF-GATEWAY-FILE-TRANSPORT-MARKED-FRONTEND` and `CONF-GATEWAY-SOURCE-LINE-BUILTINS` |
| [CONF-06](../conf-06-conf-diagnostic-goldens-open-codes/README.md) | `CONF-DIAGNOSTIC-GOLDENS-OPEN-CODES` | The diagnostic-golden ledger has no open code: 128/167 primary, 4 secondary, 28 model-API-only, 145 (route, code) pairs pinned; registers `ERROR-REGION-Q309-WITNESS` |

## Decisions

- **Merges.** Every conflict was in the generated `docs/reports/INDEX.md` and
  `docs/reports/README.md` (regenerated). No source conflict and no
  integration commit.
- **Amendments.** All four `integration-amendments.json` files applied
  unchanged in merge order with `--profiles-base origin/main`; none
  re-registered an id already present, so no filtered copy was needed. Three
  follow-ups retired (`CONF-OBLIGATION-AUDITS`, `CONF-GATEWAY-FILE-TRANSPORT`,
  `CONF-DIAGNOSTIC-GOLDENS-OPEN-CODES`), four registered
  (`MUTEX-SHARE-CROSS-TASK-BUFFER-SOURCE`,
  `CONF-GATEWAY-FILE-TRANSPORT-MARKED-FRONTEND`,
  `CONF-GATEWAY-SOURCE-LINE-BUILTINS`, `ERROR-REGION-Q309-WITNESS`) and one
  amended (`MUTEX-SHARE-CROSS-TASK-BUFFER`); the matrix holds 1,141
  follow-ups before and 1,142 after. STATUS's registered follow-ups are
  re-derived as `len(named_followups)`: 1,142.
- **Requirement rows.** The amendments schema has no operation for them, so
  the cards' stated edits were made by hand in
  `docs/reviews/r0_3/acceptance_matrix.json` and their mirrors in
  `docs/reviews/r0_3/acceptance.json`, in the cards' proposed words:
  - CONF-09: R08's E01/E02 sentence (both files) and `wave_evidence`/`evidence`;
    W04's two sentences, `implemented_profile`, `mechanized` (now `executed`,
    `proof/AuditCycle20.lean`) and `wave_evidence`. The rank-8 queue entry
    closes.
  - CONF-10: R02's and R03's mutex-composition sentences (both files) and
    their `evidence`; the rank-9 queue entry's status and evidence are
    replaced and it gains the tracker `MUTEX-SHARE-CROSS-TASK-BUFFER-SOURCE`.
  - CONF-08: R10's standard-input sentence (both files). The card offered
    removing the rank-7 entry or keeping R10's residual at that rank; the
    entry is replaced by its successor `CONF-GATEWAY-FILE-TRANSPORT-MARKED-FRONTEND`
    (row R10), as CONF1-INTEGRATION did for rank 3, and
    `CONF-GATEWAY-FILE-TRANSPORT` is closed with both registered remainders as
    residual trackers.
  - CONF-06: R09's golden-corpus sentence (both files) and its `evidence`;
    R04 is unchanged. The rank-3 queue entry closes, with
    `ERROR-REGION-Q309-WITNESS` as residual tracker.
  - **Reconciliation.** Every edit found its expected text exactly once. The
    four cards edit disjoint rows, and no card's edit had already been
    applied. The matrix's R02 text carries an older sanitized-native sentence
    than `acceptance.json` (a drift predating this batch); only CONF-10's
    sentence was edited in each, and the drift is left as found.
- **Intended verdict moves.** CONF-08 moves two pinned tests by design:
  `compile_options`' declared unit is now admitted, and `configured_cli`'s unit
  stays Unknown on the resource route's `SourceLocExpr` boundary instead of the
  input-identity refusal. CONF-09, CONF-10 and CONF-06 move no pinned verdict.
- **Lean count.** 704 → 706: CONF-08's `AuditSourceLocationBuiltins` and
  CONF-10's `AuditTaskMutexShare` (CONF-09 adds theorems to the existing
  `AuditCycle20.lean`). The STATUS row now cites this gate.

## Landing gate

`scripts/gate_scope.py --base 56f0bf31b --full --landing` through
`private/toolchain/env.sh` on `fa5ed5b1c`, overall exit 1:

| Step | Exit | Counts |
|---|---:|---|
| submodules | 0 | 1 |
| fmt, Clippy | 0 | |
| rust-suite | 0 | 823 units, 11,762 passed, 0 failed, 27 ignored |
| reevaluation_probe, reevaluation_followup | 0 | |
| Lean | 0 | 706 audits |
| Python | 1 | 938 tests; one failure, `test_build_matrix_sections.test_the_derived_facts_are_recomputed_rather_than_carried` (committed matrix 704 Lean audits, 706 on disk), fixed by this records commit |
| provider package build, verify-all, verify, fmt, Clippy | 0 | |
| provider-test | 0 | 237 passed, 0 failed, 1 ignored |

Python is rerun on the records commit with `QUIRIN_LANDING_GATE=1`.

The [gate record](integration/gate.json) holds the figures; the raw record is
`private/conf2-gates/full/gate.json` and the gate's stdout
`private/conf2-gate.stdout.log`. `land.py publish` is owed.
