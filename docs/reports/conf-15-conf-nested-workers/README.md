# CONF-15: nested workers on the scoped-task route

Card CONF-15, rank 12 of the r0.3 conformance queue
(`docs/reviews/r0_3/acceptance.json` `open_followups`, area
`CONF-NESTED-WORKERS`, row R02). Base `ca5fc96e1`, branch
`card/conf-15-conf-nested-workers`.

**Increment.** A spawned worker may now open its own thread scope. On the
scoped-task route, a **named** worker can spawn named workers and join them,
and the module is published as the new profile `ScopedNestedTasksV1`.

- **The worker's body.** It is checked by the same rules as the entry's body.
  Before the worker exits, every scope it opened must be exited, every child it
  created must be joined, and every share or lease it handed out must be
  reclaimed.
- **The ledger.** The ledger already refused to complete a task that still had
  an open scope, a pending reservation or an unjoined child (`TaskBusy`). That
  guard is now the named decision `completion_admitted`, bound by decision
  vectors to `QCore.NestedTaskWorkers.canComplete`.
- **The Lean model.** It proves that over every reachable run, a joined task's
  whole subtree has already been joined.
- **Task identities.** A task's `k`-th child is task `parent * 256 + k`. Lean
  proves this injective and proves that the root's children keep the
  identities `1, 2, …` they had before.
- **Native runs.** Each admitted program is run natively and compared byte for
  byte with the reference run of its own checked module. Each task gets an
  ordered diagnostic queue that its collector replays, so the output does not
  depend on the schedule.

Leaf-only modules are unchanged: their checking, reference run and emitted
bytes are exactly as before. No pinned verdict, digest or lock moves.

## Check before building

At base the refusal still existed, in two places:

- `crates/qcore-frontend/src/source_tasks.rs`: "spawned workers must be
  first-order leaf functions in this task profile";
- `crates/qcore-core/src/task_execution.rs` `check_function`: "workers must be
  nonrecursive task-free leaves".

The native runtime also assumed leaves. `qcore_task_start` aborts when the
spawning context's `next_task` is 0, which it is in every worker. The follow-up
was therefore open as stated.

The ledger (`ScopedTaskLedger::complete`) already modelled nested scopes, as its
own test `pending_nested_scopes_and_descendants_block_completion` shows. What
was missing was everything above it: the checker, the lowering, the reference
run, the emitter, Lean and a native run.

Three other consumers rely on the leaf premise. Each is kept on the leaf rule
explicitly:

- the composed std-io route (OBS-REORDERING's emitter windows);
- the composed-epoch route's flat epoch (`source_epoch_tasks::ledger`, which
  now also re-checks the premise);
- the F02 trace relation (premise P3, which `AdmittedCausalOrder::derive`
  already re-checks).

## What changed, file by file

**Behaviour changes under `crates/*/src`** (stated prominently, as required):

- **`crates/qcore-core/src/task_execution.rs`.**
  - The per-function leaf refusal is removed.
  - The new `nested_spawn_refusal` makes the module-level decisions for a module
    in which a worker spawns. It refuses:
    - a spawn cycle (recursive or mutual);
    - a chain more than `NESTED_DEPTH_LIMIT = 4` spawns deep;
    - more than `NESTED_ORDINAL_LIMIT = 255` creation sites in one function;
    - the surface the nested runtime does not render: fixed-width values,
      value statements, records, stack cells and raw pointers
      (`CONF-NESTED-WORKERS-SURFACE`).
  - Workers are checked in spawn order (`spawn_order`), so a spawner always
    finds its worker's summary. A leaf-only module keeps its historical order.
  - New public items: `nested_child_identity`, `spawn_graph`,
    `has_nested_workers` and the three limits.
- **`crates/qcore-core/src/scoped_tasks.rs`.** The `TaskBusy` guard of
  `complete` is extracted, with its behaviour preserved, into
  `pub fn completion_admitted(open_scopes, pending_reservations,
  unjoined_children)`.
