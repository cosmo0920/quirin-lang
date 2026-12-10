# R135-INTEGRATION: integration decisions for batch r135

This page records what the integrator changed while assembling
`integrate/r135`, beyond merging the cards, and the landing gate.

## Contents

Batch r135 works on the Fluent Bit input/output control core at
`1a9b0d532` (`src/flb_task.c`, `src/flb_input_chunk.c`,
`src/flb_storage.c`, `src/flb_engine.c`, `src/flb_output.c`,
`src/flb_input.c` and `plugins/in_tail/tail_file.c`). Every card started
from main `6ac9abc02`, and was written by a headless Antigravity (`agy -p`)
session. The batch was rebased with `--rebase-merges` onto the main CI fix
as it moved, and last onto `fe5bb6765`.

| Card | Change | Rule | Lean module |
|---|---|---|---|
| [R135-1](../r135-1-chunkio-stats-stream-getpid/README.md) | contracts for `cio_stats_get`, `cio_stream_get` (`chunkio/resource_content.qv`) and `getpid` (`libc/unistd.qv`) | none | none |
| [R135-2](../r135-2-bound-untracked-store-address/README.md) | bound-untracked scalar member stores and single-hop borrowed member addresses | 118 | `QCore.BoundUntrackedStoreAndAddress` |
| [R135-3](../r135-3-derived-member-return/README.md) | derived member returns published as `Derived(Borrowed, nullable)` | 119 | `QCore.DerivedMemberReturn` |
| [R135-4](../r135-4-derived-null-premise-literal/README.md) | `Derived(Borrowed)` null premise and read-only literal fallback | 120 | `QCore.DerivedNullPremiseAndLiteralFallback` |
| [R135-5](../r135-5-borrowed-actual-decay-cast/README.md) | borrowed-actual scalar array decay and `(void *)&scalar` | 121 | `QCore.BorrowedActualArrayDecayAndScalarCast` |

USER DECISIONS 2026-12-10 and 2026-12-11: the cards ran only scoped tests
and no full gate. One full gate ran on the merged tip. The user asked for
the batch to be rebased onto the fixed main and regated, and then to land.

## Decisions

- **Main CI fix first.** While the batch was being assembled, main's CI
  failed. The fix landed on its own (`fe5bb6765`, record
  [main-ci-fix-4f445af21](../main-ci-fix-4f445af21/gate.json)), and the batch
  was rebased onto it. The batch's earlier copies of those fix commits
  dropped out in the rebase.
- **`custody_free_copy.rs` (rebase conflict).** Main added `const_cursors`
  (`QCore.ConstScalarCursor`) to `CustodyFreeCopies`, and the CI fix made a
  cursor's call argument admissible only at a contracted `Borrowed`
  parameter. R135-4 added `literal_fallback_formals` (rule 120b) to the same
  struct. The resolution keeps both fields, both in `is_empty`, both
  constructors, `is_const_cursor` and `admits_literal_fallback`. The unit
  test sample sets both. The resolved file differs from the pre-rebase
  resolution only by main's contracted call-argument check.
- **Pinned tests changed by the cards.** R135-2 flips
  `indirect_chain_access.rs`, and R135-3 flips four pinned expectations and
  rewrites two negative inputs in `return_position_pointer_leaf.rs` to a
  shape the new rule still refuses. Each flip is an `Unknown` to `Safe` move
  the card's rule names. Both were reviewed at hand-back.
- **Generated files.** The rule docs, report indexes and Lean roots were
  regenerated after each rebase. Main added no rules, so 118–121 keep their
  numbers.

## Landing gate

One full landing gate ran on the merged tip, through `gate_scope.py --full --landing` (base `fe5bb6765`) and the private toolchain, on `2b2fdf807`. 13 of 14 steps exit 0. Rust: 742 units, 10968 passed, 0 failed, 25 ignored. fmt, Clippy and both reevaluation examples exit 0. Lean: `check_lean_audits.py` exits 0 (605 audits; the batch adds 4). Provider package build and verify exit 0. Provider tests: 215 passed, 1 ignored. Provider fmt and Clippy exit 0. Python: 860 of 861 pass. The failure is `test_the_derived_facts_are_recomputed_rather_than_carried`, because the committed matrix still says 601 Lean audits and the tip has 605. The landing sequence regenerates the matrix, and the suite is rerun after the records commit.

An earlier full gate on the pre-rebase tip is under `private/r135-gates/full-1`; the landing gate is `private/r135-gates/full-2`.

## For the user

- **Measured effect (cards' scoped audits at `1a9b0d532`).**
  - R135-1: `flb_storage_chunk_count`, `flb_storage_metrics_update`,
    `flb_tail_file_name` and `generate_chunk_name` move to Safe.
  - R135-2: `flb_task_route_defer`, `flb_task_route_queue`,
    `flb_task_route_complete` and `flb_task_route_unqueue` move to Safe.
  - R135-3: `flb_output_name`, `get_input_chunk_source_name`,
    `flb_input_name`, `flb_input_event_loop_get` and
    `flb_input_collector_get_event` move to Safe.
  - R135-4: `flb_input_chunk_get_event_type` and `sanitize_name_component`
    move to Safe.
  - R135-5: `flb_input_chunk_has_overlimit_routes` and
    `flb_input_name_exists` move to Safe.
  - Each card reports 0 regressions in its scoped files. The combined route
    effect is not measured here; `land.py publish` is still owed.
- **Still Unknown.** `flb_engine_failed` and `flb_output_task_flush_error`
  keep their other blockers (`close` on `ch_notif`, `flb_log_p`), per R135-5.
- **Follow-ups:** the cards' follow-on lists, and the TA-1 adversarial
  corpus (`pending_rule_refs` for rules 118–121), which is promoted when
  that card merges.
