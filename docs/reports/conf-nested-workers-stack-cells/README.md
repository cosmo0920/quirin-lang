# CONF-NESTED-WORKERS-STACK-CELLS: stack cells in nested workers

Discharges the follow-up CONF-NESTED-WORKERS-SURFACE left open (requirement row
R02). Base `376d81b6d`.

**Increment.** A module in which a worker spawns (`ScopedNestedTasksV1`) may now
use stack cells: lent by a nested worker to its children (`borrow<stack<T>>`), or
moved out of it (`stack<T> use one`). Raw pointers in such a module stay refused
at `Q600`.

## Why no new admission rule was needed

A lent cell is an address into its creator's frame. The per-function checker
already refuses every way that frame could end, or lose the cell, while a borrow
is outstanding, and it checks a nested worker by the same rules as the entry. A
moved cell crosses by value, and the receiver points it at its own frame. So the
change to the checker is one line: `nested_surface_admitted` no longer refuses on
stack cells.

## What was broken underneath

No stack-cell program had ever been run. Admitting them exposed two defects of
`PR2-LANG` that also affect leaf-only modules, both fixed here:

| Defect | Where | Fix |
|---|---|---|
| The reference run failed for every program that ends a frame with a live cell (`CompletionResourceMismatch`). It also logged a cell's loan as a Buffer loan and gave cells Buffer generations; the native runtime does neither. | `task_execution/reference.rs` | A frame's exit reclaims its cells through the ledger. Cells have their own identities and log nothing. |
| The C emitted for a join that returns only a cell loan had an unused variable, so it did not build under `-Werror`. | `task_c_emit.rs` | The variable is emitted only when a Buffer loan or lease uses it. |

The first fix would have let the F02 trace relation admit an order that omits a
cell's crossing, because no event names it. `AdmittedCausalOrder::derive` now
refuses such a run (`UnallocatedUse`), leaf-only modules included. Rule 15n and
spec §L16.4.5 say so.

## Evidence, by kind

**Source route and native runs**
([`nested_task_workers.rs`](../../../compiler/tests/nested_task_workers.rs)):

| Program | What it does |
|---|---|
| `CELL_LENT` | a nested worker lends one `i32` cell to two readers at once and reads it while they run, then lends an `i64` cell; a Buffer allocated after the cells keeps generation 1 |
| `CELL_DEEP` | the entry lends to a nested worker, which reads the cell before and after lending its own cell on, down to depth three |
| `CELL_MOVED` | a cell moves out of a nested worker, and its receiver lends it to a grandchild |
| `LENDER` | the smallest lender, also with a fault after the join, so that an error exit reclaims the cell |
| `LEAF_CELLS` | a leaf-only module: lend, join, then move |

- The three `CELL_*` programs equal their reference byte for byte at `-O2`, under
  UBSan at `-O0` and `-O2`, and under ASan with UBSan at `-O1` (three runs each),
  and once per build with every nested creation failing. They are clean in one
  unforced ThreadSanitizer run on Linux, which says nothing about other schedules.
- `LENDER` and the `CELL_*` programs are clean and byte-identical with
  stack-use-after-return detection on (Linux, five runs each).

**The detection needs pthread workers.** The first version of that run used the
emitted `thrd_create`. Its control, a mutated `LENDER` whose worker returns before
its child reads the cell, passed without a report: AddressSanitizer does not
intercept `thrd_create`, so the worker has no fake stack. The runs now use the
harness's pthread binding, and the same mutated program is reported as
`stack-use-after-return`. Other ASan rows of the task route still use
`thrd_create`: follow-up `ASAN-TASK-WORKERS-UNREGISTERED`.

**Refusals**, each with a control:

