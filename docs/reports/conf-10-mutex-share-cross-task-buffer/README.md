# CONF-10: the task route's Buffer under a checked mutex, both ledgers on one trace

Card CONF-10, rank 9 of the r0.3 conformance queue
(`docs/reviews/r0_3/acceptance.json` `open_followups`, area
`MUTEX-SHARE-CROSS-TASK-BUFFER`, rows R02 and R03). Base `0a17d0991`, branch
`card/conf-10-mutex-share-cross-task-buffer`.

**Increment.** The task route's `own<Buffer>` can now be shared with a child
under a checked mutex at the **model level**, and the mutex profile is composed
with `ScopedTaskLedger`. `qcore_core::task_mutex_share` gives one composed
trace to the unedited ledger and the unedited `CheckedMutexInvariantV1`
checker. Four refusing composition rules decide what neither checker sees. Two
of them are shown to be load-bearing: each refuses a trace that the mutex
checker alone admits. `QCore.TaskMutexShare` carries card `MUTEX-SHARE-CROSS`'s
reach theorem across to the composed trace without editing the mutex model.
It also proves that while a share is outstanding, the lender keeps custody
along every admitted trace. This is the **first slice** of the L-sized
follow-up. No source text reaches the composition yet, so
`MUTEX_SHARING_GAP.requestable` stays `false`, the transferability judgment does
not move, and CT46's mapping is untouched. The remaining work is the successor
`MUTEX-SHARE-CROSS-TASK-BUFFER-SOURCE`. No verdict, pin, digest or lock moves.

## Check before building

At base the gap was still open as described. The code checks below confirm it:

- `crates/qcore-core/src/transfer.rs` `MUTEX_SHARING_GAP` reads
  `requestable: false`, and `admits(OwnedBuffer, ShareUnderMutex)` refuses with
  `CountedReadShares`.
- `crates/qcore-core/src/scoped_tasks.rs` says "This ledger does not model …
  mutexes".
- `source_mutex.rs` refuses the task route's `spawn`/`join` forms by name, and
  `source_epoch_tasks.rs` refuses a mutex generation in a composed body
  (`T08-COMPOSE-GUARD`).
- Nothing composed the two checkers.

The follow-up was therefore open and not blocked. It cannot be finished in one
card, for these reasons:

- The task route's source lowering (`source_tasks.rs`, about 4,500 lines, CFG
  based, with failure edges on every spawn and allocation) has no `mutex`,
  `with lock` or guard forms.
- The judgment holds one sharing protocol per kind and direction, so admitting
  `(OwnedBuffer, ShareUnderMutex)` restructures `TransferClass` and four
  `QCore.Transferability` theorems.

This card delivers the slice that both of those depend on: the composition
itself.

## What changed, file by file

- `crates/qcore-core/src/task_mutex_share.rs` (new). This is the composed
  alphabet `ComposedEvent`:
  - events: acquire, scope enter/exit, protect, spawn with declared
    `MutexShare`s, lock/open/close/unlock, whole-payload access with an
    optional guard, complete, join, unprotect, drop;
  - the positionwise mutex projection `project_mutex_program`;
  - the checker `check_task_mutex_share`;
  - the three gates `share_gate`, `reach_gate` and `release_gate`, as pure
    `const fn`s.

  The ledger is called only through its public API (`acquire`, `enter_scope`,
  `use_resource`, `reserve` with no custody moves, `commit`, `read_resource`,
  `complete`, `join`, `drop_resource`, `exit_scope`). A trace is admitted only
  when the ledger admits every ledger act, the rules admit every event, and the
  mutex checker certifies the whole projection.
- `crates/qcore-core/tests/unit/task_mutex_share.rs` (new): 23 unit tests,
  listed under Controls.
- `crates/qcore-core/tests/vectors/task_mutex_share.vectors.json` (new): the
  three gates' whole truth tables (8 + 4 + 2 rows).
- `compiler/tests/task_mutex_share_vectors.rs` (new): binds those vectors to
  the Rust gates.
