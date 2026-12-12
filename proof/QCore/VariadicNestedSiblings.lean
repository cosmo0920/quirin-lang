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

import QCore.VariadicNested

/-!
# B04 nested sibling-set admission companion (gateway rule 5f)

Extends `QCore.VariadicNested` (without modifying that pinned file's digest)
with all-or-nothing sibling-set admission (`admitSiblingSet`) and a flat
wrapper `admitsNestedFlat` bound to `variadic_nested::admitted_nested_calls`
via `decision-vectors/1`.
-/

namespace QCore.VariadicNestedSiblings

open QCore.VariadicNested

abbrev ParamMode := QCore.VariadicNested.ParamMode
abbrev ResultMode := QCore.VariadicNested.ResultMode
abbrev Slot := QCore.VariadicNested.Slot

/-- Individual admission outcome of one nested sibling call (rule 5f). -/
inductive SiblingCheck where
  | admitted
  | refused
  deriving DecidableEq, Repr

/-- B04 admits the complete sibling set together: if any sibling fails its
    individual check, the entire sibling set is refused. -/
def admitSiblingSet (siblings : List SiblingCheck) : Bool :=
  siblings.all (fun s => s == .admitted)

theorem a_refused_sibling_refuses_the_whole_set (siblings : List SiblingCheck)
    (h : SiblingCheck.refused ∈ siblings) : admitSiblingSet siblings = false := by
  simp only [admitSiblingSet, List.all_eq_false]
  exact ⟨.refused, h, by decide⟩

theorem every_member_of_an_admitted_sibling_set_is_admitted (siblings : List SiblingCheck)
    (h : admitSiblingSet siblings = true) (s : SiblingCheck) (hs : s ∈ siblings) :
    s = .admitted := by
  simp only [admitSiblingSet, List.all_eq_true, beq_iff_eq] at h
  exact h s hs

/-- Flat-argument wrapper over `QCore.VariadicNested.admitsNested` for
    `decision-vectors/1` binding. -/
def admitsNestedFlat
    (declarationsRead oneLevel wholeArgument innerArgumentsCallFree
      calleeContracted outerContracted : Bool)
    (innerModes : List ParamMode) (innerResult : ResultMode)
    (slot : Slot) (outerDeclaredTail innerArityExact innerActualsDenotable : Bool) : Bool :=
  admitsNested
    { declarationsRead
    , oneLevel
    , wholeArgument
    , innerArgumentsCallFree
    , calleeContracted
    , outerContracted
    , contract := { modes := innerModes, result := innerResult, declaredTail := false }
    , slot
    , outerDeclaredTail
    , innerArityExact
    , innerActualsDenotable
    }

end QCore.VariadicNestedSiblings
