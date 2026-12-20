# CONF-12: the task route's Buffer shared under a checked mutex, from source

Card CONF-12, rank 9 of the r0.3 conformance queue
(`docs/reviews/r0_3/acceptance.json` `open_followups`, area
`MUTEX-SHARE-CROSS-TASK-BUFFER`, rows R02 and R03), follow-up
`MUTEX-SHARE-CROSS-TASK-BUFFER-SOURCE`. Base `ca5fc96e1`, branch
`card/conf-12-mutex-share-cross-task-buffer-source`.

**Increment.** Source text now reaches CONF-10's model-level composition of
the task route's `ScopedTaskLedger` with the checked mutex.
`qcore_frontend::source_task_mutex` lowers a task-route spelling
(`let m = mutex guards b;`, `with lock` in the creator and in
`shared<Buffer>` workers, and the new capture `share b under m`) so that every
CFG path of the entry becomes one `ComposedEvent` trace checked by the
unedited `check_task_mutex_share`. The paths are the success path and the
failure edge of every allocation and every spawn, each under two child
placements, and the module is admitted only when all of them are. The
transferability judgment gains a third class direction, `mediated_under`,
which the mutex mode alone reads, so `admits(OwnedBuffer, ShareUnderMutex)`
admits into a `MutexShare` and `MUTEX_SHARING_GAP.requestable` is `true`.
Exactly one cell of each judgment matrix moves, and Lean proves that. CT46's
composed shape is bound by a compiler test to a Lean-decided trace, with a
proof leg through `aSharedBufferIsReachableOnlyThroughTheProtocol`. The
lowering is check-only. `compile_files` does not select it, which this card
pins. That driver half is the successor
`MUTEX-SHARE-CROSS-TASK-BUFFER-ROUTE`. No existing verdict, pin, digest,
lock or CT stage moves.

## Check before building

At base the follow-up was open as recorded:

- `transfer.rs` read `requestable: false`, and
  `admits(OwnedBuffer, ShareUnderMutex)` refused with `CountedReadShares`.
- `frontend_tasks.rs` had no `share` capture head; `share` was a `Q000`
  parse failure.
- `source_mutex.rs` refused `spawn`/`join` by name.
- Nothing in `crates/qcore-frontend` called `task_mutex_share`.

It was not discharged and depends on no other open entry.

## What changed, file by file

**Production code (behaviour changes are stated):**

- `crates/qcore-core/src/transfer.rs`
  - `TransferClass::MovedOnly` gains `mediated_under: Option<ShareProtocol>`
    and the accessor `mediated_under()`. The `ShareUnderMutex` arm of `admits`
    reads it. A kind with no mediated direction refuses exactly as before:
    its read protocol is named, or `CheckedMutex` when it has none.
  - `OwnedBuffer` and `ProtectedResource` carry `CheckedMutex` there;
    `StackLocal` and the aggregate class carry `None`.
  - `MUTEX_SHARING_GAP.requestable` is now `true`. Docs are updated.
  - **Behaviour change:** exactly the cell `(OwnedBuffer, ShareUnderMutex)`
    moves, from `Err(ProtocolUnavailable(CountedReadShares))` to
    `Ok(ShareUnderMutex(CheckedMutex))`. In the capture matrix that is
    `(OwnedBuffer, ShareUnderMutex, MutexShare)`.
- `crates/qcore-frontend/src/frontend_tasks.rs`
  - New `SourceCaptureMode::ShareUnderMutex { mutex }`, parsed from
    `share PLACE under NAME`.
  - `share` without `under NAME` is a parse error with its own text.
  - The pinned modeless-capture message is unchanged.
- `crates/qcore-frontend/src/source_tasks.rs`
  - `transfer_mode` and `mode_spelling` gain an arm each, and two
    `admitted_contracts` patterns gain `..`, so every message is unchanged.
  - **Behaviour change:** `spawn_inputs` refuses a share capture by name
    (`Q600`). The task route is only reached when no `mutex guards` is
    declared, so there is no generation for the capture to name. The refusal
    comes before closure parameter typing and before the judgment, which
    would now admit the classification.
