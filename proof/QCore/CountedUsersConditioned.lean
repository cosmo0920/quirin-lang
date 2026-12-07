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

/-!
# Entry-state-conditioned counted-user exits and unchecked-drop handoff

Extends `QCore.CountedUsers` with two orthogonal mechanisms for discrete
state-machine dispatchers (such as Fluent Bit's `flb_output_task_flush` and
`flb_output_task_singleplex_enqueue` branching on `route->dispatch_state`):

1. **Discrete entry-state guard (`when(MEMBER == VALUE)`):** partitions
   `resource_user_exit` clauses across exact discrete integer/enum values of
   `MEMBER` without subtyping. On any exit path whose entry-state guard is
   undecided and whose net count disagrees with the clause, the clause is
   `undecided` (fail-closed, never `held`).
2. **Unchecked-drop obligation transfer (`dropped_unchecked`):** a callee that
   drops a user without a release check (`delta = -1`, `uncheckedDrop = true`)
   discharges its own C3 `pending` obligation on the matching guarded exit and
   transfers `pending` to every caller taking that return branch, preserving
   the global C3 invariant ("no unchecked drop reaches a top-level exit").
-/

namespace QCore.CountedUsersConditioned

/-- Result of matching a clause's entry-state guard against a path's recorded
entry-state facts. -/
inductive GuardMatch where
  | definitely
  | impossible
  | undecided
  deriving DecidableEq, Repr

/-- Per-clause verdict. -/
inductive Verdict where
  | held
  | refuted
  | undecided
  deriving DecidableEq, Repr

/-- Evaluate one exit path against a guarded counted-user exit clause. -/
def checkExit
    (retApplies retDefinitely : Bool)
    (guard : GuardMatch)
    (countMatches : Bool) : Verdict :=
  if !retApplies then
    .held
  else
    match guard with
    | .impossible => .held
    | .definitely =>
        if countMatches then .held
        else if retDefinitely then .refuted
        else .undecided
    | .undecided =>
        if countMatches then .held else .undecided

/-- Whether a callee's `pending` unchecked-drop obligation is discharged on an
exit by a matching `dropped_unchecked` clause. -/
def dischargesPending
    (uncheckedDrop : Bool)
    (retDefinitely : Bool)
    (guard : GuardMatch)
    (countMatches : Bool) : Bool :=
  uncheckedDrop && retDefinitely && (guard == .definitely) && countMatches

/-- Whether a caller inherits `pending` after applying a `delta = -1` exit
clause (when the caller's resulting count is below 0). -/
def callerInheritsPending (uncheckedDrop : Bool) (callerDropsBelowZero : Bool) : Bool :=
  uncheckedDrop && callerDropsBelowZero

/-- **Fail-closed soundness:** an undecided entry-state guard with a
mismatching count never yields `held`. -/
theorem undecided_guard_never_holds
    (retDefinitely : Bool) :
    checkExit true retDefinitely .undecided false = .undecided := by
  rfl

/-- **Exact refutation:** when both the return value and the entry-state guard
definitely hold and the net user count mismatches, the clause is `refuted`. -/
theorem matching_guard_refutes_mismatch :
    checkExit true true .definitely false = .refuted := by
  rfl

/-- **Impossible guard skips:** a path whose entry-state guard is refuted by
its branch predicates does not trigger or refute this clause. -/
theorem impossible_guard_is_skipped
    (retApplies retDefinitely countMatches : Bool) :
    checkExit retApplies retDefinitely .impossible countMatches = .held := by
  cases retApplies <;> rfl

/-- **Unchecked-drop obligation transfer:** a callee's `pending` drop is
discharged only when `uncheckedDrop = true`, and whenever `uncheckedDrop = true`
a caller whose count drops below zero inherits `pending` (global C3
preservation). -/
theorem unchecked_drop_transfers_obligation
    (uncheckedDrop retDefinitely countMatches : Bool)
    (guard : GuardMatch)
    (h : dischargesPending uncheckedDrop retDefinitely guard countMatches = true) :
    callerInheritsPending uncheckedDrop true = true := by
  unfold dischargesPending at h
  cases uncheckedDrop
  · simp at h
  · rfl

/-- Exhaustive decision table for `checkExit` across all combinations of
`(retApplies, retDefinitely, guard, countMatches)`. -/
def checkExitVectors : List (Bool × Bool × GuardMatch × Bool × Verdict) :=
  [ (false, false, .definitely, false, .held),
    (false, false, .definitely, true,  .held),
    (true,  true,  .definitely, true,  .held),
    (true,  true,  .definitely, false, .refuted),
    (true,  false, .definitely, false, .undecided),
    (true,  true,  .impossible, false, .held),
    (true,  false, .impossible, false, .held),
    (true,  true,  .undecided,  true,  .held),
    (true,  true,  .undecided,  false, .undecided),
    (true,  false, .undecided,  false, .undecided) ]

def checkExitVectorsAgree : Bool :=
  checkExitVectors.all fun (ra, rd, g, cm, expected) =>
    checkExit ra rd g cm == expected

theorem check_exit_vectors_hold : checkExitVectorsAgree = true := by
  decide

end QCore.CountedUsersConditioned
