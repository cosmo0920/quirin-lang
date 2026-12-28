# TASK-TRACE-LEDGER-ACCEPTANCE: the scoped-task ledger as one Lean definition

Row R02, task route step 4. Base `6db2669db`.

**Increment.** `ScopedTaskLedger`, the custody ledger of the scoped-task checker,
is now one Lean definition. Lean proves that, for every program the straight-line
task fragment accepts, the ledger admits every step of every path the checker
follows, that each join collects the Buffers the checker recorded, and that
nothing is outstanding at any exit. The Rust ledger is compared with the Lean one
on 2,623 steps, and the checker's own ledger calls with the Lean paths on 266
programs. Those comparisons are measurements, not proofs, and nothing here is
about the emitted C.

No verdict, digest, lock, pin or emitted byte changed.

## The definitions

`proof/QCore/TaskLedger.lean` has the ledger's five tables (tasks, scopes,
reservations, handles, resources with read shares and write leases) and `step`,
one call of the ledger. Its checks are in the Rust order, so a refusal has the
Rust name and operands. All twelve calls are there, range leases and the failed
join included.

It differs from the Rust type by choice in three places: identities are natural
numbers, an error label is a number (0 is the empty one), and a scalar outcome
has no type. None of them is read by a custody decision.

`proof/QCore/TaskLedgerPaths.lean` has the ledger calls `check_task_module` makes
on a program of `QCore.SourceTaskFailures`, the fragment with failure arms,
creator writes and shared read loans. The checker follows both outcomes of each
allocation and creation, and replays each exit of a worker's own check when it
creates the child. `Admitted` says that the ledger admits a path's every step,
that the joins collect what was recorded, and that at the end no scope is open,
no reservation is pending, no handle is unconsumed, no child is unjoined, and
every resource is dropped but one a worker hands back.

## What was proved

In `proof/QCore/TaskLedgerAcceptance.lean`:

| Theorem | Statement |
| --- | --- |
| `accepted_program_paths_are_admitted` | For every accepted program: every path of every worker is `Admitted`, the entry has paths, and every one of them is `Admitted`. |
| `accepted_code_is_admitted` | The same from any point of the entry's body, for a ledger that holds what the names answer for. |
| `Holds.spawn`, `Holds.share`, `Holds.join`, `Holds.allocate`, `Holds.drop`, `Holds.take`, `Holds.close` | Each statement's steps are admitted and keep that invariant; a refused creation gives back exactly what it took. |
| `release_under_a_loan_is_refused` | Acceptance is needed: the program that releases a lent Buffer has a path, `accepts` refuses the program, and the ledger refuses that step with 512 of 1024 still out. |

The theorem connects two decisions that were written separately: `accepts`, which
looks at names and never at a ledger, and the ledger.

## How it is bound to Rust

Two vector files, each decided by Lean as theorems and by a Rust test. Their
expected values come from a third transcription, in Python, that neither trusts.

- `task_ledger.vectors.json`, 167 histories with 2,623 steps on a new ledger:
  47 named ones and 120 random ones. `compiler/tests/task_ledger_vectors.rs`
  requires the same reply to every step, the same state of every probed identity,
  and an unchanged ledger after a refusal. 34 of the 36 refusals occur. The other
  two, `LoanNotOutstanding` and `LeaseNotOutstanding`, guard the ledger's own
  records, and no history is known to reach them.
- `task_ledger_paths.vectors.json`, 266 programs of the two existing source
  vector files: 179 accepted, with 1,464 paths and 10,858 steps, and 87 refused.
  `checked_ledger_steps_match_the_lean_paths` compiles each one and compares the
  calls its check made, in order, then takes them again on a new Rust ledger to
  compare what each join collects and what is left.

For the second, `ScopedTaskLedger::recording` keeps the admitted calls, and
`task_ledger_paths` is `check_task_module` with recording ledgers.
`check_task_module` itself uses ledgers that do not record, and no decision reads
the record. Both changes are in `crates/qcore-core/src`, and neither changes a
decision.

### Mutations

`scripts/mutations.py` applies one change at a time, restores the bytes, and ends
with a green baseline. The log is [mutations.log](mutations.log).

| Side | Mutations | Caught by |
| --- | --- | --- |
| Rust ledger | 17 | the ledger histories, two of them also by the paths |
| Rust checker | 6 | the paths, 98 to 179 of the 266 rows |
| the recorder itself | 1 | the paths |
| Lean ledger | 16 | 1 to 7 generated vector theorems |
| Lean paths | 6 | 6 to 10 generated vector theorems |