- `crates/qcore-frontend/src/source_task_mutex.rs` (new). The lowering:
  - `has_source_task_mutex`;
  - `lower_source_task_mutex` and `check_source_task_mutex`;
  - `LoweredTaskMutexModule::{check, locate}`.

  Refusals are located at the refused event's own span. The code is `Q600`
  for the ledger and the composition, and the mutex model's own `Q6xx`;
  projected indices are mapped back to composed indices. The module header
  gives its grammar and what decides what. The lowering decides names and
  path shape only. Every admission belongs to the judgment, the share, reach
  and release gates, the ledger or the mutex model.
- `crates/qcore-frontend/src/source_mutex.rs`: `event_index` becomes
  `pub(crate)` with a doc comment. Its body is unchanged.
- `crates/qcore-frontend/src/lib.rs`: `pub mod source_task_mutex;`.
- `crates/qcore-core/src/task_mutex_share.rs`: module doc only.

**Lean:**

- `proof/QCore/Transferability.lean`: the third `Class.movedOnly` field,
  `mediatedUnder`, and the updated `admits`/`refuse`. The theorem changes are
  listed under Theorems.
- `proof/QCore/MutexShareCrossArms.lean`: three-field patterns, and arm D
  restated over `fedKinds`.
- `proof/QCore/TaskMutexShareSource.lean` and
  `proof/AuditTaskMutexShareSource.lean` (new).
- Audit lines updated in `AuditTransferability.lean`,
  `AuditMutexShareCross.lean` and `AuditMutexShareCrossArms.lean`.
- `proof/QCore.lean`: generated roots.

**Tests:**

- `crates/qcore-core/tests/unit/transfer.rs`: matrices from 9 to 10 cells;
  `the_mutex_protocol_is_requestable_for_exactly_two_kinds` (renamed); the gap
  constant pinned `true`.
- `crates/qcore-frontend/tests/mutex_share_cross.rs`: the gap pin.
- `crates/qcore-frontend/tests/mutex_share_cross_arms.rs`: arm C's admitting
  set is `[OwnedBuffer, ProtectedResource]`, and arm D is restated over the
  fed kinds.
- `crates/qcore-frontend/tests/source_task_mutex.rs` (new): 16 tests.
- `compiler/tests/ct46_task_buffer_composed_leg.rs` (new): 4 tests, with the
  fixture `compiler/tests/fixtures/task_mutex_share/ct46_task_buffer.qr`.
- `compiler/tests/ct_task_refusal_proof_legs.rs`: one match arm.
- `compiler/tests/qr_lexical_selector_census.rs`: the function-header
  `spawn`/`join` counts go from 162 to 163. The new fixture's effect row is
  one more tracked source, on CONF-02's precedent. This is a census pin, not a
  verdict.

**Docs:**

- `docs/agents/rules/15o.md`: an appended paragraph, regenerated into
  `docs/agents/concurrency.md`.
- `docs/QCORE_IMPLEMENTED_GRAMMARS_r0_3.md`: one G02c bullet. It marks the
  lowering as frontend-only.

## The lowering

| Source | Composed events |
|---|---|
| `let b = qcore_buffer_new(INT)?;` | `Acquire`. Failure edge: no `Acquire`, then the release. |
| `let m = mutex guards b;` | `Protect` |
| `thread scope s { … }` | `EnterScope` … `ExitScope` |
| `let h = spawn s w(share b under m, …)?;` | `Spawn` with the declared shares, then the worker's body and `Complete`. Failure edge: no `Spawn`, then the release. |
| `join move h;` | `Join` |
| `with lock m as g { … }` (creator) | `Lock` … `Unlock` |
| `with lock cell as g { … }` (worker; `cell: shared<Buffer>`) | `Lock` on the share's generation … `Unlock` |
| `open g;`, `close g;`, `close g unchanged;` | `OpenInvariant`, `CloseInvariant` (declared, or the checked `NoWriteOccurred`) |
| `read x [with g];`, `write x [with g];` | `Access` |
| `drop b;` | `Unprotect` of each live generation over `b` (newest first), then `Drop` |

- **The release on a failure edge.** Every outstanding child is joined first,
  then generations are destroyed, Buffers dropped and scopes exited. A normal
  exit releases nothing implicitly. Anything left there is the composition's
  `Unfinished` refusal, or the ledger's `ScopeBusy`.
