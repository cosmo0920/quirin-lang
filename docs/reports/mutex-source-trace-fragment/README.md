# MUTEX-SOURCE-TRACE-FRAGMENT: a source-to-trace theorem on the mutex route

Row R03. Base `376d81b6d`.

**Increment.** For a straight-line fragment of `source.mutex.guard.v1`, Lean now
defines a lowering `lower` from a source program to its trace. It proves, for
every program of the fragment, that an accepted program's trace passes the
checked mutex profile's model and ends with nothing outstanding. It also proves
the converse: the model refuses the trace of every program the fragment's rule
refuses. The compiled Rust route agrees with `lower` on 553 generated programs.

This is a theorem about Lean definitions plus a measured comparison. It is not a
refinement of the Rust code, and it says nothing about the emitted C. No compiler
source, verdict, digest, lock or matrix row changed.

## The fragment

```text
let buf = protected BYTES;      -- 1 to 4294967295
read buf; write buf;            -- any number, before the mutex exists
let m = mutex guards buf;
<statements, any number>:
    with lock m as g { … }                        -- a critical section
    read buf;  write buf;                         -- naming no guard
    thread scope c { … }                          -- a leaf worker
    thread scope c share buf under m { … }
```

- A worker holds any number of critical sections and bare accesses. The
  follow-up asked for one section per worker.
- A section is a straight line of `open g;`, `close g;`, `close g unchanged;`,
  guarded reads and writes, borrows and drops. It may end in `raise E::V;`.
- No list has a length bound.

Outside the fragment: a second payload or mutex, `protected TYPE`, facts,
`wait`, `grow`, ranks, nested sections, nested workers and guard-local children.

## What was proved

All in `proof/QCore/SourceMutexTrace.lean`, against the unedited
`QCore.Concurrency.MutexInvariant.run`:

| Theorem | Statement |
| --- | --- |
| `accepted_program_trace_runs` | `lower p = some ⟨true, t⟩` implies `run (start p.bytes) t = some final` with `final` quiescent: only the entry runs, no guard or mutex is live, and the payload is destroyed. |
| `refused_program_trace_is_refused` | `lower p = some ⟨false, t⟩` implies `run (start p.bytes) t = none`. |
| `lowered_trace_runs_exactly_when_accepted` | The two together, for every lowered program. |
| `accepted_program_is_certified` | The model's `check` issues the `checkedMutexInvariantV1` certificate, which retires exactly mutex 1 and payload 1. |
| `guarded_program_lowers_to_the_recorded_trace`, `worker_program_lowers_to_its_own_task` | Two whole traces, written out. |
| `defective_programs_are_not_accepted`, `unstatable_programs_are_refused` | Named one-defect programs of both refusal kinds. |

`lower` has three outcomes, as the Rust route does: no trace (the lowering
refuses), a trace the rule refuses, and a trace it accepts. The rule reads
source facts only: whether the region is open, and which borrow names are bound
or live. It never reads the checker state, so the theorem relates two separate
definitions. One part of it is not a restatement: the lowering admits
`close g unchanged;` from a reading of the statements since `open g;`, and the
proof shows that this reading implies the model's "nothing was written" test.

## How it is bound to Rust

`crates/qcore-core/tests/vectors/source_mutex_trace.vectors.json` holds 553
programs: 95 accepted, 208 lowered and refused by the check, 250 not lowered.
They are every section of at most three statements, 52 random accepted programs,
78 one-edit variants and 22 named cases. `scripts/make_vectors.py` generates
them and is deterministic.

- Lean decides every row in `proof/QCore/Vectors/SourceMutexTraceVectors.lean`.
- `compiler/tests/source_mutex_trace_vectors.rs` renders each row to source. It
  compares the `lower_source_mutex` trace event for event, also for programs the
  check then refuses. It compares the decisions of
  `check_mutex_invariant_program` and `compile_files`, and the starting shares
  and custody. The lowering's refusal codes are pinned as Q012, Q013 and Q600.

The renderer and the event mapping in that test are part of the comparison and
are not proved. The model's `errorExit` has no exit identity, so the test expects
exits numbered in trace order.

### Mutations

`scripts/mutations.py` applies one change at a time, restores the bytes and ends
with a green baseline. The log is [mutations.log](mutations.log). A time limit
stopped the first run after its last mutant, so the two baseline lines come from
a second run with no mutant selected.

