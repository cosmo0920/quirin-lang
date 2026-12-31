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

import QCore.IndirectChainAccess

/-!
# Nested aggregate sub-object steps in member chains (card W44-CHAIN-NESTED-AGGREGATE)

The abstract syntactic and flow-obligation model for `.` steps through embedded
`struct` members in `crates/qcore-c-gateway/src/typed_field_access.rs`
(`RecordInfo::record_fields`, `TypedAccessModel::record_field`) and
`crates/qcore-c-gateway/src/indirect_chain_access.rs` (`parse_chain`,
`chain_owner`, `chain_resolves`).

Card `W44-INDIRECT-CHAIN-ACCESS` (`QCore.IndirectChainAccess`) admitted a member
chain only through `->` links declared as `struct POINTEE *`. This card extends
the lexical chain reader to admit `.` selection of an embedded record sub-object
(`a->b.c`, `s.a.b`, `a->b.c->d`, `a->b->c.d`) when the embedded member is a
complete, unambiguous, non-union `struct` (direct or via an agreeing struct
typedef, without `volatile`/`_Atomic` or array modifiers).

## Theorems proved

1. **Same-object `.` step**: a `.` step through a complete, unambiguous,
   non-union embedded `struct` member stays in the same object and adds no new
   pointer dereference obligation (`dot_step_stays_in_same_object`,
   `walkSteps_eq_walk_derefLinks`).
2. **Full preservation of `->` obligations**: any `->` link before or after a
   `.` step retains its exact `QCore.IndirectChainAccess.linkOwner` / `walk`
   obligation (`arrow_before_dot_retains_obligation`,
   `arrow_after_dot_retains_obligation`, `tracked_root_released_before_dot_refuses`,
   `tracked_link_released_before_dot_refuses`,
   `tracked_link_after_dot_needs_bound_place`).
3. **Fail-closed controls**: unions, incomplete structs, ambiguous (multi-def)
   structs, `volatile`/`_Atomic` members, arrays, pointers selected with `.`,
   embedded structs selected with `->`, and chains exceeding the selection bound
   all fail closed (`union_embedded_field_fails_closed`,
   `incomplete_embedded_struct_fails_closed`,
   `ambiguous_embedded_struct_fails_closed`,
   `volatile_embedded_field_fails_closed`,
   `array_embedded_field_fails_closed`,
   `pointer_with_dot_fails_closed`,
   `embedded_struct_with_arrow_fails_closed`,
   `incomplete_final_record_fails_closed`,
   `union_final_record_fails_closed`,
   `ambiguous_final_record_fails_closed`,
   `beyond_depth_limit_fails_closed`,
   `single_selection_is_not_nested_chain`).
-/

namespace QCore.ChainNestedAggregate

open QCore.IndirectChainAccess (State Obligation Owner rootOwner linkOwner walk resolves)

/-! ## Syntax: mixed `->` and `.` member chains -/

/-- Record-definition metadata, matching `RecordInfo` in `typed_field_access.rs`. -/
structure RecordMeta where
  isUnion : Bool
  complete : Bool
  definitions : Nat
  deriving DecidableEq, Repr

/-- Whether a record has a single complete non-union `struct` definition
(`TypedAccessModel::record_definition_is_complete`). -/
def recordComplete (r : RecordMeta) : Bool :=
  r.complete && !r.isUnion && (r.definitions == 1)

/-- The operator used to continue from an intermediate member. -/
inductive StepOp where
  | arrow   -- `->` (pointer dereference)
  | dot     -- `.`  (same-object embedded struct selection)
  deriving DecidableEq, Repr

/-- Classification of an intermediate member in the carrier record. -/
inductive MemberClass where
  | structPointer    -- `struct POINTEE *` (in `record_pointer_fields`)
  | embeddedStruct   -- complete, unambiguous, non-union `struct T` (in `record_fields`)
  | unionMember      -- `union U` or union typedef (absent from `record_fields`)
  | incompleteStruct -- embedded `struct` whose target record is incomplete
  | ambiguousStruct  -- embedded `struct` whose target record has `definitions ≠ 1`
  | qualifiedMember  -- `volatile` or `_Atomic` member
  | arrayMember      -- array member `struct T m[N]`
  | otherPointer     -- `void *`, scalar pointer, or unresolved typedef pointer
  | scalar           -- non-pointer arithmetic/enum member
  deriving DecidableEq, Repr

/-- One intermediate step in a parsed chain. -/
structure Step where
  carrier : RecordMeta
  op : StepOp
  memberClass : MemberClass
  deriving DecidableEq, Repr