- `crates/qcore-core/src/lib.rs`: `pub mod task_mutex_share;`.
- `crates/qcore-core/src/transfer.rs`: a doc paragraph on `MUTEX_SHARING_GAP`
  only. It says the model-level composition is not a capture mode, so the
  constant does not move.
- `proof/QCore/TaskMutexShare.lean` (new) and `proof/AuditTaskMutexShare.lean`
  (new).
- `proof/QCore/Vectors/TaskMutexShareVectors.lean` (generated) and
  `proof/QCore.lean` (generated roots).
- `docs/agents/rules/15o.md`: an appended paragraph, which is then regenerated
  into `docs/agents/concurrency.md`.

**Production code changes:** one new core module plus a doc comment. No
existing function's behaviour changes. Nothing in `crates/qcore-frontend` or
`compiler/src` changes.

## The composition rules

| Rule | Decides | Why neither checker can |
|---|---|---|
| 1 share gate | the generation is live (else *absent*), protects this very Buffer (else *mismatched*), and the creator holds the Buffer's ledger custody (else *no custody*) | the ledger cannot see a generation; the mutex model reads no declaration |
| 2 reach gate | a custodian's reach is a ledger act and a mutex access; a sharer's reach is a mutex access only; anything else is refused | the mutex model admits a guarded reach by **any** task; the ledger grants a sharer nothing |
| 3 release gate | no drop of the Buffer and no destruction of its generation while a share is outstanding (spawn..join) | the mutex checker orders releases against **this** interleaving's happens-before; the ledger does not know the share exists |
| 4 activity/completion | the acting task is active in the ledger; at the end every child is joined, every Buffer dropped, every generation destroyed and every scope exited | mutex-only events are invisible to the ledger |

**Load-bearing, measured.** Two traces show that the rules do work the mutex
checker does not:

- `rule_two_refuses_an_undeclared_reach_the_mutex_checker_alone_admits`. The
  child holds no share and reaches under its own guard. The mutex checker
  returns `Ok` and the composition refuses.
- `rule_three_refuses_a_release_the_mutex_checker_alone_admits`. The creator
  re-acquires the generation after the child's section, destroys it and drops
  the Buffer, all before the join. This is ordered in that one interleaving, so
  the mutex checker returns `Ok`. The composition refuses it, because another
  interleaving would let the unjoined child reach freed memory.

**Mutation.** Making `release_gate` always admit and `reach_gate` answer
`Mediated` for a non-sharer turned 6 of the 23 unit tests red. Both mutations
were applied in one run and then restored.

## Theorems (`QCore.TaskMutexShare`, audit `AuditTaskMutexShare.lean`)

The closures are within `{propext, Classical.choice, Quot.sound}`. There are no
placeholders and no project axioms. The mutex model is not edited.

| Theorem | Statement |
|---|---|
| `projectEvent_length_le_one` | the projection is positionwise: each composed event gives at most one mutex event |
| `projectTrace_append`, `projectTrace_access` | the projection is an append homomorphism, and a reach projects to the access of the Buffer's whole payload |
| **`aSharedBufferIsReachableOnlyThroughTheProtocol`** | in any composed schedule whose projection the mutex model admits, any reach of a protected Buffer (by creator, sharer or anyone), at any point, names a guard that its own task holds over the Buffer's protector. Obtained by carrying `MutexShareCross.everyReachAlongAnAdmittedTraceHoldsTheProtocol` across the projection |
| `anUnguardedReachOfAProtectedBufferIsNeverAdmitted` | corollary: an unguarded reach is never part of an admitted composed schedule |
| `shareGate_admit_iff`, `reachGate_undeclared_iff`, `releaseGate_iff` | each gate's exact admission condition |
| `share_gate_vectors_hold`, `reach_gate_vectors_hold`, `release_gate_vectors_hold` | the generated vector tables, which the Rust test also asserts |
| `aSharedBufferIsNeverDropped`, `aSharingGenerationIsNeverDestroyed`, `anUndeclaredReachIsRefused`, `aShareNamingNoGenerationIsRefused` | the rules on the kernel step, each failing closed |
| `kstep_preserves_pinned`, **`theLenderKeepsCustodyWhileShared`**, `theEmptyStateIsPinned` | along every admitted kernel trace, every outstanding share's Buffer is still in custody. This holds for every interleaving, which is the property rule 3 exists for |

