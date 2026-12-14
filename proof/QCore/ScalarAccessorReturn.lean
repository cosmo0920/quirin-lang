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

import QCore.ScalarAccessorCondition

/-!
FQ-18 (follow-up AG3-ERRNO-RETURN): an external zero-argument scalar
accessor's dereference as a whole scalar `return` value, `return errno;`
after glibc's preprocessing (`return (*__errno_location ());`).

The admission is W48-BOTTOM-UP-BATCH3's condition admission
(`QCore.ScalarAccessorCondition.eligible`) at a second position, plus the
enclosing function's scalar result. The ordinary checked call is retained
before an exit that escapes nothing. The returned scalar is never read: no
value, pointer identity, nullness or summary fact follows from it.
Source/type extraction, contract truth and Rust correspondence remain
premises (trust boundary 28), not proved here.
-/
namespace QCore.ScalarAccessorReturn

def eligible (scalarResult external scalar empty none identity : Bool) : Bool :=
  scalarResult && QCore.ScalarAccessorCondition.eligible external scalar empty none identity

def vectors : List Bool := [false, false, false, false, false, false, false, false, false, false, false, false, false, false, false, false, false, false, false, false, false, false, false, false, false, false, false, false, false, false, false, false, false, false, false, false, false, false, false, false, false, false, false, false, false, false, false, false, false, false, false, false, false, false, false, false, false, false, false, false, false, false, false, true]

def evaluatedVectors : List Bool :=
  [false, true].flatMap fun r => [false, true].flatMap fun a =>
  [false, true].flatMap fun b => [false, true].flatMap fun c =>
  [false, true].flatMap fun d => [false, true].map fun e => eligible r a b c d e

theorem vectors_match : evaluatedVectors = vectors := by decide

theorem admission_needs_every_fact (r a b c d e : Bool)
    (h : eligible r a b c d e = true) :
    r = true ∧ a = true ∧ b = true ∧ c = true ∧ d = true ∧ e = true := by
  simpa [eligible, QCore.ScalarAccessorCondition.eligible, Bool.and_eq_true, and_assoc]
    using h

/-- The return admission is exactly the condition admission in a
    scalar-result function: it widens no fact the condition route checks. -/
theorem admission_is_the_condition_admission (a b c d e : Bool) :
    eligible true a b c d e = QCore.ScalarAccessorCondition.eligible a b c d e := by
  simp [eligible]

theorem a_pointer_result_function_refuses (a b c d e : Bool) :
    eligible false a b c d e = false := by simp [eligible]

theorem an_unread_pointee_refuses (r a c d e : Bool) :
    eligible r a false c d e = false := by
  simp [eligible, QCore.ScalarAccessorCondition.eligible]

theorem a_custody_result_refuses (r a b c e : Bool) :
    eligible r a b c false e = false := by
  simp [eligible, QCore.ScalarAccessorCondition.eligible]

theorem a_local_body_refuses (r b c d e : Bool) :
    eligible r false b c d e = false := by
  simp [eligible, QCore.ScalarAccessorCondition.eligible]

/-- The exit after the retained call. `value` is the dereferenced scalar,
    which the exit never reads. -/
def returned {σ ε : Type} (_value : Int) :
    QCore.ScalarAccessorCondition.Outcome σ ε → Except (σ × List ε) σ
  | .refused state errors => .error (state, errors)
  | .checked state => .ok state

/-- A refused ordinary call keeps its complete state and diagnostics: the
    return route manufactures no success. -/
theorem call_errors_and_state_survive {σ ε : Type} (value : Int) (state : σ)
    (errors : List ε) :
    returned value (QCore.ScalarAccessorCondition.Outcome.refused state errors)
      = .error (state, errors) := by rfl

/-- The exit keeps the complete post-call state. -/
theorem the_exit_keeps_the_complete_post_call_state {σ ε : Type} (value : Int)
    (state : σ) :
    returned value (QCore.ScalarAccessorCondition.Outcome.checked state : QCore.ScalarAccessorCondition.Outcome σ ε)
      = .ok state := by rfl

/-- No fact depends on the returned scalar: every value gives the same exit. -/
theorem the_value_decides_nothing {σ ε : Type} (v w : Int)
    (o : QCore.ScalarAccessorCondition.Outcome σ ε) :
    returned v o = returned w o := by
  cases o <;> rfl

end QCore.ScalarAccessorReturn