| Mutation | What failed |
| --- | --- |
| `lowering_a_write_keeps_the_region_read_only` | 1 of 553 rows differ |
| `lowering_unchanged_becomes_declared` | 60 of 553 rows differ |
| `lowering_a_child_acts_as_its_parent` | 154 of 553 rows differ |
| `lowering_a_raise_is_a_normal_exit` | 130 of 553 rows differ |
| `checker_writes_under_a_closed_invariant` | 19 of 553 rows differ |
| `checker_unlocks_with_a_live_borrow` | 21 of 553 rows differ |
| `lean_rule_admits_a_closed_write` | the proof, and 9 vector theorems |
| `lean_rule_ignores_a_live_borrow` | the proof, and 9 vector theorems |
| `lean_write_keeps_the_region_read_only` | the proof, and 1 vector theorems |
| `lean_worker_acts_as_the_entry` | the proof, and 19 vector theorems |

All 10 were caught. The Lean mutants change a definition; both the proof and the
vectors reject each one.

## Findings

1. **A raise ends only its section.** The trace continues with the statements
   after a section that ends in `raise`. `with lock m as g { raise E::V; }` and
   then a second section lower to both sections. `mutex_c_emit::emit_single_task`
   renders those events in the same order, so its C releases the lock, records
   the exit and goes on; a later raise would replace the recorded exit. `lower`
   follows the Rust route here (vector `raise_then_another_section`). The theorem
   is therefore about the lexical trace, not about a run in which the error
   leaves the function. This was read from the lowering and emitter source; no
   such program was run natively. Follow-up `MUTEX-RAISE-CONTINUES-THE-TRACE`.
2. **The two checkers agreed on every row, but they are not the same check.**
   The Rust checker also tests shares per byte range, orders accesses with vector
   clocks and sweeps for outstanding items at the end. The model has none of the
   first two; the sweep is covered here by the proved quiescent final state.

## What stays a premise

- **Rust and Lean correspond.** Vectors measure this on 553 programs. Neither
  the lowering nor the checker is proved equal to its Lean definition
  ([constraint 28](../../agents/evidence.md#constraint-28)).
- **The model's own premises.** The C layout of the payload
  (`DeclaredFootprintShape`), the invariant predicate of a declared `close`
  (`InvariantPredicateDeclared`), unique identities, and the reading of pointwise
  shares as one abstract total.
- **The source text.** The theorem starts at a syntax tree, not at tokens.
- **Execution.** A trace is one serial order. Nothing here is about contention,
  deadlock, the emitted C or a native run.

## Proposed row text (not applied)

R03, in `remaining_boundary`, replacing "no source/Rust/native refinement":

> no source-to-trace refinement beyond the one-payload, one-mutex straight-line
> fragment of `QCore.SourceMutexTrace` (there, the checker model is proved to run
> the lowered trace exactly when the program is accepted, and the compiled route
> is compared with the Lean lowering on 553 vectors, not proved equal to it), and
> no Rust or native refinement

`full_conformance` stays false.

## Follow-ups

`MUTEX-SOURCE-TRACE-FRAGMENT` is retired: each part of its discharge line is
delivered. Two entries are registered:

- `MUTEX-SOURCE-TRACE-WIDER-FRAGMENT`: the forms listed as outside the fragment.
- `MUTEX-RAISE-CONTINUES-THE-TRACE`: finding 1.

The parent entry `CONF-SOURCE-TRACE-REFINEMENT` still names this card in its
list. It is left alone here because sibling cards amend it too.

## Files

- `proof/QCore/SourceMutexTrace.lean`, `proof/AuditSourceMutexTrace.lean`
- `proof/QCore/Vectors/SourceMutexTraceVectors.lean`, `proof/QCore.lean`:
  generated
- `crates/qcore-core/tests/vectors/source_mutex_trace.vectors.json`
- `compiler/tests/source_mutex_trace_vectors.rs`
- `docs/reports/mutex-source-trace-fragment/`, `docs/reports/INDEX.md`,
  `docs/reports/README.md`

Likely to conflict: `proof/QCore.lean`, `docs/reports/INDEX.md` and
`docs/reports/README.md`, all generated. Rerun their generators.

## Gate

Scoped gate at `f2084fef6` against base `376d81b6d`. The commit after it changes
only this report, its log and the amendments. Logs are private, under
`private/gate/` and `private/logs/`.

| Step | Exit | Result |
| --- | --- | --- |
| submodules | 0 | 1 checked out |
| `cargo fmt --all -- --check` | 0 | |
| `cargo clippy --all-targets -- -D warnings` | 0 | |
| Lean audits | 0 | 745 audits; this card adds 1 file |
| Python suite | 0 | 939 tests, 0 skipped |
| Rust suite | 0 | 12768 passed, 0 failed, 28 ignored |
| two reevaluation probes | 0, 0 | |
| Windows-target Clippy (`x86_64-pc-windows-msvc`, the new test) | 0 | |
| LLP64 fixture scan | 0 | 0 counted |

Not run: the native C of any vector program, and the full or landing gate.
