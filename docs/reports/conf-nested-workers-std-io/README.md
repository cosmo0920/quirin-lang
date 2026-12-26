# CONF-NESTED-WORKERS-STD-IO: lines written by nested workers

Follow-up of CONF-NESTED-WORKERS-SURFACE (requirement row R02). Base
`376d81b6d`. Outcome: **discharged**, to the profile's full depth of four spawns.

**Increment.** The composed std-io route (`source.std-io-tasks.v1`) admits
workers that create workers, and a line may stand in a worker at any depth. Each
such line carries its chain of creators, and a native stream that writes it
before a line its creation or join puts first is refused.

## Why the old relation was not enough

OBS-REORDERING ends a window where the root has no live child. That stays right
with nesting: a task joins its whole subtree before it completes, so a nested
line never leaves its topmost creator's window. It is too weak inside the window.
A worker that writes `A`, creates a child that writes `B`, joins it and writes `C`
always writes `A B C`, yet by windows alone `B` could stand anywhere.

It was also wrong in one place. The root's trace replays a nested creation when
it collects the topmost creator. The derivation would have read that replayed
event as a new live child that is never collected, so the root's window would
never have closed again.

## The change

A non-root task counts its own steps: each line written, each creation, each
join. A line's address is its point on its writer's count plus, per non-root
creator above it, the interval from the creation to the join of the child it
descends from. `x` precedes `y` when, on a creator they share, `x`'s interval
closed before `y`'s opened.

| File | Change |
|---|---|
| `qcore-core/src/obs_reordering.rs` | `CreatorInterval`, `Address`, `precedes`, `declare_addressed`, refusal `CreatorOrder` (code 6). `declare` is the case with no addresses. `is_strict` and `admitted_streams` honour the order |
| `qcore-core/src/composed_tasks.rs` | `nested_collects` and a step on each line; `address_of`; a replayed nested creation opens no window; `spawned_workers` follows creation from the entry |
| `qcore-core/src/task_execution/reference.rs` | counts steps and records each nested join; refuses a run that leaves a nested task open |
| `qcore-frontend/src/source_tasks.rs` | the composed lowering opts in to nested workers; a line is admitted only in a function the entry reaches by creation |
| `qcore-verification/src/driver.rs` | a doc comment only |

The emitter needed no change: a line already runs on its writer's own thread, and
the nested runtime already queues the trace. `nested_surface_admitted` is not
touched.

The relation keeps its identity `qcore.obs-reordering.v1`. A program whose workers
create nothing has the relation it had.

## Evidence, by kind

**Source route and native runs** (`compiler/tests/obs_reordering/nested.rs`). Two
programs: `TWO_LEVELS` (two successive nested children, a root sibling, the root
writing in the same window) and `FOUR_LEVELS` (the depth limit, with two silent
creators between the writers). Each runs under ASan with UBSan at `-O0`, 64 times
freely and 8 times with each of two delays (child late, creator late): `stdout`
equals the reference byte for byte, `stderr` lies in the relation. One unforced
ThreadSanitizer run each is clean. The same comparison holds when the nested
creation fails.

**The control that a line outside its window is caught.**

| Control | Refused as | By windows alone |
|---|---|---|
| native: the emitted C is edited so a nested line is written after its join | `CreatorOrder`, all 8 runs | admitted |
| a line before its writer's creation, after its writer's join, before an elder sibling's line, before a creator's line | `CreatorOrder` | admitted |
| the same through two silent creators | `CreatorOrder` | admitted |
| a line past the root's own join | `Residue`, as before | refused |

**Refusals kept:** a nested writer without `io` in its own row (`Q050`); a line in
a function only an unreached function spawns (`Q050`); an unjoined nested child,
recursive creation, a closure created inside a worker (`Q600`); two nested writers
of the same bytes in one window (`AmbiguousAlphabet`). The composed-epoch route
still refuses a worker that creates tasks at `Q600`, now with a control
(`epoch_tasks_source.rs`); lifting it waits for the user's decision.

**Model theorems** (`QCore.NestedObsReordering`, audited in
`AuditNestedObsReordering.lean`; no placeholder, no project axiom):