- **Schedules.** Each CFG path is lowered twice: every child body after its
  spawn, and every child body before its join. The reach and release rules
  are interleaving-independent. The mutex checker's quiescence is not (CONF-10's
  `rule_three_refuses_a_release_the_mutex_checker_alone_admits`), so the
  release gate is kept and both extreme placements are checked. This card does
  not claim any test where the two placements disagree.

## Theorems

Closures are within `{propext, Classical.choice, Quot.sound}`, with no
placeholders and no project axioms.

**`QCore.TaskMutexShareSource`** (new, audit `AuditTaskMutexShareSource.lean`):

| Theorem | Statement |
|---|---|
| `theTaskBufferCrossesOnlyIntoAMutexShare` | `share … under …` of the Buffer is admitted into `mutexShare` and refused into every other parameter kind |
| **`aTaskBufferShareIsReachableOnlyThroughTheProtocol`** | the proof leg. An admitted capture names `checkedMutex`, and in any composed schedule whose projection the mutex model admits, a reach of a protected Buffer names a guard its own task holds over the protector. It goes through `TaskMutexShare.aSharedBufferIsReachableOnlyThroughTheProtocol`. |
| `pathsCount`, `everyCfgPathIsChecked`, `anAdmittedModuleAdmitsEveryPath` | the path plan: the normal exit plus each fallible site's failure edge, times two schedules. Admission is the conjunction over all of them. |
| `krun_joins` | the kernel's joins clear exactly the joined children's shares |
| **`theFailureCleanupPassesTheReleaseGate`** | when every outstanding share is held by a joined child, the release gate then admits every destruction and every drop |
| `releasingBeforeJoiningIsRefused`, `theReleaseJoinsFirst` | the order is load-bearing, and the release this module defines begins with the joins |
| `ct46TaskBufferKernelAdmits`, `ct46TaskBufferEveryReachIsGuarded`, `ct46TaskBufferCrossesUnderItsGeneration`, `ct46TaskBufferLenderKeptCustody` | decided over the literal CT46 trace that the compiler test binds |

**`QCore.Transferability`** (restated):

| Theorem | Statement |
|---|---|
| `theClassificationIsPinned`, `theAdmissionMatrixIsPinned`, `theCaptureMatrixIsPinned`, `conservativity_over_prior_seventeen_kinds` | one more cell each |
| `theMutexProtocolIsReachableForExactlyTwoKinds` | replaces `…ExactlyOneKind`. One kind reads under the mutex, two carry it in the mediated direction, two `(kind, mode)` pairs reach it, and none lends under it. |
| `theTaskBuffersMutexGapIsClosed` | replaces `…StaysOpen` |
| **`conf12MovesExactlyOneCell`** (new) | compared with the pre-card judgment, the only moved `(kind, mode)` cell is `(ownedBuffer, shareUnderMutex)` |
| `aCrossProtocolRequestNamesTheKindsOwnProtocol` | the first conjunct's subject is now `stackLocal` |
| `eachProtocolIsRequestedByExactlyOneMode`, `everyAdmittedTransferIsBacked`, `refusalComplementsAdmission`, `theBoundaryIsDecidedExactlyOnce` | hold unedited |

**`QCore.MutexShareCrossArms`:**

- `theLookupAlwaysHits` is now quantified over
  `fedKinds = [protectedResource, mutexGeneration, unmodeled]`, the only kinds
  `lower_declared_share` constructs.
- `theTaskBufferAdmitsButIsNeverFed` is new.
- Arm D of `source_mutex.rs` stays unreachable, now because of the kinds that
  lowering feeds. Uniqueness of the admitting kind no longer holds, because
  the Buffer admits too.

**Audits:** `check_lean_audits.py` audits go from 707 to 708.

## Rust binding and controls

**`crates/qcore-frontend/tests/source_task_mutex.rs`.** Each control differs
from the flagship by one statement or token and asserts code plus fragment.

- **Admitted.**
  - The flagship: one allocation and one spawn give 3 CFG paths times 2
    schedules, so 6 certificates. On the normal path there is one admitted
    share and one mediated, guarded write by task 1. The allocation-failure
    path is empty. The spawn-failure path has no `Spawn` and ends
    `Unprotect, Drop, ExitScope`. The two schedules place the child's lock
    differently.
  - Two children, the second spawn failing: on that edge the outstanding
    child's `Join` precedes the `Unprotect`.