/-- Whether one intermediate step is admitted by `parse_chain`. -/
def stepOk (st : Step) : Bool :=
  recordComplete st.carrier &&
    match st.op with
    | .arrow => st.memberClass == .structPointer
    | .dot   => st.memberClass == .embeddedStruct

/-- A syntactic member chain with mixed `->` and `.` intermediate steps. -/
structure NestedChain where
  declarationsRead : Bool
  baseMatches : Bool
  continuesAfterLast : Bool
  steps : List Step
  finalRecord : RecordMeta
  finalScalar : Bool
  deriving DecidableEq, Repr

/-- Total number of member selections (intermediate steps plus final member). -/
def totalSelections (c : NestedChain) : Nat :=
  c.steps.length + 1

/-- Whether `parse_chain` admits `c` as a scalar member chain. -/
def admitsNestedChain (c : NestedChain) : Bool :=
  c.declarationsRead && c.baseMatches && !c.continuesAfterLast &&
    decide (2 ≤ totalSelections c) &&
    decide (totalSelections c ≤ ChainedAccess.limit) &&
    c.steps.all stepOk &&
    recordComplete c.finalRecord &&
    c.finalScalar

/-! ## Fail-closed syntactic theorems -/

private theorem all_false_of_mem {α : Type} {p : α → Bool} {xs : List α} {x : α}
    (hmem : x ∈ xs) (hfalse : p x = false) : xs.all p = false := by
  induction xs with
  | nil => cases hmem
  | cons hd tl ih =>
    simp only [List.all_cons]
    cases hmem with
    | head => simp [hfalse]
    | tail _ htl => simp [ih htl]

theorem bad_step_fails_closed (c : NestedChain) (st : Step)
    (hmem : st ∈ c.steps) (hbad : stepOk st = false) :
    admitsNestedChain c = false := by
  simp [admitsNestedChain, all_false_of_mem hmem hbad]

theorem union_embedded_field_fails_closed (c : NestedChain) (st : Step)
    (hmem : st ∈ c.steps) (hop : st.op = .dot) (hcls : st.memberClass = .unionMember) :
    admitsNestedChain c = false := by
  apply bad_step_fails_closed c st hmem
  simp [stepOk, hop, hcls]

theorem incomplete_embedded_struct_fails_closed (c : NestedChain) (st : Step)
    (hmem : st ∈ c.steps) (hop : st.op = .dot) (hcls : st.memberClass = .incompleteStruct) :
    admitsNestedChain c = false := by
  apply bad_step_fails_closed c st hmem
  simp [stepOk, hop, hcls]

theorem ambiguous_embedded_struct_fails_closed (c : NestedChain) (st : Step)
    (hmem : st ∈ c.steps) (hop : st.op = .dot) (hcls : st.memberClass = .ambiguousStruct) :
    admitsNestedChain c = false := by
  apply bad_step_fails_closed c st hmem
  simp [stepOk, hop, hcls]

theorem volatile_embedded_field_fails_closed (c : NestedChain) (st : Step)
    (hmem : st ∈ c.steps) (hop : st.op = .dot) (hcls : st.memberClass = .qualifiedMember) :
    admitsNestedChain c = false := by
  apply bad_step_fails_closed c st hmem
  simp [stepOk, hop, hcls]

theorem array_embedded_field_fails_closed (c : NestedChain) (st : Step)
    (hmem : st ∈ c.steps) (hop : st.op = .dot) (hcls : st.memberClass = .arrayMember) :
    admitsNestedChain c = false := by
  apply bad_step_fails_closed c st hmem
  simp [stepOk, hop, hcls]

theorem pointer_with_dot_fails_closed (c : NestedChain) (st : Step)
    (hmem : st ∈ c.steps) (hop : st.op = .dot) (hcls : st.memberClass = .structPointer) :
    admitsNestedChain c = false := by
  apply bad_step_fails_closed c st hmem
  simp [stepOk, hop, hcls]

theorem embedded_struct_with_arrow_fails_closed (c : NestedChain) (st : Step)
    (hmem : st ∈ c.steps) (hop : st.op = .arrow) (hcls : st.memberClass = .embeddedStruct) :
    admitsNestedChain c = false := by
  apply bad_step_fails_closed c st hmem
  simp [stepOk, hop, hcls]

theorem incomplete_final_record_fails_closed (c : NestedChain)
    (hinc : c.finalRecord.complete = false) :
    admitsNestedChain c = false := by
  simp [admitsNestedChain, recordComplete, hinc]

