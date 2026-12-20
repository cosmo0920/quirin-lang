# CONF3-INTEGRATION: CONF-11, CONF-14, CONF-13, CONF-12 and CONF-15

This page records what the integrator did while assembling `integrate/conf3`,
beyond merging the cards, and the landing gate.

## Contents

Five branches merged with `--no-ff` onto main `ca5fc96e1`, in this order:

| Card | Follow-up | Outcome |
|---|---|---|
| [CONF-11](../conf-11-conf-gateway-source-line-builtins/README.md) | `CONF-GATEWAY-SOURCE-LINE-BUILTINS` | `__builtin_LINE` and `__builtin_COLUMN` are refused on every route but `HistoricalStdin`, since the frontend answers them from `-E -P` coordinates, not the source file's (rule 11ab amended, `QCore.SourceLocationBuiltins`, 24 decision-vector rows); registers `CONF-GATEWAY-SOURCE-LINE-MARKED-FRONTEND` and `MEMBER-PREPASS-SOURCE-LOCATION-FALLBACK` |
| [CONF-14](../conf-14-conf-source-loop-bounds/README.md) | `CONF-SOURCE-LOOP-BOUNDS` | `source.loop-summary.v1` lowers `[| #summarize |] for NAME in 0..BOUND` on the sequential route to `LoopBoundEvidence` and `summarize_general_loop` (a count is `Exact`, a fixed-width parameter `AtMost(TYPE::MAX)`; `QCore.SourceLoopSummary`); registers `LOOP-SUMMARY-ITERATION-IDENTITY`, `LOOP-SUMMARY-EMISSION`, `LOOP-SUMMARY-TARGET-WIDTH` and `LOOP-SUMMARY-IN-ARM` |
| [CONF-13](../conf-13-conf-mutex-sync-kinds/README.md) | `CONF-MUTEX-SYNC-KINDS` | Every `UnsupportedSynchronization` kind stays refused at `Q622` with a recorded ground (spec §L16.2, `QCore.MutexSyncKinds`); deadlock freedom is out of scope by decision; registers `MUTEX-CONDVAR-WAIT-ADMISSION` and `MUTEX-TRYLOCK-OUTCOME-BRANCH` |
| [CONF-12](../conf-12-mutex-share-cross-task-buffer-source/README.md) | `MUTEX-SHARE-CROSS-TASK-BUFFER`, `MUTEX-SHARE-CROSS-TASK-BUFFER-SOURCE` | Task-route source reaches CONF-10's task/mutex composition through a check-only frontend lowering (`qcore_frontend::source_task_mutex`, `QCore.TaskMutexShareSource`); `MUTEX_SHARING_GAP` is requestable; registers `MUTEX-SHARE-CROSS-TASK-BUFFER-ROUTE` |
| [CONF-15](../conf-15-conf-nested-workers/README.md) | `CONF-NESTED-WORKERS` | A named worker on the scoped-task route may open its own scope (`ScopedNestedTasksV1`, `QCore.NestedTaskWorkers`, native byte-identical runs); registers `CONF-NESTED-WORKERS-SURFACE` |

## Decisions

- **Merges.** Every conflict was in the generated `docs/reports/INDEX.md`,
  `docs/reports/README.md` and `proof/QCore.lean` (regenerated). No source
  conflict and no integration commit.
- **Amendments.** All five `integration-amendments.json` files applied
  unchanged in merge order with `--profiles-base origin/main`; each retired id
  was present and each registered id absent beforehand, so no filtered copy
  was needed. Six follow-ups retired (`CONF-GATEWAY-SOURCE-LINE-BUILTINS`,
  `CONF-SOURCE-LOOP-BOUNDS`, `CONF-MUTEX-SYNC-KINDS`,
  `MUTEX-SHARE-CROSS-TASK-BUFFER-SOURCE`, `MUTEX-SHARE-CROSS-TASK-BUFFER`,
  `CONF-NESTED-WORKERS`) and ten registered
  (`CONF-GATEWAY-SOURCE-LINE-MARKED-FRONTEND`,
  `MEMBER-PREPASS-SOURCE-LOCATION-FALLBACK`,
  `LOOP-SUMMARY-ITERATION-IDENTITY`, `LOOP-SUMMARY-EMISSION`,
  `LOOP-SUMMARY-TARGET-WIDTH`, `LOOP-SUMMARY-IN-ARM`,
  `MUTEX-CONDVAR-WAIT-ADMISSION`, `MUTEX-TRYLOCK-OUTCOME-BRANCH`,
  `MUTEX-SHARE-CROSS-TASK-BUFFER-ROUTE`, `CONF-NESTED-WORKERS-SURFACE`); the
  matrix holds 1,142 follow-ups before and 1,146 after. STATUS's registered
  follow-ups are re-derived as `len(named_followups)`: 1,146.