- **Mutex model.**
  - the child's unguarded write: `Q611 UnguardedProtectedAccess`;
  - the creator's unguarded read: `Q611`;
  - a write without `open`: `Q613 WriteWithClosedInvariant`.
- **Composition.**
  - `drop` before `join`: `UnprotectWhileShared` (rule 3);
  - a share under another Buffer's generation: `ShareProtocolMismatched`;
  - a share under a destroyed generation: `ShareProtocolAbsent`;
  - no `drop` at a normal exit: `Unfinished`.
- **Ledger.** No `join`: `ScopeBusy`.
- **Judgment.** A share into `own<Buffer> use one`: `ReceivedKindMismatch`.
- **Lowering and resolution.**
  - a `move` capture;
  - `under q` unresolved (`Q013`), and `under buffer` (not a generation);
  - a spawn without `throws<SpawnError>`.
- **Task route.** A share capture is refused by name.
- **Parser.** `share buffer` without `under` does not parse.

**`compiler/tests/ct46_task_buffer_composed_leg.rs`:**

- The fixture is admitted on all 6 paths. The normal `AfterSpawn` trace,
  rendered in Lean syntax, equals the literal between the proof file's
  `BEGIN/END ct46TaskBufferTrace` markers (17 events). The four theorems are
  checked as audited.
- Two controls: an unguarded child reach (`Q611`) and a release before the
  join (`UnprotectWhileShared`).
- `compile_files` on the fixture still refuses `Q600` "outside
  source.mutex.guard.v1". That pins the boundary this card does not cross.

**Mutation, measured once, harness not shipped.** Swapping the failure edge's
release so that releases come before joins turned
`a_failure_edge_joins_every_outstanding_child_before_it_releases` red (1 of
16). The file was restored by rewriting its bytes, with the round trip
asserted.

**Correspondence.** The Rust `Step`/`emit_path`/`release` to Lean
`Step`/`paths`/`release` correspondence is kept by review and by the shape
assertions above (constraint 28). It is not proved. No decision table exists
in the lowering, so no decision vectors were added. The kernel trace is bound
by the literal comparison.

## Verdict movement

No pinned verdict, CT stage, digest, lock or diagnostic golden moves. The
judgment cell above is the one intended movement. It is pinned in Rust
(`transfer.rs` unit tests) and Lean (`conf12MovesExactlyOneCell`). No
published result depends on it: the mutex route never feeds `OwnedBuffer`,
and the task route refuses the capture by name before asking. Nothing moves
toward `Safe`. No Fluent Bit, corpus or gateway file changed, so no production
measurement was made. Constraint adversarial cases
(`adversarial_never_safe.json`) are gateway C-analysis shapes and do not
apply.

## What stays open

- **`MUTEX-SHARE-CROSS-TASK-BUFFER-ROUTE`** (registered):
  - `compile_files` route selection for these modules (they still reach
    `source.mutex.guard.v1` and are refused at `spawn`);
  - an execution profile and certificate publication;
  - C emission and native/sanitized runs;
  - CT46's pinned record (`expected.json`, `ct_manifest.json` stages and
    notes) naming the composed leg.

  The leg is test-bound here, and CT46's own fixture and stages are
  untouched.
- Payload values are not modelled. The lowering admits integer literals at
  allocation and no value-returning reads.

## Row edits for the integrator (not applied)

- **R02 `remaining_boundary`** (matrix and acceptance.json `findings`). Replace
  "but no task-route source text reaches that composition
  (MUTEX-SHARE-CROSS-TASK-BUFFER-SOURCE)" with "and since CONF-12 task-route
  source text reaches it (qcore_frontend::source_task_mutex: every CFG path,
  allocation and spawn failure edges included, checked by
  check_task_mutex_share; the judgment admits (OwnedBuffer, ShareUnderMutex);
  MUTEX_SHARING_GAP requestable), check-only and not yet selected by
  compile_files (MUTEX-SHARE-CROSS-TASK-BUFFER-ROUTE)".
- **R03 `remaining_boundary`.** Replace "composition with the scoped-task
  ledger at the model level only (CONF-10; no task-route source spelling,
  MUTEX-SHARE-CROSS-TASK-BUFFER-SOURCE)" with "composition with the
  scoped-task ledger reached from task-route source by a check-only frontend
  lowering (CONF-10, CONF-12), not yet a compile route
  (MUTEX-SHARE-CROSS-TASK-BUFFER-ROUTE)".
