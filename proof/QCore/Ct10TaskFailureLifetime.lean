-- SPDX-License-Identifier: Apache-2.0
--
-- Licensed under the Apache License, Version 2.0 (the "License");
-- you may not use this file except in compliance with the License.
-- You may obtain a copy of the License at
--
--     http://www.apache.org/licenses/LICENSE-2.0
--
-- Unless required by applicable law or agreed to in writing, software
-- distributed under the License is distributed on an "AS IS" BASIS,
-- WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
-- See the License for the specific language governing permissions and
-- limitations under the License.

import QCore.BitfieldSourceConcurrency

/-!
# Card `CT10-TASK-FAILURE-LIFETIME`: task-failure lifetime and bit-field concurrency boundary

Formalizes the fail-closed conformance boundary for `CT10-TASK-FAILURE-LIFETIME`,
corresponding to:

* `crates/qcore-c-gateway/src/parallel_race.rs` (bit-field storage-unit run
  tracking in `RecordMemberTable` / `parse_record_body` and polarity-aware
  `SpawnFailurePolarity` / `spawn_branch_outcome_in_condition` for
  `pthread_create` vs. pointer-returning spawners),
* `crates/qcore-core/src/disjoint_footprint.rs` (`FieldStorage::BitfieldUnit`,
  `FootprintDiagnostic::SharedBitfieldUnit`),
* `crates/qcore-c-gateway/tests/ct10_task_failure_lifetime.rs` (standalone
  LLP64-safe conformance suite covering both `c.parallel.race.v1` and C11
  gateway `legacy_c` custody).

## What this module proves

1. **Verdict lattice (`Verdict`, `Verdict.join`)**:
   - `safe < unknown < unsafe_`, with `branch_join_safe_iff_both_safe`.
2. **Same-storage-unit bit-field concurrency (`bitfieldConcurrencyVerdict`)**:
   - Simultaneous writes to adjacent bit-fields in the same storage unit
     without a common lock are refused (`unsafe_`, never `safe`), regardless of
     bit offsets and widths (`same_unit_unsynchronized_never_safe`).
   - Synchronizing both writes under a common lock certifies `safe`
     (`same_unit_synchronized_admitted`).
   - Distinct storage units with disjoint byte ranges (e.g. separated by a
     zero-width bit-field `: 0` or a non-bitfield member) certify `safe`
     (`distinct_units_disjoint_bytes_admitted`).
3. **Spawn-failure & unjoined-sibling lifetime custody (`taskFailureVerdict`)**:
   - A spawn-failure branch that leaves an earlier live sibling unjoined
     (CT10/CT13 second-spawn failure), joins an unspawned handle, leaks the
     payload, or double-releases the payload is NEVER `safe`.
   - An uncontracted spawn fails closed to `unknown` (never `safe`).
   - Joining the live first sibling on second-spawn failure and releasing the
     payload exactly once certifies `safe`.
4. **Spawn-result branch polarity (`SpawnFailurePolarity`, `workerLiveOnThenArm`)**:
   - For `nonZeroFails` spawners (`pthread_create`, `thrd_create`), `eqZero`
     (`ret == 0`) and `logicalNot` (`!ret`) keep the worker LIVE on the `then`
     arm (`pthread_create_zero_branch_keeps_worker_live`), preventing the
     false-`Safe` hazard where freeing or racing inside `if (ret == 0)` drops
     the live worker.
-/

namespace QCore.Ct10TaskFailureLifetime

open QCore.DisjointFootprint
open QCore.BitfieldSourceConcurrency

/-! ## 1. Three-value verdict lattice (`Safe < Unknown < Unsafe`) -/

inductive Verdict where
  | safe
  | unknown
  | unsafe_
  deriving DecidableEq, Repr

def Verdict.rank : Verdict → Nat
  | .safe => 0
  | .unknown => 1
  | .unsafe_ => 2

def Verdict.join (a b : Verdict) : Verdict :=
  if a.rank ≥ b.rank then a else b

theorem branch_join_safe_iff_both_safe (a b : Verdict) :
    Verdict.join a b = .safe ↔ a = .safe ∧ b = .safe := by
  cases a <;> cases b <;> decide