| Theorem | States |
|---|---|
| `line_lies_inside_every_ancestor` | in every schedule that respects program order, creation and join, a line is written between the creation and the join of every task above it |
| `precedes_is_performed_order` | if one address precedes another, every such schedule writes the first line first |
| `performed_stream_is_ordered` | so no performed stream is refused for its order |
| `concurrent_pair_is_left_open` | the premises are satisfiable, and a pair the address leaves open is performed in both orders |
| `admits_refines_v1`, `without_nested_creators_is_v1` | the relation refines the window relation and equals it where no line precedes another |
| `inversion_is_refused`, `unordered_neighbours_commute` | an inversion is refused; neighbours of distinct writers commute when neither precedes the other |
| `fully_ordered_admits_only_itself` | the condition under which the comparison is byte equality |
| `decideAdmits_correct` | the per-window decision procedure is exact |

`precedes` is bound to Rust by 16 rows in `nested_obs_reordering.vectors.json`.
The model is not derived from the reference run or the emitted C: that the steps
are recorded faithfully is tested, not proved. None of this is a refinement
theorem, and no CT case is mapped.

**Mutations.** [`scripts/mutate.py`](scripts/mutate.py) breaks each new check in
turn ([log](mutations.log)): all 11 are caught, and the baseline after the last restore is green.

## Verdict movement

No pinned verdict, lock, digest, CT stage or Fluent Bit row moves. Programs that
nest workers on the composed std-io route were refused at `Q600` and are admitted
when every existing check passes.

## What stays open

- **Not refined at the root.** Two lines under different root children, or a root
  line and a child's, are compared by window only, as before this card. A root
  child joined while its sibling lives has an order the relation does not check.
  That is weaker checking, never a false refusal. Not registered as work.
- **OBS-REORDERING-SPAWN-RECORD** (new, not caused by this card). The window
  derivation makes the first `QCORE_TASK_SPAWN` record a barrier, but the runtime
  logs it after `thrd_create` returns. A worker that writes to `stdout` can
  therefore write before it. Measured on a leaf-only program whose worker does
  `x |> print dec`, with a 20 ms delay after creation: the native stream starts
  `5`, `QCORE_TASK_SPAWN 1 0`, and `compare_stream` refuses it as `Residue`. The
  effect is a false refusal of a correct run, never a false acceptance. The
  programs here write their worker lines on `stderr`, where no trace record stands.

## Row edit for the integrator (not applied)

R02 `remaining_boundary`, in `acceptance_matrix.json` and `acceptance.json`:

- old: `stack cells, raw pointers, closures and the composed routes stay refused: CONF-NESTED-WORKERS-STACK-CELLS, CONF-NESTED-WORKERS-CLOSURE-SPAWN, CONF-NESTED-WORKERS-STD-IO, CONF-NESTED-WORKERS-SURFACE)`
- new: `and on the composed std-io route since CONF-NESTED-WORKERS-STD-IO, where a line in a worker at any admitted depth is compared under the order its chain of creators gives it (QCore.NestedObsReordering); stack cells, raw pointers, closures and the composed-epoch route stay refused: CONF-NESTED-WORKERS-STACK-CELLS, CONF-NESTED-WORKERS-CLOSURE-SPAWN, CONF-NESTED-WORKERS-SURFACE)`

Sibling cards edit the same sentence. The row's status does not change.

## Files likely to conflict

`source_tasks.rs` (the composed lowering's flag and the line-placement check),
`reference.rs` (spawn and join arms), the `ScopedNestedTasksV1` bullet and §L15 of
the spec, `nested_task_workers.rs`, and generated files: `proof/QCore.lean`,
`docs/agents/source-routes.md`, `docs/reports/INDEX.md`.

## Gate

Scoped gate at `b04afed4f`: `scripts/gate_scope.py --base 376d81b6d`, exit 0. Logs
are under the worktree's `private/gate/`. Later commits change records only.

| Step | Exit | Counts |
|---|---|---|
| submodules, fmt, clippy | 0 | |
| lean | 0 | 745 audits |
| python | 0 | 939 tests |
| rust-suite | 0 | 870 units, 12,781 passed, 0 failed, 28 ignored |
| probes (2) | 0 | |

Also run: Clippy for `x86_64-pc-windows-msvc` on `qcore-core`, `qcore-frontend`,
`qcore-verification` and `qcore-compiler`, all targets, `-D warnings`, exit 0.