All 46 were caught. The Lean ones run on the definitions and vectors only,
since a proof would fail first.

## Findings

1. **No difference was found** between the Rust ledger and the Lean one, or
   between the checker's calls and the Lean paths. Both first comparisons agreed
   on every row.
2. **An outcome that names no Buffer says nothing about the ones handed back.**
   `complete` admits `Unit`, `I32`, `Error` and `JoinAborted` with a Buffer in the
   resource list, and the join gives it to the creator. A doc example relies on
   this for `I32`. The checker compares the collected list with what it recorded,
   so no accepted program is affected. The Lean ledger models it, and
   `complete_*` rows pin it.

## What stays a premise

- **Rust and Lean correspond.** Measured on the vectors above, not proved.
- **The renderer** from vector rows to source text is test code.
- **The fragment.** The path theorem is about `QCore.SourceTaskFailures`
  programs. The ledger definition covers range leases, record outcomes, nested
  scopes and failed joins, but no theorem follows a program that uses them.
- **The emitted C.** Nothing here is about it, and no native run was made.

## Proposed row text (not applied)

R02, replacing "and no lent Buffer is altered before its loans return; the
compiled route is compared with the Lean lowerings on 430, 505 and 380 vectors,
not proved equal to them;":

> and no lent Buffer is altered before its loans return, and one Lean definition
> of ScopedTaskLedger admits every step of every path the checker follows on it
> and leaves nothing outstanding at any exit; the compiled route is compared with
> the Lean lowerings on 430, 505 and 380 vectors, the Rust ledger with the Lean
> one on 167 histories, and the checker's ledger calls with the Lean paths on 266
> programs, none of them proved equal;

The status and `full_conformance` do not move.

## Follow-ups

- `TASK-TRACE-LEDGER-ACCEPTANCE` is retired: both parts of its discharge are done.
- `CONF-SOURCE-TRACE-REFINEMENT` is amended to record this step.
- `TASK-LEDGER-PATHS-BEYOND-FRAGMENT` is new: the path theorem for programs with
  range leases, worker-fresh Buffers, records and nested scopes.

## Files

- `proof/QCore/TaskLedger.lean`, `proof/QCore/TaskLedgerPaths.lean`,
  `proof/QCore/TaskLedgerAcceptance.lean`, `proof/AuditTaskLedger.lean`: new.
- `proof/QCore/Vectors/TaskLedgerVectors.lean`,
  `proof/QCore/Vectors/TaskLedgerPathsVectors.lean`, `proof/QCore.lean`:
  generated.
- `crates/qcore-core/src/scoped_tasks.rs`: `LedgerStep`, `apply`, `recording`.
- `crates/qcore-core/src/task_execution.rs`: `task_ledger_paths`.
- `crates/qcore-core/tests/vectors/task_ledger.vectors.json`,
  `task_ledger_paths.vectors.json`: the vectors.
- `compiler/tests/task_ledger_vectors.rs`: new.
  `compiler/tests/source_task_failure_vectors.rs`: one test added.

Likely to conflict: `task_execution.rs` with a card that changes the task
checker, and `proof/QCore.lean` with any card that adds a Lean module (regenerate
it).

## Gate

Scoped gate at `1ae51c08b` against base `6db2669db`. The commit after it changes
only this report, the amendments' `measured_tip` and the generated index. Logs
are private, under `private/gate/`, `private/clippy.log` and
`private/l4371.log`.

| Step | Exit | Result |
| --- | --- | --- |
| submodules | 0 | 1 checked out |
| `cargo fmt --all -- --check` | 0 | |
| `cargo clippy --all-targets -- -D warnings` | 0 | |
| Lean audits, 4.35.0 | 0 | 770 audits, `AuditTaskLedger` among them |
| Python suite | 0 | 939 tests |
| Rust suite | 0 | 13056 passed, 0 failed, 28 ignored |
| two reevaluation probes | 0, 0 | |
| Clippy 1.100.0 on `qcore-core` and `qcore-compiler`, host and `x86_64-pc-windows-msvc` | 0, 0 | |
| the new Lean modules and `AuditTaskLedger` on 4.37.1 | 0 | in a private copy; the pin is unchanged |
| LLP64 fixture scan of the changed tests | 0 | 0 counted |

The audits use `propext`, `Classical.choice` and `Quot.sound` only.

Not run: the native C of any vector program, the provider gate, a Fluent Bit
audit, and the full or landing gate.