theorem verdict_join_unsafe_left (b : Verdict) :
    Verdict.join .unsafe_ b = .unsafe_ := by
  cases b <;> decide

theorem verdict_join_unsafe_right (a : Verdict) :
    Verdict.join a .unsafe_ = .unsafe_ := by
  cases a <;> decide

/-! ## 2. Bit-field storage-unit concurrency boundary -/

inductive Synchronization where
  | unsynchronized
  | commonLock
  deriving DecidableEq, Repr

/-- Composed bit-field concurrency verdict over `BitfieldSourceConcurrency.sourceDecision`:
    if the two worker writes hold a common lock, the pair is synchronized (`safe`);
    otherwise, an overlapping pair is judged by `sourceDecision` (`disjoint` -> `safe`,
    any refusal including `sharedBitfieldUnit` -> `unsafe_`). -/
def bitfieldConcurrencyVerdict
    (left right : WorkerWrite) (sync : Synchronization) : Verdict :=
  match sync with
  | .commonLock => .safe
  | .unsynchronized =>
      match sourceDecision left right with
      | none => .safe
      | some .disjoint => .safe
      | some .overlapping => .unsafe_
      | some (.refused _) => .unsafe_

/-- Simultaneous unsynchronized writes to two bit-fields in the same storage
    unit are refused as `unsafe_` (never `safe`), for all bit offsets/widths. -/
theorem same_unit_unsynchronized_never_safe
    (unit leftBit leftWidth rightBit rightWidth leftByte leftSize rightByte rightSize : Nat) :
    bitfieldConcurrencyVerdict
        ⟨0, 3, .bits unit leftBit leftWidth leftByte leftSize⟩
        ⟨1, 2, .bits unit rightBit rightWidth rightByte rightSize⟩
        .unsynchronized
      = .unsafe_ := by
  simp [bitfieldConcurrencyVerdict, simultaneous_writes_to_one_unit_are_refused]

/-- Simultaneous writes to two bit-fields in the same storage unit under a
    common mutex certify `safe`. -/
theorem same_unit_synchronized_admitted
    (unit leftBit leftWidth rightBit rightWidth leftByte leftSize rightByte rightSize : Nat) :
    bitfieldConcurrencyVerdict
        ⟨0, 3, .bits unit leftBit leftWidth leftByte leftSize⟩
        ⟨1, 2, .bits unit rightBit rightWidth rightByte rightSize⟩
        .commonLock
      = .safe := by
  rfl

/-- Simultaneous unsynchronized writes to bit-fields in distinct storage units
    with disjoint byte ranges certify `safe`. -/
theorem distinct_units_disjoint_bytes_admitted
    (leftUnit rightUnit leftSize gap rightSize : Nat)
    (different : leftUnit ≠ rightUnit) :
    bitfieldConcurrencyVerdict
        ⟨0, 3, .bits leftUnit 0 1 0 leftSize⟩
        ⟨1, 2, .bits rightUnit 0 1 (leftSize + gap) rightSize⟩
        .unsynchronized
      = .safe := by
  simp [bitfieldConcurrencyVerdict,
    distinct_units_with_disjoint_bytes_are_admitted leftUnit rightUnit leftSize gap rightSize different]

/-- Sequentialized writes to the same bit-field storage unit (first worker
    joined before second worker spawns) certify `safe`. -/
theorem sequentialized_bitfield_writes_admitted
    (unit leftBit leftWidth rightBit rightWidth leftByte leftSize rightByte rightSize : Nat) :
    bitfieldConcurrencyVerdict
        ⟨0, 1, .bits unit leftBit leftWidth leftByte leftSize⟩
        ⟨2, 3, .bits unit rightBit rightWidth rightByte rightSize⟩
        .unsynchronized
      = .safe := by
  simp [bitfieldConcurrencyVerdict, sequentialized_writes_are_not_a_concurrent_question]

/-! ## 3. Spawn-failure & unjoined-sibling lifetime custody boundary -/

/-- Outcome of the two-spawn sequence in a CT10/CT13 task window. -/
inductive SpawnSequenceOutcome where
  | bothSucceeded
  | firstFailed
  | secondFailedAfterFirstSucceeded
  deriving DecidableEq, Repr

