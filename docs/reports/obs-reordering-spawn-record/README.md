# OBS-REORDERING-SPAWN-RECORD: a worker's line may precede its creation record

Follow-up found by CONF-NESTED-WORKERS-STD-IO (requirement row R02). Base
`93f777dc8`. Outcome: **discharged**.

**Increment.** On the composed std-io route the record `QCORE_TASK_SPAWN` stands
inside the new worker's window and is no longer a barrier, so a worker that writes
to `stdout` first is no longer refused. The root's creations and joins now order
the records of a window as a nested creator's do, so nothing the old barrier
refused rightly is admitted.

## Reproduction on the base

`qcore_task_start` logs a creation after `thrd_create` returns. For one worker that
does `x |> print dec`, the base refused the **first, undelayed** run:

```
free run 0: record 0 of window 1 is "5", which no emitter admitted in that window writes
5
QCORE_TASK_SPAWN 1 0
```

## The choice: move the record in the relation, not in the runtime

Logging before `thrd_create` would restore the barrier. It is wrong when the call
fails: only the call says whether a task exists, and a line on `stdout` cannot be
taken back. `a_failed_creation_is_never_observed_as_a_spawn` builds that runtime by
editing the emitted C. A refused creation is then observed as a spawn, and the
reference run of the same failure refuses the stream. As emitted, a refused creation
is logged as `QCORE_TASK_CREATE_FAILED` only.

So the relation changes and the emitted C does not. The child is live before its
creation record is placed.

**That alone would be too weak.** The old barrier also kept every *later* worker
behind the first creation record, and rightly: the root logs creation 1 before it
performs creation 2. By windows alone, worker 2 could then write before
`QCORE_TASK_SPAWN 1`. So the root counts its steps like every other task (each record,
each creation, each join), and every address ends with the root's own step or
interval. This also closes the gap the earlier report left at the root: a worker
joined while its sibling lives cannot write after the join.

## Changes

| File | Change |
|---|---|
| `qcore-core/src/composed_tasks.rs` | `merged` makes a child live before its creation record, counts the root's steps and completes each address with them |
| `qcore-core/src/obs_reordering.rs` | comments, and `CreatorOrder`'s message no longer says "nested"; the comparison is unchanged |
| `proof/QCore/NestedObsReordering.lean` | addresses reach the root; two theorems added |
| `nested_obs_reordering.vectors.json` | 12 rows at the root (28 in all); an absent step is now one that opens at 0, since 0 is the root |

The relation keeps the identity `qcore.obs-reordering.v1`: the comparison of given
records, windows and addresses is unchanged. Its derivation on this route changed, and
the one recorded case that uses it (CT49) admits the same 560 streams, which
`ct49_proof_leg.rs` now asserts. That also keeps CT49's Lean leg, stated by windows and
emitters, an exact account of the relation.

## Evidence, by kind

**Exactness on two programs** (`the_admitted_streams_are_exactly_the_performed_ones`).
A small scheduler over hand-written task steps, which knows nothing of windows or
addresses, enumerates every `stdout` that program order, creation and join allow. The
relation admits exactly that set: 108 streams for two overlapping root workers, 290 for
a nesting worker with a root sibling. Every single-line move of the declared stream is
accepted or refused as the scheduler says. This is a test of two programs, not a
theorem.

**Wrong orders refused by name** (`an_order_no_schedule_performs_is_refused`).

| A worker's line placed | Root | Nested | Windows alone |
|---|---|---|---|
| before an earlier worker's creation record | `CreatorOrder` | `CreatorOrder` | admitted |
| before its own creation, a sibling or creator live | `CreatorOrder` | `CreatorOrder` | admitted |
| after its join, a sibling or creator live | `CreatorOrder` | `CreatorOrder` | admitted |
| before anything was created, or after the last join | `Residue` | `Residue` | refused |

**Native runs** (`compiler/tests/obs_reordering/creation_record.rs`; ASan with UBSan at
`-O0`). Three programs under four schedules: free (64 runs), a delay before the call (4),
the creator held after the call until the child has finished (8), and the child held until
the root first joins (8). The two holds are gates, not sleeps, so each extreme is forced:
the leaf program's first line is the worker's under one and the creation record under the
other. Every run is admitted. Six edited programs, whose worker line is written by the
wrong thread before the creation or after the join, are refused under every schedule. Each
program also runs once per schedule under ThreadSanitizer, clean; the gates use relaxed
atomics, which add no edge that could hide a race.