**Correspondence.** The Lean kernel abstracts the ledger's custody as a list of
`(buffer, custodian)` pairs. That Rust/Lean correspondence is kept by review
(constraint 28) and by the vectors for the gates. It is not proved. The ledger's
own rules (reservation, commit, completion, join, scope) are the unedited Rust
ledger's. They are tested here, and their Lean model is not extended.

## Controls

Every control differs from the flagship by one event or one field. Each
asserts who refuses it.

- **Admitted.**
  - The flagship: the creator reads under its section while the child writes
    under its own, then join, unprotect, drop and exit. It produces 10 ledger
    acts and 13 mutex events, with one admitted share and one mediated reach.
  - The custodian-only trace (no child).
- **Composition refusals.**
  - absent, mismatched, no custody (a sharer trying to share onward), duplicate
    share;
  - undeclared reach;
  - drop while shared, unprotect while shared;
  - a finished child acting;
  - unjoined child, live generation, and undropped Buffer at the end.
- **Ledger refusals.** A join before the child completes (`ChildNotCompleted`),
  and a scope exit before the join (`ScopeBusy`).
- **Mutex-checker refusals.**
  - the child's unguarded write (`Q611`);
  - the creator's unguarded read (`Q611`; the creator is held to the same
    protocol);
  - a reach under a guard the child does not hold.

## Verdict movement

None. No existing test, pin, digest, lock or CT stage is touched. No Fluent Bit
or corpus measurement was needed or made, because no gateway, contract or
provider file changed.

## What stays open

- **`MUTEX-SHARE-CROSS-TASK-BUFFER`** stays open and is amended. Its discharge
  condition (a task-route *source* module, `MUTEX_SHARING_GAP` true, a mapped CT
  case with a proof leg) is not met. What is missing is exactly the successor
  `MUTEX-SHARE-CROSS-TASK-BUFFER-SOURCE`, registered with these parts:
  - a source spelling on the task route: `let m = mutex guards b;`, `with lock`
    in task bodies, and a `share b under m` capture with a worker parameter
    type;
  - a lowering of every CFG path into a `ComposedEvent` trace checked by
    `check_task_mutex_share`;
  - the judgment's row admitting `(OwnedBuffer, ShareUnderMutex)`, which
    restructures `TransferClass` and updates
    `theTaskBuffersMutexGapStaysOpen`, `theMutexProtocolIsReachableForExactlyOneKind`
    and `eachProtocolIsRequestedByExactlyOneMode`;
  - the gap flipped to `true`;
  - CT46, or a new CT case, mapped with the composed shape and a proof leg
    through `aSharedBufferIsReachableOnlyThroughTheProtocol`.
- **No C emission and no native run.** Nothing is claimed about contention, data
  races, deadlock or the C memory model.

## Row edits for the integrator (not applied)

`quirin-amendments/2` cannot express these.

- **R02 `remaining_boundary`** (matrix and acceptance.json `findings`). Replace
  "The checked mutex route has its own child tasks (T03-F, MUTEX-SHARE-CROSS)
  but is not composed with ScopedTaskLedger (MUTEX-SHARE-CROSS-TASK-BUFFER)."
  with "The checked mutex route has its own child tasks (T03-F,
  MUTEX-SHARE-CROSS), and since CONF-10 it is composed with ScopedTaskLedger at
  the model level (qcore_core::task_mutex_share: one trace, both unedited
  checkers, QCore.TaskMutexShare), but no task-route source text reaches that
  composition (MUTEX-SHARE-CROSS-TASK-BUFFER-SOURCE)."