- **R02 and R03 `evidence`.** Add
  `docs/reports/conf-12-mutex-share-cross-task-buffer-source/README.md`.
- **acceptance.json `open_followups`, area `MUTEX-SHARE-CROSS-TASK-BUFFER`.**
  - `status`: "Task-route source reaches the composed task/mutex check
    (CONF-12); the judgment admits the Buffer under a mutex and
    MUTEX_SHARING_GAP is requestable; compile_files does not yet select the
    lowering".
  - `evidence`: this report.
  - `trackers`: replace both entries with
    `MUTEX-SHARE-CROSS-TASK-BUFFER-ROUTE`.
- **R04 `residual_trackers`.** Replace `MUTEX-SHARE-CROSS-TASK-BUFFER` with
  `MUTEX-SHARE-CROSS-TASK-BUFFER-ROUTE`.

## Findings

- The judgment's one-protocol-per-direction shape was the real blocker. A
  third direction resolves it without moving any other cell, and that is
  proved (`conf12MovesExactlyOneCell`).
- Arm D of `lower_declared_share` was "dead by uniqueness of the admitting
  kind". That premise is now false. The arm stays dead because of what the
  mutex lowering feeds, which is a narrower and still checked argument. The
  wave-34 warning that a second mutex-bearing kind revives the arm did not
  come true here, because the second kind is decided on another route.

## Files likely to conflict

- `crates/qcore-frontend/src/source_mutex.rs` (one visibility change;
  CONF-13 touches this route)
- `proof/QCore/MutexShareCrossArms.lean` and its audit, `proof/QCore/Transferability.lean`
  and its audit, `proof/AuditMutexShareCross.lean`
- `crates/qcore-core/src/transfer.rs` and its unit tests
- `crates/qcore-frontend/src/frontend_tasks.rs`,
  `crates/qcore-frontend/src/source_tasks.rs`,
  `crates/qcore-frontend/src/lib.rs`
- `docs/agents/rules/15o.md`, `docs/agents/concurrency.md`,
  `docs/QCORE_IMPLEMENTED_GRAMMARS_r0_3.md`
- `proof/QCore.lean`, `docs/reports/INDEX.md` (generated)

## Gate

Scoped card gate: `sh private/toolchain/env.sh python3 scripts/gate_scope.py
--base ca5fc96e1 --out private/gate`, run at `dad969838`. The gate as a whole
exited 1 because of the Rust suite. Logs are worktree-private under
`private/gate/`.

| Step | Exit | Counts |
|---|---|---|
| submodules | 0 | 1 submodule, none moved |
| fmt | 0 | |
| clippy (Linux, all targets) | 0 | |
| lean (`check_lean_audits.py`, whole project) | 0 | 708 audits |
| python (`unittest discover -s scripts/tests`) | 0 | 938 tests |
| rust-suite (`run_test_binaries.py`) | **101** | 825 units, 11,788 passed, **1 failed**, 27 ignored, 871 summaries |
| reevaluation_probe / reevaluation_followup | 0 / 0 | |

**The one failure was this card's census pin, now updated.**
`qr_lexical_selector_census::every_tracked_selector_word_stands_where_pinned`
counts tracked sources whose function header spells `spawn`/`join`. The new
fixture made that 163 where 162 was pinned. The pin is updated with a comment
in the following commit, and the unit was rerun outside the gate:
`cargo test -p qcore-compiler --test qr_lexical_selector_census` gives 2
passed, 0 failed, 1 ignored. The whole gate was not rerun for that one-line
pin; the rust-suite step had queued about 40 minutes before it started.

**Other checks, outside the gate:**

- Windows-target Clippy (`x86_64-pc-windows-msvc`,
  `CARGO_TARGET_DIR=private/win-target`) exited 0 for
  `-p qcore-core -p qcore-frontend --all-targets`, and for `-p qcore-compiler
  --test ct46_task_buffer_composed_leg --test ct_task_refusal_proof_legs`.
- The LLP64 scan of every changed and new path found 0 hits.
- `apply_amendments.py --check` exited 0, and so did `check_report_hygiene.py`.