/-- How the recovery/exit path handles thread handles. -/
inductive JoinDiscipline where
  /-- Every spawned worker (and no unspawned handle) is joined before cleanup/exit. -/
  | exactSpawnedJoined
  /-- A spawned sibling (e.g. first worker on second-spawn failure) is left unjoined. -/
  | siblingLeftUnjoined
  /-- An unspawned thread handle is passed to `join` on a spawn-failure path. -/
  | joinedUnspawnedHandle
  deriving DecidableEq, Repr

/-- Resource custody state of the task payload at function exit. -/
inductive PayloadCustody where
  | releasedOnce
  | leaked
  | doubleReleased
  | uncontractedSpawn
  deriving DecidableEq, Repr

/-- Fail-closed verdict for a task-failure / lifetime path. -/
def taskFailureVerdict
    (outcome : SpawnSequenceOutcome)
    (joins : JoinDiscipline)
    (custody : PayloadCustody) : Verdict :=
  match custody with
  | .uncontractedSpawn => .unknown
  | .leaked => .unsafe_
  | .doubleReleased => .unsafe_
  | .releasedOnce =>
      match outcome, joins with
      | _, .exactSpawnedJoined => .safe
      | _, .siblingLeftUnjoined => .unsafe_
      | _, .joinedUnspawnedHandle => .unsafe_

/-- Composed CT10 verdict joining the bit-field concurrency check with the
    task-failure / lifetime custody check. -/
def composedCt10Verdict
    (left right : WorkerWrite)
    (sync : Synchronization)
    (outcome : SpawnSequenceOutcome)
    (joins : JoinDiscipline)
    (custody : PayloadCustody) : Verdict :=
  Verdict.join
    (bitfieldConcurrencyVerdict left right sync)
    (taskFailureVerdict outcome joins custody)

/-- Leaving an earlier live sibling unjoined on second-spawn failure is never
    certified `safe`, even when the bit-fields are in distinct units or
    synchronized. -/
theorem second_spawn_failure_unjoined_sibling_never_safe
    (left right : WorkerWrite) (sync : Synchronization) (custody : PayloadCustody) :
    composedCt10Verdict left right sync .secondFailedAfterFirstSucceeded
      .siblingLeftUnjoined custody ≠ .safe := by
  cases custody <;> simp [composedCt10Verdict, taskFailureVerdict,
    branch_join_safe_iff_both_safe]

/-- A spawn-failure branch that leaks the payload is never certified `safe`. -/
theorem spawn_failure_leaked_payload_never_safe
    (left right : WorkerWrite) (sync : Synchronization)
    (outcome : SpawnSequenceOutcome) (joins : JoinDiscipline) :
    composedCt10Verdict left right sync outcome joins .leaked ≠ .safe := by
  simp [composedCt10Verdict, taskFailureVerdict, verdict_join_unsafe_right]

/-- A spawn-failure branch that double-releases the payload is never certified `safe`. -/
theorem spawn_failure_double_release_never_safe
    (left right : WorkerWrite) (sync : Synchronization)
    (outcome : SpawnSequenceOutcome) (joins : JoinDiscipline) :
    composedCt10Verdict left right sync outcome joins .doubleReleased ≠ .safe := by
  simp [composedCt10Verdict, taskFailureVerdict, verdict_join_unsafe_right]

/-- Joining an unspawned handle on a spawn-failure path is never certified `safe`. -/
theorem join_unspawned_handle_never_safe
    (left right : WorkerWrite) (sync : Synchronization)
    (outcome : SpawnSequenceOutcome) (custody : PayloadCustody) :
    composedCt10Verdict left right sync outcome .joinedUnspawnedHandle custody ≠ .safe := by
  cases custody <;> simp [composedCt10Verdict, taskFailureVerdict,
    branch_join_safe_iff_both_safe]

/-- An uncontracted spawn fails closed (`unknown`, never `safe`). -/
theorem uncontracted_spawn_never_safe
    (left right : WorkerWrite) (sync : Synchronization)
    (outcome : SpawnSequenceOutcome) (joins : JoinDiscipline) :
    composedCt10Verdict left right sync outcome joins .uncontractedSpawn ≠ .safe := by
  simp [composedCt10Verdict, taskFailureVerdict, branch_join_safe_iff_both_safe]

