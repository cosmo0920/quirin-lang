# CONF-NESTED-WORKERS-SURFACE: wide values and records in nested workers

First slice of the follow-up CONF-15 left open (requirement row R02). Base
`68ec4a45e`. Outcome: **partly discharged**. The value half is done; the rest is
split, and part of it is proposed as a boundary for the user to decide.

**Increment.** A module in which a worker spawns (`ScopedNestedTasksV1`) may now
use every copy scalar of §G02t, floats included; value statements; `Buffer`
payloads of any admitted type, with their loans and leases; and records. Stack
cells and raw pointers in such a module stay refused at `Q600`.

## What was wrong, and the change

CONF-15 rewrote only the base task runtime for nesting. In
`emit_task_c11_with_source_lines` the fixed-width runtime then *replaced* that
text, so the checker had to refuse every wide module.

Changes under `crates/*/src`:

- **`qcore-core/src/task_c_emit.rs`**
  - The nested rewrite now runs last, on whichever runtime the module's values
    chose. Its anchors all survive the fixed-width, typed-payload and record
    rewrites, and each is still asserted to occur exactly once.
  - The typed `Buffer` event has its own dispatch. It gets one more anchored
    rewrite, so it enters the task's ordered queue.
  - A record result logs one line per leaf. The queue bound per position is now
    `nested_diagnostics_per_position(arguments, record_leaves)`. For a module
    without records this is the old figure.
- **`qcore-core/src/task_execution.rs`**
  - The refusal is decided by `nested_surface_admitted(stack_cells,
    raw_pointers)`. The message keeps its code and its follow-up id.
- **`qcore-core/src/task_execution/reference.rs`**
  - **A CONF-15 defect, fixed here.** The reference run pushed a nested worker's
    failed creation straight into the root's trace, ahead of everything that
    worker had queued. The native runtime queued it in program order. CONF-15's
    failure controls had nothing queued before the failure, so they agreed.
    `TYPED_BUFFERS` allocates first and exposed it. The event now goes through
    the worker's queue. The entry's own failures are unchanged.
- **`qcore-verification/src/driver.rs`**: a doc comment only.

Leaf-only modules take none of these paths, and their bytes are unchanged.

## Evidence, by kind

**Source route and native runs** (`compiler/tests/nested_task_workers.rs`, 22
tests, 8 of them new):

| Program | What crosses a nested creation or join |
|---|---|
| `WIDE_CHAIN` | `i64` at its minimum, `u64` at its maximum, `bool`, `u8`; value statements and conversions in every function |
| `WIDE_FAULT` | an `ArithmeticError` raised two levels down and propagated through the nested worker |
| `FLOAT_CHAIN` | `f64` results, traced as bits |
| `TYPED_BUFFERS` | a `Buffer<u64>` moved down two levels and back; a nested worker's own `Buffer<i64>` lent to a reader and leased in halves to two writers |
| `RECORD_CHAIN` | a nested record owning a `Buffer<u32>`, moved down and returned whole through both joins |

Each program's output equals its reference run byte for byte, with balanced
Buffer allocation, in four builds: `-O2`; UBSan at `-O0` and `-O2`; ASan with
UBSan at `-O1`. Each build runs three times. The same holds with every nested
creation failing (one run per build). All five programs are also clean under
ThreadSanitizer through the harness's pthread binding. That run is one unforced
schedule on Linux, so it says nothing about other schedules.

**Refusals kept**, all `Q600`, each with a control:

| Shape | Control |
|---|---|
| stack cell in the entry, or lent by a nested worker; raw pointer in a worker | `stack_cells_and_raw_pointers_stay_refused_by_name_in_a_nested_module` |
| unjoined wide child | `an_unjoined_wide_child_is_refused` |
| closure spawned inside a worker | `a_closure_inside_a_nested_module_is_refused_by_name` |
| closure that spawns | `closures.rs` (existing) |
| composed std-io route, now also with wide values | `the_composed_route_keeps_the_leaf_rule` |
| `SpawnError` propagated from a worker | `a_worker_that_propagates_its_own_creation_failure_is_refused` (existing) |

A join failure scripted inside a nested worker is an error of the reference run,
not a diagnostic: `a_join_failure_scripted_inside_a_nested_worker_is_refused`.

**Model theorems** (`QCore.NestedTaskWorkers`, audited in
`AuditNestedTaskWorkers.lean`; no placeholder, no project axiom). The join
discipline's theorems are unchanged. New:

| Theorem | States |
|---|---|
| `surfaceAdmitted_iff`, `stack_cell_is_refused`, `raw_pointer_is_refused` | the surface is admitted exactly when the module has neither shape |
| `position_bound_covers_spawn_and_join` | the per-position bound covers what a creation and a join log |
| `queue_map` | relabelling events and then replaying equals replaying and then relabelling, so order never depends on the values carried |
| `queue_within_bound` | a queue whose positions respect the bound never exceeds the computed capacity |

`surfaceAdmitted` and `diagnosticsPerPosition` are bound to Rust by two new
tables (4 and 8 rows) in `nested_task_workers.vectors.json`. The queue model is
not derived from the emitted C. None of this is a refinement theorem, and no CT
case is mapped.

**Mutations.** [`scripts/mutate.py`](scripts/mutate.py) breaks each new check or
rewrite in turn; all 8 are caught ([log](mutations.log)). Dropping the record
term from the capacity is caught by the decision vectors only: no program was
found that overflows without it.

## Verdict movement

No pinned verdict, lock, digest, CT stage or Fluent Bit row moves. Programs that
nest workers over wide values or records were refused at `Q600` and are now
admitted when every existing check passes.

## What remains

To lift, each now its own follow-up:

- `CONF-NESTED-WORKERS-STACK-CELLS`
- `CONF-NESTED-WORKERS-CLOSURE-SPAWN` (a leaf closure spawned by a worker)
- `CONF-NESTED-WORKERS-STD-IO`

**Proposed as the profile's boundary in spec §L16.4.1. This is a proposal for the
user, not a decision:**

| Item | Why a boundary rather than a lift |
|---|---|
| raw pointers in a nested module | no capture mode lets a raw pointer cross a task boundary, and this profile has no operation that uses one, so lifting the refusal admits no useful program |
| a closure that itself spawns | a named worker already expresses it, and naming it makes the creation graph (cycle and depth checks) readable from the source |
| nested workers on the composed-epoch route | the flat epoch has one creator, and `Q632` already lists nested tasks as an unsupported epoch shape |
| `SpawnError` propagated out of a worker | the creator still holds the captures of a failed creation, so it has to handle the failure; a `match` expresses every such program |
| a join failure scripted inside a nested worker | the native run aborts and the worker's queue is lost with it, so there is no trace to compare |

`CONF-NESTED-WORKERS-SURFACE` stays open for that decision only. The spec text
lists these as refused and does not yet call them a boundary.

## Row edit for the integrator (not applied)

R02 `remaining_boundary`, in `acceptance_matrix.json` and `acceptance.json`:

- old: `with the nested join discipline proved in QCore.NestedTaskWorkers and native byte-identical runs; CONF-NESTED-WORKERS-SURFACE)`
- new: `with the nested join discipline proved in QCore.NestedTaskWorkers and native byte-identical runs, over copy scalars, value statements, typed Buffers and records, sanitized since CONF-NESTED-WORKERS-SURFACE; stack cells, raw pointers, closures and the composed routes stay refused: CONF-NESTED-WORKERS-STACK-CELLS, CONF-NESTED-WORKERS-CLOSURE-SPAWN, CONF-NESTED-WORKERS-STD-IO, CONF-NESTED-WORKERS-SURFACE)`

The row's status does not change.

## Files likely to conflict

Shared emitter and dispatch edits: `task_c_emit.rs` (the runtime selection loop,
`nested_runtime`, `nested_diag_capacity`), `task_execution.rs`
(`nested_spawn_refusal`), `reference.rs` (one line), `driver.rs` (one comment).
Also the `ScopedNestedTasksV1` bullet of the spec, and generated files:
`NestedTaskWorkersVectors.lean` and `docs/reports/INDEX.md`.

## Gate

Scoped gate at `b7814c1e6`: `scripts/gate_scope.py --base 68ec4a45e`, exit 0, 8
steps passed. Logs are under the worktree's `private/gate/`.

| Step | Exit | Counts |
|---|---|---|
| submodules, fmt, clippy | 0 | |
| lean (scoped) | 0 | 1 audit |
| python | 0 | 939 tests |
| rust-suite | 0 | 859 units, 12,510 passed, 0 failed, 27 ignored |
| probes (2) | 0 | |

The suite ran at 3 jobs (`PYTHON_CPU_COUNT=6`). An earlier attempt was stopped by
hand because it would have used 16. Its Python step had one error, a placeholder
revision in `integration-amendments.json`, since filled in.

Also run: all Lean audits (`check_lean_audits.py`), 736 passed, exit 0. Clippy for
`x86_64-pc-windows-msvc` on `qcore-core`, `qcore-verification` and
`qcore-compiler` with `-D warnings`, exit 0.