- **`crates/qcore-core/src/task_execution/reference.rs`.**
  - Child identities come from a per-creator counter (`child_identity`). The
    root counts `1, 2, …` without bound when the module has no nested workers,
    exactly as the old global counter did. In a nested module every creator
    uses `nested_child_identity` and refuses a 256th child.
  - The spawn, loan, lease, result, join and return events of a task go
    through `buffer_event(task, …)`. For the root this is the historical
    `events.push`. For a nested worker they go into that worker's queue, which
    its own collector replays.
  - The `OBS-REORDERING` collect point is recorded for root joins only. No
    root behaviour changes.
- **`crates/qcore-core/src/task_c_emit.rs`.** A module with nested workers takes
  `nested_runtime`, which applies anchored, assert-once rewrites to `RUNTIME`:
  - a per-context `diags` queue and `qcore_task_diag`. The root logs directly;
    every other task appends to its own queue;
  - `qcore_task_collect(record, context)` replays the child's queue into the
    collector's;
  - `qcore_task_log_result(context, …)`;
  - hierarchical `next_task = identity * 256 + 1`, with an abort on a 256th
    creation.

  `nested_bodies` reroutes body log calls and collections; each replacement
  stays on its line, so the source map is unchanged. `nested_diag_capacity`
  bounds the queue over the acyclic spawn graph, and an overflow aborts. Every
  other module keeps its bytes.
- **`crates/qcore-frontend/src/source_tasks.rs`.**
  - `lower` takes `nested`, and the new
    `lower_source_nested_tasks_for_target` passes `true`. Every existing public
    entry point passes `false` and keeps the leaf rule byte for byte.
  - A closure's hidden worker that spawns is refused on every route. On the
    nested route, a worker that spawns a closure is also refused.
- **`crates/qcore-frontend/src/source_epoch_tasks.rs`.** `ledger` refuses a
  checked module with nested workers (`Q600`) instead of inheriting the leaf
  premise.
- **`crates/qcore-verification/src/driver.rs`, `driver/source_routes.rs`.**
  `task_route` takes `nested`. Only the scoped-task route passes `true`; the
  composed std-io route and the epoch route's task half pass `false`. A nested
  module is published as the new `SourceExecutionProfile::ScopedNestedTasksV1`.
- **`crates/qcorec/src/main.rs`.** The profile's verdict-line suffix.
- **`crates/qcore-core/src/task_trace_relation.rs`.** Doc comment on premise P3
  only.

**Tests, proofs and records:**

- `compiler/tests/nested_task_workers.rs` (new, 14 tests).
- `crates/qcore-core/tests/vectors/nested_task_workers.vectors.json` (new; three
  tables, 9 + 9 + 7 rows).
- `proof/QCore/NestedTaskWorkers.lean` (new) and `proof/AuditNestedTaskWorkers.lean`
  (new).
- `proof/QCore/Vectors/NestedTaskWorkersVectors.lean` and `proof/QCore.lean`
  (generated).
- `docs/QCORE_SPEC_r0_3.md` §L16.4.1: one bullet for `ScopedNestedTasksV1` and
  its boundary.

## Theorems (`QCore.NestedTaskWorkers`, audit `AuditNestedTaskWorkers.lean`)

All closures are within `{propext, Classical.choice, Quot.sound}`. There are no
placeholders and no project axioms.

| Theorem | Statement |
|---|---|
| `canComplete_iff` | the completion guard admits exactly when there is no open scope, no pending reservation and no unjoined child |
| `unjoined_child_blocks_completion` | any unjoined child refuses completion |
| `reachable_invariant` | over every run of the spawn/complete/join step relation, a finished task's existing children are joined, and an absent task has no parent and no children |
| `completed_task_children_joined` | every child of a completed or joined task is joined |
| `joined_subtree_is_fully_joined` | **the nested join discipline**: once a task is joined, every descendant at any depth is joined |
| `completed_subtree_is_fully_joined` | a completed, uncollected task's subtree is quiescent too |
| `childIdentity_injective`, `encode_injective` | distinct admitted ordinal paths have distinct identities |
| `root_children_unchanged` | the root's children keep identities `1, 2, …` |
| `encode_bound`, `depth_four_fits_u32` | an identity at depth at most 4 is below `2^32`, the range a Buffer generation needs |