/-- Positive control: on second-spawn failure, joining the live first sibling
    and releasing the payload once certifies `safe` when the bit-field pair is
    synchronized or in distinct storage units. -/
theorem second_spawn_failure_clean_recovery_safe
    (left right : WorkerWrite) :
    composedCt10Verdict left right .commonLock .secondFailedAfterFirstSucceeded
      .exactSpawnedJoined .releasedOnce = .safe := by
  rfl

/-- Positive control: distinct storage units with disjoint bytes and clean
    spawn/join + payload release certify `safe`. -/
theorem distinct_units_clean_lifecycle_safe
    (leftUnit rightUnit leftSize gap rightSize : Nat)
    (different : leftUnit ≠ rightUnit) :
    composedCt10Verdict
        ⟨0, 3, .bits leftUnit 0 1 0 leftSize⟩
        ⟨1, 2, .bits rightUnit 0 1 (leftSize + gap) rightSize⟩
        .unsynchronized .bothSucceeded .exactSpawnedJoined .releasedOnce
      = .safe := by
  simp [composedCt10Verdict, taskFailureVerdict,
    distinct_units_disjoint_bytes_admitted leftUnit rightUnit leftSize gap rightSize different,
    Verdict.join, Verdict.rank]

/-! ## 4. Spawn-result branch polarity (`parallel_race.rs` correspondence) -/

/-- Return-value failure convention of a thread-spawn call. -/
inductive SpawnFailurePolarity where
  | nonZeroFails
  | nullFails
  deriving DecidableEq, Repr

/-- Syntactic branch condition tested on a spawn result variable. -/
inductive SpawnCondition where
  | eqZero
  | neZero
  | ltZero
  | eqNegOne
  | logicalNot
  | eqNull
  | neNull
  deriving DecidableEq, Repr

/-- Whether the spawned worker remains live on the `then` arm of `if (cond)`. -/
def workerLiveOnThenArm (polarity : SpawnFailurePolarity) (cond : SpawnCondition) : Bool :=
  match polarity, cond with
  | .nonZeroFails, .neZero => false
  | .nonZeroFails, .ltZero => false
  | .nonZeroFails, .eqNegOne => false
  | .nonZeroFails, .eqNull => false
  | .nonZeroFails, .eqZero => true
  | .nonZeroFails, .logicalNot => true
  | .nonZeroFails, .neNull => true
  | .nullFails, .logicalNot => false
  | .nullFails, .eqNull => false
  | .nullFails, .eqZero => false
  | .nullFails, .ltZero => false
  | .nullFails, .eqNegOne => false
  | .nullFails, .neZero => true
  | .nullFails, .neNull => true

/-- For `pthread_create` (`nonZeroFails`), `if (ret == 0)` and `if (!ret)` are
    spawn-SUCCESS branches: the worker MUST remain live on the `then` arm. -/
theorem pthread_create_zero_branch_keeps_worker_live :
    workerLiveOnThenArm .nonZeroFails .eqZero = true ∧
    workerLiveOnThenArm .nonZeroFails .logicalNot = true := by
  decide

/-- For `pthread_create` (`nonZeroFails`), `if (ret != 0)` and `if (ret < 0)`
    are spawn-FAILURE branches: only the failed worker is cleared on `then`. -/
theorem pthread_create_nonzero_branch_clears_failed_worker :
    workerLiveOnThenArm .nonZeroFails .neZero = false ∧
    workerLiveOnThenArm .nonZeroFails .ltZero = false := by
  decide

/-- For pointer-returning spawners (`nullFails`), `if (!th)` and `if (th == NULL)`
    are spawn-FAILURE branches, while `if (th != NULL)` keeps the worker live. -/
theorem null_fails_spawner_polarity :
    workerLiveOnThenArm .nullFails .logicalNot = false ∧
    workerLiveOnThenArm .nullFails .eqNull = false ∧
    workerLiveOnThenArm .nullFails .neNull = true := by
  decide

end QCore.Ct10TaskFailureLifetime