- **Requirement rows.** The amendments schema has no operation for them, so
  the cards' stated edits were made by one script, in merge order, each
  against the text left by the previous card and each asserting that its old
  text occurs exactly once in its field and in its file, in the cards' words:
  - CONF-11: R10's `__builtin_LINE`/`__builtin_COLUMN` sentence (both files).
    Of the card's two options for the closed `CONF-GATEWAY-FILE-TRANSPORT`
    entry, its `residual_trackers` replaces
    `CONF-GATEWAY-SOURCE-LINE-BUILTINS` with
    `CONF-GATEWAY-SOURCE-LINE-MARKED-FRONTEND`; no separate closed entry is
    added, since `CONF-GATEWAY-SOURCE-LINE-BUILTINS` was never a ranked queue
    entry.
  - CONF-14 (matrix R06): the source cell moves `absent` → `executed` with
    the card's `test_stage` and note; the mechanized `test_stage` gains
    `proof/AuditSourceLoopSummary.lean`; two `entry_points` are added; the
    `remaining_boundary` sentence is replaced in both files, keeping the
    sentences on `while`, task scopes and identity alternatives. The rank-11
    queue entry closes with the four `LOOP-SUMMARY-*` trackers as residuals.
  - CONF-13: R03's "Still open" clause on deadlock freedom and the refused
    synchronization kinds (both files). The rank-10 queue entry closes with
    `MUTEX-CONDVAR-WAIT-ADMISSION` and `MUTEX-TRYLOCK-OUTCOME-BRANCH` as
    residuals, and `CONF-MUTEX-SYNC-KINDS` leaves the closed T03 entry's
    `residual_trackers`.
  - CONF-12: R02's and R03's composition sentences (both files) and the
    card's report in their `acceptance.json` `evidence` (as CONF-10's was;
    the matrix rows' `wave_evidence` is unchanged). The rank-9 entry
    (`MUTEX-SHARE-CROSS-TASK-BUFFER`) stays open, as the card asks, with its
    status, evidence and trackers (`MUTEX-SHARE-CROSS-TASK-BUFFER-ROUTE`)
    replaced.
  - CONF-15: R02's nested-workers clause (both files). The rank-12 queue
    entry closes with `CONF-NESTED-WORKERS-SURFACE` as residual.
  - **Reconciliation.** Every edit found its expected text exactly once and
    none had already been applied. CONF-13 and CONF-12 both edit R03's
    "Still open" clause: CONF-13's new text ends with CONF-12's old text
    unchanged, so CONF-12's edit applied verbatim afterwards and no edit
    needed composing. CONF-12 and CONF-15 edit disjoint sentences of R02.
    CONF-12's "R04 `residual_trackers`" edit names a field that does not
    exist (no R04 row in either file carries `residual_trackers` or the
    tracker); the only `residual_trackers` list holding
    `MUTEX-SHARE-CROSS-TASK-BUFFER` is the closed T03 entry,
    `closed_followups[4]`, the index CONF-13 cites, and the replacement with
    `MUTEX-SHARE-CROSS-TASK-BUFFER-ROUTE` was made there. The closed T03
    entry's residuals are now `T03-GUARD-JOIN-O` and
    `MUTEX-SHARE-CROSS-TASK-BUFFER-ROUTE`. The `reconciliation_2026_12_17`
    record and the rows' `reconciled_2026_12_17` causes are historical and
    left as written. No other queue entry is renumbered.
  - **R06 status word.** CONF-14 left the status to the integrator. R06 stays
    `repaired_model` in both files, unchanged pending the user's decision on
    whether an executed source cell, with the boundary above, moves it.
- **Intended verdict moves.** None of the five cards moves a pinned verdict,
  lock, digest or CT stage. CONF-13 moves the source form
  `wait MUTEX with GUARD;` from a `Q600` grammar refusal to a `Q622`
  `ConditionVariable` refusal (still refused). CONF-15 re-pinned one probe row
  (`V07-IMPORT c02+import`) in its diagnostic text only, with a `drift`
  attribution; it still refuses at `Q600`.
- **LLP64 scan.** Over the 19 test paths changed since `ca5fc96e1` the scan
  exits 1 with three `host-include` lines, all in
  `compiler/tests/nested_task_workers.rs` (`stdio.h`, `stdlib.h`, `threads.h`
  in the native fault headers of a module compiled only on Linux and macOS).
  CONF-15's report discloses them; `owned_source_tasks.rs` and
  `source_tasks.rs` carry the same advisory class at base. No `size_t`,
  `long` or `unsigned long` spelling hazard is counted, and the other 18
  paths scan clean (exit 0).
- **Lean count.** 707 → 711: CONF-14's `AuditSourceLoopSummary`, CONF-13's
  `AuditMutexSyncKinds`, CONF-12's `AuditTaskMutexShareSource` and CONF-15's
  `AuditNestedTaskWorkers` (CONF-11 adds theorems to the existing
  `QCore.SourceLocationBuiltins`). The STATUS row now cites this gate.

## Landing gate

`scripts/gate_scope.py --base 56f0bf31b --full --landing` through
`private/toolchain/env.sh` on `632a63471`, overall exit 1:

| Step | Exit | Counts |
|---|---:|---|
| submodules | 0 | 1 |
| fmt, Clippy | 0 | |
| rust-suite | 0 | 829 units, 11,842 passed, 0 failed, 27 ignored |
| reevaluation_probe, reevaluation_followup | 0 | |
| Lean | 0 | 711 audits |
| Python | 1 | 938 tests; one failure, `test_build_matrix_sections.test_the_derived_facts_are_recomputed_rather_than_carried` (committed matrix 707 Lean audits, 711 on disk), fixed by this records commit |
| provider package build, verify-all, verify, fmt, Clippy | 0 | |
| provider-test | 0 | 237 passed, 0 failed, 1 ignored |

Python is rerun on the records commit with `QUIRIN_LANDING_GATE=1`.

The [gate record](integration/gate.json) holds the figures; the raw record is
`private/conf3-gates/full/gate.json` and the gate's stdout
`private/conf3-gate.stdout.log`. `land.py publish` is owed.