| Shape in a nested worker | Code |
|---|---|
| return, or an error edge, before the join of a borrower | `Q600`, `cleanup preempted` |
| drop or move of a lent cell before the join | `Q600`, `LoanOutstanding` |
| use of a cell after it moved out | `Q600` |
| a borrowed cell lent on to a child | `Q020` |
| raw pointer in the entry, in a leaf, or of the worker's own cell | `Q600` |

**Model theorems** (audited; no placeholder, no project axiom). These are model
statements, not refinement theorems about the emitted C, and no CT case is mapped.

| Theorem | States |
|---|---|
| `NestedTaskWorkers.lender_frame_outlives_borrower` | in every reachable state, the creator of a child that is not yet joined is active |
| `NestedTaskWorkers.every_frame_above_a_running_task_is_active` | the same for every ancestor |
| `NestedTaskWorkers.stack_cell_never_decides` | the surface decision ignores cells |
| `TaskTraceLeaseBoundary.an_unshown_crossing_is_refused`, `allocated_crossings_pass` | the task-table check refuses a crossing no event allocates, and nothing else |

`surfaceAdmitted` stays bound to Rust by its four decision vectors, one of which
changed (`stack_1_raw_0`, now admitted). The task-table check is bound by a Rust
test only, not by vectors.

**Mutations.** [`scripts/mutate.py`](scripts/mutate.py) breaks each new check or
rewrite in turn; all 11 are caught ([log](mutations.log)). Leaving a moved cell
pointing at the sender's frame is caught by an assertion on the emitted text only:
the sender outlives its receiver, so no run can tell the two apart.

## Verdict movement

- Nested modules that use stack cells: `Q600` before, admitted when every existing
  check passes.
- `AdmittedCausalOrder::derive` on a run that hands a cell to a child: always a
  refusal now. By reading the code (not measured), a run whose cells were all moved
  and explicitly dropped could be
  admitted before; that approval omitted the crossing.
- No pinned verdict, lock, digest, CT stage or Fluent Bit row moves.

## Row edit for the integrator (not applied)

R02 `remaining_boundary`, in `acceptance_matrix.json` and `acceptance.json`:

- old: `over copy scalars, value statements, typed Buffers and records, sanitized since CONF-NESTED-WORKERS-SURFACE; stack cells, raw pointers, closures and the composed routes stay refused: CONF-NESTED-WORKERS-STACK-CELLS, CONF-NESTED-WORKERS-CLOSURE-SPAWN,`
- new: `over copy scalars, value statements, typed Buffers and records, sanitized since CONF-NESTED-WORKERS-SURFACE, and over stack cells lent by or moved out of a nested worker since CONF-NESTED-WORKERS-STACK-CELLS; raw pointers, closures and the composed routes stay refused: CONF-NESTED-WORKERS-CLOSURE-SPAWN,`

The row's status does not change.

## Files likely to conflict

`task_execution.rs` (`nested_surface_admitted` and its message), `reference.rs`,
`task_c_emit.rs` (the join's loan lines), `task_trace_relation.rs`
(`derive`), the `ScopedNestedTasksV1` bullet and item 5 of spec §L16.4,
`nested_task_workers.rs`, `docs/agents/rules/15n.md`, and generated files.

## Gate

Scoped gate at `b856e55d2`: `scripts/gate_scope.py --base 376d81b6d`, exit 0, 8
steps passed. Logs are under the worktree's `private/gate/`.

| Step | Exit | Counts |
|---|---|---|
| submodules, fmt, clippy | 0 | |
| lean (scoped) | 0 | 2 audits |
| python | 0 | 939 tests |
| rust-suite | 0 | 870 units, 12,775 passed, 0 failed, 28 ignored |
| probes (2) | 0 | |

Also run: all Lean audits (`check_lean_audits.py`), 744 passed, exit 0. Clippy for
`x86_64-pc-windows-msvc` on `qcore-core`, `qcore-verification` and
`qcore-compiler`, all targets, with `-D warnings`, exit 0. Two earlier gate starts
exited 1 at once because the output directory already existed; no step ran.