theorem union_final_record_fails_closed (c : NestedChain)
    (hu : c.finalRecord.isUnion = true) :
    admitsNestedChain c = false := by
  simp [admitsNestedChain, recordComplete, hu]

theorem ambiguous_final_record_fails_closed (c : NestedChain)
    (hamb : c.finalRecord.definitions ≠ 1) :
    admitsNestedChain c = false := by
  have hbeq : (c.finalRecord.definitions == 1) = false := beq_false_of_ne hamb
  simp [admitsNestedChain, recordComplete, hbeq]

theorem beyond_depth_limit_fails_closed (c : NestedChain)
    (hlong : totalSelections c > ChainedAccess.limit) :
    admitsNestedChain c = false := by
  have hnot : ¬ totalSelections c ≤ ChainedAccess.limit := Nat.not_le.mpr hlong
  simp [admitsNestedChain, hnot]

theorem single_selection_is_not_nested_chain (c : NestedChain)
    (hempty : c.steps = []) :
    admitsNestedChain c = false := by
  simp [admitsNestedChain, totalSelections, hempty]

/-! ## Flow obligation: `.` is a same-object step; `->` retains its full obligation -/

/-- One step in the flow walk: either a pointer dereference (`->`) carrying a
link field identifier, or a same-object embedded-struct selection (`.`). -/
inductive FlowStep where
  | deref (field : Nat)
  | sameObject
  deriving DecidableEq, Repr

/-- Erase `.` (same-object) steps to obtain the exact `links` list checked by
`QCore.IndirectChainAccess.walk`. -/
def derefLinks : List FlowStep → List Nat
  | [] => []
  | .sameObject :: rest => derefLinks rest
  | .deref field :: rest => field :: derefLinks rest

/-- Flow walk over mixed `->` and `.` steps. A `.` step stays in the same
object without consuming a dereference depth or adding any new obligation;
every `->` step delegates to `QCore.IndirectChainAccess.linkOwner`. -/
def walkSteps (s : State) (c : Obligation) : Nat → List FlowStep → Owner → Option Owner
  | _, [], owner => some owner
  | depth, .sameObject :: rest, owner => walkSteps s c depth rest owner
  | depth, .deref field :: rest, owner =>
      match linkOwner s c depth field owner with
      | some next => walkSteps s c (depth + 1) rest next
      | none => none

/-- Full resolution check for a mixed `->` / `.` chain. -/
def resolvesSteps (s : State) (c : Obligation) (steps : List FlowStep) : Bool :=
  match rootOwner s c with
  | some owner => (walkSteps s c 0 steps owner).isSome
  | none => false

/-- A `.` step stays in the exact same object and adds no new dereference
obligation. -/
theorem dot_step_stays_in_same_object (s : State) (c : Obligation)
    (depth : Nat) (owner : Owner) :
    walkSteps s c depth [.sameObject] owner = some owner := rfl

/-- Core equivalence: walking mixed `->` and `.` steps produces the exact same
owner as `QCore.IndirectChainAccess.walk` on the `->` links alone. -/
theorem walkSteps_eq_walk_derefLinks (s : State) (c : Obligation) :
    ∀ (depth : Nat) (steps : List FlowStep) (owner : Owner),
      walkSteps s c depth steps owner = walk s c depth (derefLinks steps) owner := by
  intro depth steps
  induction steps generalizing depth with
  | nil => intro owner; rfl
  | cons step rest ih =>
    intro owner
    cases step with
    | sameObject =>
      simp only [walkSteps, derefLinks]
      exact ih depth owner
    | deref field =>
      simp only [walkSteps, derefLinks, walk]
      cases linkOwner s c depth field owner with
      | none => rfl
      | some next => exact ih (depth + 1) next

private theorem linkOwner_links_irrel (s : State) (c : Obligation) (ls : List Nat)
    (depth field : Nat) (owner : Owner) :
    linkOwner s { c with links := ls } depth field owner = linkOwner s c depth field owner := by
  cases owner <;> rfl

private theorem walk_links_irrel (s : State) (c : Obligation) (ls : List Nat) :
    ∀ (depth : Nat) (fields : List Nat) (owner : Owner),
      walk s { c with links := ls } depth fields owner = walk s c depth fields owner := by
  intro depth fields
  induction fields generalizing depth with
  | nil => intro owner; rfl
  | cons field rest ih =>
    intro owner
    simp only [walk, linkOwner_links_irrel]
    cases linkOwner s c depth field owner with
    | none => rfl
    | some next => exact ih (depth + 1) next