Decision vectors bind three Lean functions to Rust in
`nested_identity_and_completion_vectors_match_lean`:

| Lean | Rust |
|---|---|
| `canComplete` | `completion_admitted` |
| `childIdentity` | `nested_child_identity` |
| `ordinalAdmitted` | `nested_child_identity(0, k).is_some()` |

## Controls (`compiler/tests/nested_task_workers.rs`)

Admitted shapes, each `ScopedNestedTasksV1`. Each emits the nested runtime,
runs natively five times under the stdout diagnostic sink, and must match the
reference rendering byte for byte, with balanced Buffer allocation:

| Program | Shape |
|---|---|
| `COPY_CHAIN` | entry → `outer` → `inner`; the grandchild is task 257 and its whole history precedes task 1's result |
| `OWNED_CHAIN` | a Buffer moved two levels down and back; 1 allocation |
| `FAN_OUT` | two workers with two allocating children each; tasks 1, 2, 257, 258, 513, 514; 4 allocations |
| `DEPTH_FOUR` | the deepest admitted chain; task 16843009 |

Failure path:

- Every nested creation fails natively. A `QCORE_TASK_CREATE` hook keyed on the
  child's own identity makes this deterministic under any schedule. The native
  run matches the reference with spawn decisions `[true, false]`, for both the
  copy and the owned chain, and Buffer custody stays balanced.

Refusals, all `Q600`:

| Shape | Refused by |
|---|---|
| unjoined child | `ScopeBusy(..)` at the worker's return |
| `?`-propagated nested creation | "SpawnError is reserved for task creation" |
| direct and mutual recursive creation | "creates itself through a cycle of spawns" |
| five spawns deep | depth limit |
| `i64` through a nested worker | `CONF-NESTED-WORKERS-SURFACE` |
| a printing module (composed route) | the leaf rule |
| a nested observation in the F02 relation | `AdmittedCausalOrder::derive`, premise P3 |

Unchanged leaf rule: the existing tests of the closure leaf rule
(`closures.rs`), the epoch route (`source_epoch_tasks.rs`,
`region_credit_joins.rs`) and the frontend entry point (`read_loans.rs`) still
pass unchanged.

Leaf-only bytes: `leaf_only_modules_keep_their_runtime_bytes` checks that no
nested text appears in a leaf-only module, and the pinned emission digests of
the existing CT corpus are covered by the scoped gate.

LLP64 scan: no `size_t`, `long` or `unsigned long` at a contract position.
The scan reports three advisory `host-include` lines for the native fault
headers in `compiler/tests/nested_task_workers.rs` (`stdio.h`, `stdlib.h`,
`threads.h`). These are the same advisory lines `owned_source_tasks.rs` and
`source_tasks.rs` carry at base. They sit in a module compiled only on
Linux and macOS (`#[cfg(any(target_os = "linux", target_os = "macos"))]`).
The `task_c_emit.rs` findings are the runtime's own includes and are
identical at base.

`adversarial_never_safe.json` is the C-gateway corpus, which holds C sources.
These refusals are task-route source shapes that never yield a published
`Safe`, so they are pinned as refusals here rather than enrolled there.

## Verdict movement

- No pinned verdict, lock, digest or CT stage moves.
- **One pinned probe row moved, in its diagnostic text only.** The row is
  `V07-IMPORT c02+import` in
  `docs/reports/conf-01-conf-probe-matrices-gated/probe-matrices.json`; its
  source is `remaining-v07/probes/c02_nested_worker.qr`.
  - The outcome does not move: the probe still refuses, with `exit 1` and
    `Q600`.
  - What changed: the leaf rule no longer fires on the scoped-task route. The
    refusal is now the probe's worker declaring `throws<SpawnError>` in order
    to `?`-propagate its nested creation, which a worker may not do. The
    entry's cascade diagnostic, "worker has no checked resource-effect
    summary", follows it.
  - The row is re-pinned with a `drift` attribution naming this card, as the
    test requires of a moved probe. The scoped gate found it, and it was
    re-pinned in `d3a38ddea`.