- **R03 `remaining_boundary`.** Replace "no composition with the scoped-task
  ledger (MUTEX-SHARE-CROSS-TASK-BUFFER)" with "composition with the scoped-task
  ledger at the model level only (CONF-10; no task-route source spelling,
  MUTEX-SHARE-CROSS-TASK-BUFFER-SOURCE)".
- **R02 and R03 `evidence`.** Add
  `docs/reports/conf-10-mutex-share-cross-task-buffer/README.md`.
- **acceptance.json `open_followups`, area `MUTEX-SHARE-CROSS-TASK-BUFFER`.**
  - `status`: replace the current text with "The mutex profile is composed with
    ScopedTaskLedger over one trace at the model level (CONF-10); no task-route
    source spelling reaches it and MUTEX_SHARING_GAP stays false".
  - `evidence`: replace with this report.
  - `trackers`: add `MUTEX-SHARE-CROSS-TASK-BUFFER-SOURCE`.

## Findings

- The mutex checker's destruction rules are interleaving-relative: quiescence is
  judged against the recorded happens-before. A composition that relied on them
  for custody would admit a release that another schedule makes a
  use-after-free. That is measured, and it is why rule 3 exists. Any future
  source lowering onto this kernel must keep rule 3 and must not defer to the
  checker.

## Files likely to conflict

- `proof/QCore.lean` (generated roots)
- `crates/qcore-core/src/lib.rs` (one module line)
- `docs/agents/rules/15o.md` and `docs/agents/concurrency.md` (appended
  paragraph, regenerated)
- `crates/qcore-core/src/transfer.rs` (doc only)
- `docs/reports/INDEX.md`

## Gate

Scoped card gate: `sh private/toolchain/env.sh python3 scripts/gate_scope.py
--base 0a17d0991 --out private/gate`, run at `fd05bc0df`. The gate as a whole
exited 1, because of the Python step. Logs are worktree-private under
`private/gate/`.

| Step | Exit | Counts |
|---|---|---|
| submodules | 0 | 1 submodule, none moved |
| fmt | 0 | |
| clippy (Linux, all targets) | 0 | |
| lean (`check_lean_audits.py`, whole project) | 0 | 705 audits |
| python (`unittest discover -s scripts/tests`) | **1** | 938 tests, 1 failure |
| rust-suite (`run_test_binaries.py`) | 0 | 11,719 passed, 0 failed, 27 ignored, 865 summaries |
| reevaluation_probe / reevaluation_followup | 0 / 0 | |

**The Python failure was a defect in this card, now fixed.**
`test_decision_vectors.test_every_vector_file_is_audited_in_lean` requires the
vector file's audit to print the generated `*_vectors_count` theorems, and
`AuditTaskMutexShare.lean` printed only `*_vectors_hold`. The fix adds three
`#print axioms` lines to that one audit file and changes nothing else.

The whole gate was not rerun for that fix. The two affected steps were rerun
after the fix, outside the gate:

| Step | Exit | Counts |
|---|---|---|
| `gate_slot.py lean -- gate_lean.py --module QCore.TaskMutexShare --module QCore.Vectors.TaskMutexShareVectors --audit AuditTaskMutexShare.lean` | 0 | 1 audit |
| `python3 -m unittest discover -s scripts/tests` (`private/python-rerun.log`) | 0 | 938 tests OK |

**Other checks, outside the gate:**

- Windows-target Clippy (`x86_64-pc-windows-msvc`, `CARGO_TARGET_DIR=private/win-target`)
  exited 0 for `-p qcore-core --all-targets` and for
  `-p qcore-compiler --test task_mutex_share_vectors`.
- The LLP64 scan of the changed paths found 0 hits.
- `apply_amendments.py --check`, `check_report_hygiene.py` and
  `gen_decision_vectors.py --check` each exited 0.

Lean audits go up by 1 (`AuditTaskMutexShare.lean`). The acceptance matrix's
Lean-count fields are the integrator's to regenerate at landing.
