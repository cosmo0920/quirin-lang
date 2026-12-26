# TASK-TRACE-FAILURE-SCRIPTS: the source-to-trace theorem with failing runs

Row R02, task route step 1. Base `376d81b6d`.

**Increment.** The task-route theorem now covers failing runs. For every program
of the straight-line owned-transfer fragment, with its failure arms written out,
and for every script of refused allocations and creations, Lean proves that the
run's trace passes the order check. It also proves that an accepted program has a
run under every script. Workers may raise typed errors, with or without their
Buffer. The compiled route is compared with the Lean lowering on 505 programs
with scripts. This is a theorem about Lean definitions plus a measured
comparison. It is not a refinement of the Rust code, and it says nothing about
the C.

No compiler source, verdict, digest, lock or matrix row changed. The definitions
and theorems of `QCore.SourceTaskTrace` are untouched; the new ones stand beside
them.

## The fragment

`QCore.SourceTaskFailures.Program` is the first slice's program with these
additions:

- an allocation and a creation are a `match` whose `Err` arm is any code of the
  fragment, so an arm may retry, spawn again or return;
- a join is `?` or a `match` with both arms;
- `raise e;` ends the entry, and `qcore_error_payload(e)` takes a Buffer out of
  an error;
- a worker may drop its Buffer and raise `WorkerError::Failed`, or raise
  `Recovery::Failed(buffer)`;
- a worker may try one allocation of its own, and finishes one way if it is
  granted and another if it is refused.

A `Script` lists the entry's allocation decisions, the creation decisions, and
the children whose own allocation is refused. These are the decisions
`execute_task_module_with_worker_allocations` takes, except backend join
failures. The compiled route has no decision "this worker raises": a worker
raises because its code does, always or after its own allocation is refused.

Outside the fragment, besides what the first slice left out: a backend join
failure (it aborts the run), a second allocation in a worker, and a worker that
raises the allocation error itself.

## What was proved

`proof/QCore/SourceTaskFailures.lean`:

| Theorem | Statement |
| --- | --- |
| `scripted_trace_is_ordered` | For all programs `p`, scripts `s` and traces `t`: `lower p s = .trace t → checkOrder t = 0`. |
| `scripted_trace_class` | For such a trace, `declare t` is 2 if the trace repeats an event and 0 otherwise. |
| `scripted_trace_is_declared` | `declare t = 0` if no read and no refused attempt repeats. |
| `accepted_program_runs` | An accepted program has a run under every script: each failure meets an arm the acceptance decision checked. |
| `refusal_ignores_the_script` | `lower p s = .refused` exactly when `p` is not accepted, whatever `s` is. |
| `all_success_run_is_the_first_slice` | Write any failure arms into a program the first slice accepts (fewer than 2^32 statements): the run that refuses nothing gives the first slice's trace. |
| `all_success_lowering_is_the_first_slice` | The same through `lower`, when the arms are accepted. |
| `ct12_program_runs_under_both_creation_decisions`, `recovery_program_takes_the_buffer_back` | CT12's program and a program of CT17's shape, run under named scripts. |
| `defective_failure_arms_are_refused` | Three defects, each in a failure arm only, are refused under every script. |
| `single_refusals_are_needed` | Without the hypothesis, `declare t = 0` is false: a program that retries a refused allocation and is refused again. |

`checkOrder` and `declare` here are `QCore.TaskTraceFailures`' definitions, card
CTP-1's extension of F02, unedited.

`proof/QCore/TaskTraceFailureMonitor.lean` is `TaskTraceMonitor`'s prefix reading
over that alphabet. It admits refused allocations, refused creations and error
outcomes, and still refuses writes and loans. Its main theorem,
`monitored_closed_trace_is_ordered`, is about arbitrary traces.

Buffer numbers are part of the model: the entry counts from 1 and child `c` from
`c * 2^32 + 1`, as `buffer_identity` does. The two ranges stay apart because
acceptance requires the entry's numbers to stay below 2^32. The Rust checker does
not refuse such a program; its reference run does.

## How it is bound to Rust

`crates/qcore-core/tests/vectors/source_task_failure.vectors.json` holds 505
rows: 247 traced (169 of them with a failure), 27 accepted with a leftover
decision, 231 refused. It has every worker shape under both forms of join, every
short body in each failure arm, random programs with random scripts, one-edit
variants and named cases. The generator `scripts/make_vectors.py` is deterministic.

- Lean decides every row as a theorem in
  `proof/QCore/Vectors/SourceTaskFailuresVectors.lean`.
- `compiler/tests/source_task_failure_vectors.rs` renders each row to source
  text, compiles it, and runs the reference execution under the row's script. It
  compares the decision, the whole trace and the trace class with Lean's. A
  leftover decision must be refused as unused; any other failure of a run stops
  the test. The refusal codes seen are pinned as Q013, Q020, Q300, Q500 and Q600.
- 400 rows are compiled a second time with `?` in place of each allocation
  or creation arm that only raises its error again.

The renderer is part of the comparison and is not proved.

### Mutations

`scripts/mutations.py` applies one change at a time, restores the bytes, and
ends with a green baseline. The log is [mutations.log](mutations.log).