- Programs with a worker that spawns were refused at `Q600` before this card.
  On the scoped-task route they are now admitted, but only when every
  obligation discharges: the worker's body passes the entry's checks, the
  module-level checks pass, and the native run agrees with the reference.
- No CT case or Fluent Bit row is affected, so no production audit was run.

## What stays open

- `CONF-NESTED-WORKERS-SURFACE` (new): fixed-width values, value statements,
  records, stack cells and raw pointers in a module with nested workers; a
  closure that spawns, or is spawned from a worker; nested workers on the
  composed std-io and composed-epoch routes; and `SpawnError` propagation out
  of a worker.
- There is no CT case and no proof leg bound to a fixture's own artifact. The
  Lean model is a step relation bound by vectors, not a source-to-trace
  refinement (R02's standing refinement boundary).

## Row edits for the integrator (not applied)

R02 `remaining_boundary` in `docs/reviews/r0_3/acceptance.json` and
`acceptance_matrix.json`:

- old: `nested workers (refused: spawned workers must be first-order leaf functions), `
- new: `nested workers beyond ScopedNestedTasksV1's surface (CONF-15 admits named workers that open their own scope on the scoped-task route, with the nested join discipline proved in QCore.NestedTaskWorkers and native byte-identical runs; CONF-NESTED-WORKERS-SURFACE), `

`acceptance.json` `open_followups`: drop the `CONF-NESTED-WORKERS` entry
(rank 12).

## Files likely to conflict

- `crates/qcore-core/src/task_execution.rs`
- `crates/qcore-core/src/task_execution/reference.rs`
- `crates/qcore-core/src/task_c_emit.rs`
- `crates/qcore-frontend/src/source_tasks.rs`
- `crates/qcore-verification/src/driver.rs` (`SourceExecutionProfile`,
  `task_route`)
- `crates/qcorec/src/main.rs`
- `docs/QCORE_SPEC_r0_3.md`
- generated: `proof/QCore.lean`, `docs/reports/INDEX.md`

## Gate

Scoped gate: `scripts/gate_scope.py --base ca5fc96e1`, run through
`private/toolchain/env.sh` at `7b0a89874`, with logs under the worktree's
`private/gate/scoped/`. Gate exit 1, from two steps.

| Step | Exit | Counts |
|---|---|---|
| submodules | 0 | 1 |
| fmt | 0 | |
| clippy (`--all-targets -D warnings`) | 0 | |
| lean (`check_lean_audits.py`, all) | 0 | 708 audits |
| python (`unittest discover -s scripts/tests`) | 1 | 938 tests, 1 failure |
| rust-suite (`run_test_binaries.py`, 25 packages) | 101 | 824 units, 11,781 passed, 1 failed, 27 ignored |
| probe `reevaluation_probe` / `reevaluation_followup` | 0 / 0 | |

Both failures were records of this change, and both are fixed:

- **python.** `test_decision_vectors.test_every_vector_file_is_audited_in_lean`
  requires the generated `_count` theorems in the module audit. Commit
  `5a7ea2f40` adds them. On the fixed tree:
  - `unittest discover -s scripts/tests` reran 938 tests and passed (exit 0);
  - `gate_lean.py --audit AuditNestedTaskWorkers.lean` passed (exit 0).
- **rust-suite.** `qcorec::test::conformance_probe_matrices` failed at
  `v07_import_adapted_probes_reach_their_recorded_property`, on the probe row
  described under Verdict movement. Commit `d3a38ddea` re-pins it. On the fixed
  tree, `cargo test -p qcorec --test conformance_probe_matrices` passed
  (9 tests, exit 0).

The scoped gate was not rerun in full at the tip. The two commits after the
gate change only an audit file and one pinned probe row, and each was rerun by
its own step.

Also run:

- Windows-target clippy (`--target x86_64-pc-windows-msvc --all-targets -D
  warnings`) on `qcore-core`, `qcore-frontend`, `qcore-verification`, `qcorec`
  and `qcore-compiler`: exit 0, no warnings.
- `apply_amendments.py --check`: exit 0.
- `check_report_hygiene.py`: exit 0.
- `gen_decision_vectors.py --check`: exit 0.