**Model theorems** (`QCore.NestedObsReordering`; no placeholder, no project axiom).

| Theorem | States |
|---|---|
| `creation_record_is_no_barrier` (new) | some schedule writes the new worker's line, and a nested worker's, before the creation record, and some schedule after it; the address orders none of these pairs |
| `creation_record_precedes_later_workers` (new) | whatever a creator does before it creates a worker comes before every line of that worker and of the tasks below it |
| `precedes_is_performed_order`, `performed_stream_is_ordered` | as before, now for addresses that reach the root |
| `empty_address_is_unordered`, `unordered_window_is_v1` | renamed from `root_line_is_unordered` and `without_nested_creators_is_v1`, whose names had become false |

The walk that assigns windows and steps is tested, not modelled. None of this is a
refinement theorem, and no CT case is mapped.

**Mutations.** [`scripts/mutate.py`](scripts/mutate.py), [log](mutations.log): 18 mutations (14 of the
derivation and the order, 4 of the Lean model), all caught; the baseline after the last
restore is green. A first run left `join-counted-at-the-creation` alive;
`a_worker_the_root_never_joined_precedes_nothing` was added for it.

## Pins checked

| Pin | Moved | Reason |
|---|---|---|
| emitted C, digests, locks, verdicts, CT stages | no | no emitter or checker changed |
| CT49: declared streams, `stdout_relation_strict`, window sizes `[1, 8, 1]`, 560 admitted streams | no | no creation or join of the root falls between two of its worker-window lines |
| `obs_reordering.rs`: fixture windows `[1, 15, 1]`, `stdout` strict | no | same reason; a parent-only stream has one emitter |
| published `examples/threads` streams, byte for byte | no | parent-only |
| `nested.rs`: addresses of `TWO_LEVELS`; address length 4 to 5 in `FOUR_LEVELS` | yes | each address now ends with the root's step or interval |
| `nested_line_order_vectors_match_lean`: 16 to 28 rows | yes | root rows added; no old row changed its expected value |

## What stays open

- **NESTED-DELAY-THRD-SLEEP-MACOS** (new, not caused by this card).
  `compiler/tests/obs_reordering/nested.rs` delays with `thrd_sleep`, and that file is
  compiled on macOS against `c11_threads_compat.h`, which defines no `thrd_sleep`. Read,
  not run: there is no macOS host here. The new tests use `thrd_yield`, which it defines.

## Row edit for the integrator (not applied)

R02 `remaining_boundary`; the row's status does not change.

- old: `is compared under the order its chain of creators gives it (QCore.NestedObsReordering);`
- new: `is compared under the order its chain of creators gives it, the root's creations and joins included since OBS-REORDERING-SPAWN-RECORD, with the root's creation record inside the new worker's window (QCore.NestedObsReordering);`

## Files likely to conflict

`docs/QCORE_SPEC_r0_3.md` (§L15), `docs/QCORE_IMPLEMENTED_GRAMMARS_r0_3.md` (G02j),
`compiler/tests/nested_task_workers.rs`, and generated `docs/agents/source-routes.md` and
`docs/reports/INDEX.md`.

## Gate

Scoped gate at `b5fb05854`: `scripts/gate_scope.py --base 93f777dc8`, exit 0. Logs are
under the worktree's `private/gate/`. Later commits change records only.

| Step | Exit | Counts |
|---|---|---|
| submodules, fmt, clippy | 0 | |
| lean | 0 | 1 audit, 2 modules |
| python | 0 | 939 tests |
| rust-suite | 0 | 877 units, 12,898 passed, 0 failed, 28 ignored |
| probes (2) | 0 | |

Also run: `scripts/check_lean_audits.py`, exit 0, 754 audits; Clippy 1.100.0,
`--all-targets -- -D warnings`, on `qcore-core` and `qcore-compiler` for the host and for
`x86_64-pc-windows-msvc`, both exit 0. Not run: any macOS build.