| Mutation | Side | What failed |
| --- | --- | --- |
| a refused allocation binds the creation error | frontend | 30 of 505 rows differ |
| exits are not checked | checker | on row `arms_14` the reference run refuses the exit the checker let through |
| a refused allocation leaves no event | reference run | 91 of 505 rows differ |
| a refused creation leaves no event | reference run | 27 of 505 rows differ |
| a refused allocation uses up a Buffer number | reference run | 7 of 505 rows differ |
| a refused creation uses up a child number | reference run | 1 of 505 rows differ |
| a worker's allocation is never refused | reference run | 49 of 505 rows differ |
| a leftover creation decision is accepted | reference run | 10 of 505 rows differ |
| the allocation's failure arm is not checked | Lean | 4 vector theorems are false |
| an unreachable `Err` arm is accepted | Lean | 2 vector theorems are false |
| an error may be left with its Buffer | Lean | 1 vector theorem is false |
| a refused creation leaves no event | Lean | 12 vector theorems are false |
| a worker's allocation is never refused | Lean | 13 vector theorems are false |
| a leftover decision is accepted | Lean | 7 vector theorems are false |

All 14 were caught.

The first Lean run let `lean_payload_may_be_forgotten` survive: no row left a
Buffer inside an error. The rows for that arm were added because of it.

## Findings

1. **Two refusals have no F02 order.** A task that is refused two allocations, or
   two creations of one worker, repeats an event, so
   `AdmittedCausalOrder::derive` refuses the run as ambiguous. This is
   fail-closed, like the first slice's double read. It limits which failing runs
   can have relational native evidence.
2. **The checker's arms depend on custody.** A `match` on the join of an
   infallible worker is accepted when the result is a scalar and refused when it
   is a Buffer, because then the `Err` arm is unreachable. A worker that always
   raises with its Buffer can never be joined: `?` refuses the payload and the
   `Ok` arm is unreachable. `Worker.mayReturn` and `Worker.mayRaise` state the
   rule and the vectors measure it.

## What stays a premise

- **Rust and Lean correspond.** The vectors measure this on 505 programs with
  scripts. It is not proved, for the frontend, the checker or the reference run.
- **The emitted C.** Nothing here is about it. No native run was made, so
  whether a native allocation or creation failure follows the scripted trace is
  not claimed. Clang, C11 threads and the platform stay premises as in
  [the first slice](../conf-source-trace-refinement/README.md#what-stays-a-premise).
- **The predicate.** The theorem is about trace order, not acceptance by
  `ScopedTaskLedger` (`TASK-TRACE-LEDGER-ACCEPTANCE`).

## Proposed row text (not applied)

R02, replacing "source-to-trace refinement beyond the straight-line
owned-transfer fragment of QCore.SourceTaskTrace (there, every accepted program's
all-success trace is proved to pass the F02 order check, and the compiled route
is compared with the Lean lowering on 430 vectors, not proved equal to it)":

> source-to-trace refinement beyond the straight-line owned-transfer fragment of
> QCore.SourceTaskTrace and QCore.SourceTaskFailures (there, every accepted
> program's trace is proved to pass the order check, in the all-success run and
> under every script of refused allocations and creations, typed worker errors
> included; the compiled route is compared with the Lean lowerings on 430 and
> 505 vectors, not proved equal to them; backend join failures are outside)

The status and `full_conformance` do not move.

## Follow-ups

- `TASK-TRACE-FAILURE-SCRIPTS` is retired.
- `TASK-TRACE-ABORTED-JOIN` is new: the script has no backend join failure.

## Files

- `proof/QCore/TaskTraceFailureMonitor.lean`,
  `proof/QCore/SourceTaskFailures.lean`, `proof/AuditSourceTaskFailures.lean`:
  the definitions, proofs and axiom audit.
- `proof/QCore/Vectors/SourceTaskFailuresVectors.lean`, `proof/QCore.lean`,
  `proof/AuditAll.lean`: generated.
- `crates/qcore-core/tests/vectors/source_task_failure.vectors.json`: the
  vectors.
- `compiler/tests/source_task_failure_vectors.rs`: the Rust side.
- `docs/reports/task-trace-failure-scripts/`: this report, its scripts, the
  mutation log and the amendments.

Likely to conflict: `proof/QCore.lean` and `proof/AuditAll.lean` with any card
adding a Lean module. Regenerate them.

## Gate

Scoped gate at `a60e8b796` against base `376d81b6d`. The commit after it changes
only this section, the amendments' `measured_tip` and the generated index. Logs
are private, under `private/gate/` and `private/logs/`.

| Step | Exit | Result |
| --- | --- | --- |
| submodules | 0 | 1 checked out |
| `cargo fmt --check` | 0 | |
| `cargo clippy --all-targets -- -D warnings` | 0 | |
| Lean audits | 0 | 745 audits; this card adds 1 |
| Python suite | 0 | 939 tests |
| Rust suite | 0 | 12768 passed, 0 failed, 28 ignored |
| two reevaluation probes | 0, 0 | |
| Windows-target Clippy (`x86_64-pc-windows-msvc`, the new test) | 0 | |
| LLP64 fixture scan | 0 | 0 counted |

An earlier attempt at the commit before failed one Python test: the audit file
lacked the two theorems of the last vector table. They were added, and that
attempt was stopped before its Rust suite.

Not run: the native C of any vector program, and the full or landing gate.