/-- Therefore, `resolvesSteps` agrees exactly with `IndirectChainAccess.resolves`
on `{ c with links := derefLinks steps }`. -/
theorem resolvesSteps_eq_resolves (s : State) (c : Obligation) (steps : List FlowStep) :
    resolvesSteps s c steps = resolves s { c with links := derefLinks steps } := by
  have hroot : rootOwner s { c with links := derefLinks steps } = rootOwner s c := rfl
  simp only [resolvesSteps, resolves, hroot, walkSteps_eq_walk_derefLinks, walk_links_irrel]
  rfl

/-- A `->` link before a `.` step (`a->b->c.d`) retains its exact `linkOwner`
obligation. -/
theorem arrow_before_dot_retains_obligation (s : State) (c : Obligation)
    (field : Nat) (owner : Owner) :
    walkSteps s c 0 [.deref field, .sameObject] owner = linkOwner s c 0 field owner := by
  simp only [walkSteps]
  cases linkOwner s c 0 field owner <;> rfl

/-- A `->` link after a `.` step (`a->b.c->d`) retains its exact `linkOwner`
obligation at depth 0. -/
theorem arrow_after_dot_retains_obligation (s : State) (c : Obligation)
    (field : Nat) (owner : Owner) :
    walkSteps s c 0 [.sameObject, .deref field] owner = linkOwner s c 0 field owner := by
  simp only [walkSteps]
  cases linkOwner s c 0 field owner <;> rfl

/-- A released (or unbound/nullable) root still refuses through `a->b.c`. -/
theorem tracked_root_refusal_preserved_across_dot (s : State) (c : Obligation)
    (steps : List FlowStep) (hroot : rootOwner s c = none) :
    resolvesSteps s c steps = false := by
  simp [resolvesSteps, hroot]

/-- A `->` link after `.` on a tracked owner still requires a bound place. -/
theorem tracked_link_after_dot_needs_bound_place (s : State) (c : Obligation)
    (field site : Nat) (hp : s.base.binding c.firstPlace = none) :
    walkSteps s c 0 [.sameObject, .deref field] (.tracked site) = none := by
  rw [arrow_after_dot_retains_obligation]
  exact IndirectChainAccess.a_tracked_owner_needs_a_bound_place s c field site hp

/-- A `->` link before `.` on a tracked owner still refuses a released child. -/
theorem tracked_link_before_dot_refuses_released_child (s : State) (c : Obligation)
    (field site child : Nat) (hd : c.dereferencedRoot = true)
    (hp : s.base.binding c.firstPlace = some ⟨[child], false, false, .identity⟩)
    (hdead : IndirectChainAccess.exactlyLive s.base child = false) :
    walkSteps s c 0 [.deref field, .sameObject] (.tracked site) = none := by
  rw [arrow_before_dot_retains_obligation]
  exact IndirectChainAccess.a_released_child_refuses s c field site child hd hp hdead

/-! ## Non-vacuity examples -/

private def completeStruct : RecordMeta := ⟨false, true, 1⟩

theorem admits_arrow_dot_chain :
    admitsNestedChain
      { declarationsRead := true
        baseMatches := true
        continuesAfterLast := false
        steps := [⟨completeStruct, .dot, .embeddedStruct⟩]
        finalRecord := completeStruct
        finalScalar := true } = true := by decide

theorem admits_arrow_dot_arrow_chain :
    admitsNestedChain
      { declarationsRead := true
        baseMatches := true
        continuesAfterLast := false
        steps :=
          [ ⟨completeStruct, .dot, .embeddedStruct⟩
          , ⟨completeStruct, .arrow, .structPointer⟩ ]
        finalRecord := completeStruct
        finalScalar := true } = true := by decide

theorem tracked_live_root_dot_resolves :
    resolvesSteps IndirectChainAccess.example_state
      ⟨1, true, false, 99, []⟩ [.sameObject] = true := by decide

theorem tracked_live_child_then_dot_resolves :
    resolvesSteps IndirectChainAccess.example_state
      ⟨1, true, false, 2, [4]⟩ [.deref 4, .sameObject] = true := by decide

theorem tracked_released_child_then_dot_refuses :
    resolvesSteps IndirectChainAccess.example_state
      ⟨1, true, false, 3, [5]⟩ [.deref 5, .sameObject] = false := by decide

end QCore.ChainNestedAggregate
