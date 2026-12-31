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
# Array subscripts in lexical member chains (card W44-CHAIN-SUBSCRIPT)

The abstract syntactic and flow-obligation model for `[index]` subscripts in
`crates/qcore-c-gateway/src/typed_field_access.rs` (`record_array_fields`,
`record_pointer_array_fields`, `scalar_array_fields`, `record_array_element`)
and `crates/qcore-c-gateway/src/indirect_chain_access.rs` (`parse_root`,
`parse_chain`, `chain_owner`, `chain_resolves`).

Card `W44-INDIRECT-CHAIN-ACCESS` (`QCore.IndirectChainAccess`) refused any
member path carrying a subscript (`a[i].f`, `a->b[i]`, `a->b[i].c`,
`a->b[i]->c`). This card admits a pure scalar-only subscript `[index]` over:

- a root record pointer `struct T *a` or formal array `struct T a[N]`
  (pointer dereference, same obligation as `->`);
- a root automatic local array `struct T a[N]` (same-object step, like `.`);
- an embedded fixed-size struct array member `struct T b[N]` or scalar array
  member `int b[N]` (same-object step, like `.`);
- a record pointer member `struct T *b` indexed via `b[i].c` (pointer
  dereference step, carrying the exact `->` link obligation);
- an embedded record-pointer array member `struct T *b[N]` indexed via
  `b[i]->c` (pointer dereference step carrying a link obligation).

Bounds are deliberately unchecked (no bounds claim). Non-scalar, mutating,
call, or nested-subscript indices, unions, incomplete/ambiguous structs,
`volatile`/`_Atomic` qualifiers, flexible/multi-dimensional arrays, and
released/unlinked bases all fail closed.

## Theorems proved

1. **Same-object vs. dereference obligations**:
   - a subscript on an embedded struct array stays in the same object and adds
     no new pointer dereference obligation (`embedded_array_subscript_same_object`,
     `walkSubscriptSteps_eq_walk_derefLinks`);
   - a subscript on a struct pointer carries the pointer's exact dereference
     obligation (`pointer_subscript_carries_deref_obligation`,
     `resolvesSubscriptSteps_eq_resolves`).
2. **Released and unlinked bases refuse/accuse identically to `->`**:
   - a released, nullable, or unbound root before a subscript refuses
     (`released_or_invalid_root_before_subscript_refuses`,
     `released_root_accused_identically_to_arrow`);
   - an unlinked or released pointer member before a subscript refuses
     (`unlinked_pointer_member_before_subscript_refuses`,
     `released_child_before_subscript_refuses`).
3. **Fail-closed syntactic controls**:
   - non-scalar, mutating (`++`/`--`/`=`), call, or nested-subscript indices
     fail closed (`non_scalar_index_fails_closed`,
     `mutating_index_fails_closed`, `call_index_fails_closed`,
     `nested_subscript_index_fails_closed`);
   - unions, incomplete structs, ambiguous structs, `volatile`/`_Atomic`
     qualifiers, flexible/multi-dimensional arrays, and chains beyond the
     selection bound all fail closed (`union_array_fails_closed`,
     `incomplete_struct_fails_closed`, `ambiguous_struct_fails_closed`,
     `volatile_array_fails_closed`, `flexible_or_multidim_array_fails_closed`,
     `beyond_selection_limit_fails_closed`).
-/

namespace QCore.ChainSubscript

open QCore.IndirectChainAccess (State Obligation Owner rootOwner linkOwner walk resolves)
open QCore.IndirectScalarAccess (accuses)

/-! ## Syntax: subscripts with pure scalar indices -/

/-- Record-definition metadata, matching `RecordInfo` in `typed_field_access.rs`. -/
structure RecordMeta where
  isUnion : Bool
  complete : Bool
  definitions : Nat
  deriving DecidableEq, Repr

/-- Whether a record has a single complete non-union `struct` definition. -/
def recordComplete (r : RecordMeta) : Bool :=
  r.complete && !r.isUnion && (r.definitions == 1)

/-- Classification of an index expression inside `[ ... ]`. -/
inductive IndexKind where
  | pureScalar       -- integer literal, enum constant, declared scalar, pure arithmetic
  | nonScalar        -- pointer, struct, undeclared identifier
  | mutating         -- `i++`, `--i`, `i = 0`, compound assignment
  | call             -- `f()`, side-effecting call
  | nestedSubscript  -- `b[j]`, `*p`, `p->x` (memory access inside index)
  deriving DecidableEq, Repr

/-- Only `IndexKind.pureScalar` is admitted as a subscript index. -/
def indexOk : IndexKind → Bool
  | .pureScalar => true
  | _ => false

/-- Classification of the target of a subscript step. -/
inductive SubscriptTarget where
  | embeddedStructArray   -- fixed-size unqualified `struct T b[N]` / local `struct T a[N]`
  | embeddedScalarArray   -- fixed-size unqualified `int b[N]` (terminal)
  | structPointer         -- `struct T *a` / formal `struct T a[N]` / `struct T *b`
  | structPointerArray    -- fixed-size unqualified `struct T *b[N]` followed by `->`
  | unionArray            -- `union U b[N]` or `union U *b`
  | incompleteTarget      -- target record is incomplete
  | ambiguousTarget       -- target record has `definitions ≠ 1`
  | volatileTarget        -- `volatile` or `_Atomic` array/pointer
  | flexibleOrMultiDim    -- flexible array `b[]` or multi-dimensional `b[2][3]`
  | otherPointer          -- `void *`, `int *`, unresolved typedef
  deriving DecidableEq, Repr

/-- Whether a subscript target is syntactically admissible. -/
def targetOk : SubscriptTarget → Bool
  | .embeddedStructArray => true
  | .embeddedScalarArray => true
  | .structPointer => true
  | .structPointerArray => true
  | _ => false

/-- One subscript step in a lexical chain. -/
structure SubscriptStep where
  carrier : RecordMeta
  target : SubscriptTarget
  index : IndexKind
  deriving DecidableEq, Repr

/-- Whether one subscript step is admitted by `parse_root` / `parse_chain`. -/
def subscriptStepOk (st : SubscriptStep) : Bool :=
  recordComplete st.carrier && targetOk st.target && indexOk st.index

/-- A syntactic chain carrying one or more subscript steps. -/
structure SubscriptChain where
  declarationsRead : Bool
  baseMatches : Bool
  continuesAfterLast : Bool
  selections : Nat
  steps : List SubscriptStep
  finalRecord : RecordMeta
  finalScalar : Bool
  deriving DecidableEq, Repr

/-- Whether `parse_chain` admits `c` as a scalar subscript chain. -/
def admitsSubscriptChain (c : SubscriptChain) : Bool :=
  c.declarationsRead && c.baseMatches && !c.continuesAfterLast &&
    decide (2 ≤ c.selections) &&
    decide (c.selections ≤ ChainedAccess.limit) &&
    c.steps.all subscriptStepOk &&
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

theorem bad_subscript_step_fails_closed (c : SubscriptChain) (st : SubscriptStep)
    (hmem : st ∈ c.steps) (hbad : subscriptStepOk st = false) :
    admitsSubscriptChain c = false := by
  simp [admitsSubscriptChain, all_false_of_mem hmem hbad]

theorem non_scalar_index_fails_closed (c : SubscriptChain) (st : SubscriptStep)
    (hmem : st ∈ c.steps) (hidx : st.index = .nonScalar) :
    admitsSubscriptChain c = false := by
  apply bad_subscript_step_fails_closed c st hmem
  simp [subscriptStepOk, indexOk, hidx]

theorem mutating_index_fails_closed (c : SubscriptChain) (st : SubscriptStep)
    (hmem : st ∈ c.steps) (hidx : st.index = .mutating) :
    admitsSubscriptChain c = false := by
  apply bad_subscript_step_fails_closed c st hmem
  simp [subscriptStepOk, indexOk, hidx]

theorem call_index_fails_closed (c : SubscriptChain) (st : SubscriptStep)
    (hmem : st ∈ c.steps) (hidx : st.index = .call) :
    admitsSubscriptChain c = false := by
  apply bad_subscript_step_fails_closed c st hmem
  simp [subscriptStepOk, indexOk, hidx]

theorem nested_subscript_index_fails_closed (c : SubscriptChain) (st : SubscriptStep)
    (hmem : st ∈ c.steps) (hidx : st.index = .nestedSubscript) :
    admitsSubscriptChain c = false := by
  apply bad_subscript_step_fails_closed c st hmem
  simp [subscriptStepOk, indexOk, hidx]

theorem union_array_fails_closed (c : SubscriptChain) (st : SubscriptStep)
    (hmem : st ∈ c.steps) (ht : st.target = .unionArray) :
    admitsSubscriptChain c = false := by
  apply bad_subscript_step_fails_closed c st hmem
  simp [subscriptStepOk, targetOk, ht]

theorem incomplete_struct_fails_closed (c : SubscriptChain) (st : SubscriptStep)
    (hmem : st ∈ c.steps) (ht : st.target = .incompleteTarget) :
    admitsSubscriptChain c = false := by
  apply bad_subscript_step_fails_closed c st hmem
  simp [subscriptStepOk, targetOk, ht]

theorem ambiguous_struct_fails_closed (c : SubscriptChain) (st : SubscriptStep)
    (hmem : st ∈ c.steps) (ht : st.target = .ambiguousTarget) :
    admitsSubscriptChain c = false := by
  apply bad_subscript_step_fails_closed c st hmem
  simp [subscriptStepOk, targetOk, ht]

theorem volatile_array_fails_closed (c : SubscriptChain) (st : SubscriptStep)
    (hmem : st ∈ c.steps) (ht : st.target = .volatileTarget) :
    admitsSubscriptChain c = false := by
  apply bad_subscript_step_fails_closed c st hmem
  simp [subscriptStepOk, targetOk, ht]

theorem flexible_or_multidim_array_fails_closed (c : SubscriptChain) (st : SubscriptStep)
    (hmem : st ∈ c.steps) (ht : st.target = .flexibleOrMultiDim) :
    admitsSubscriptChain c = false := by
  apply bad_subscript_step_fails_closed c st hmem
  simp [subscriptStepOk, targetOk, ht]

theorem incomplete_final_record_fails_closed (c : SubscriptChain)
    (hinc : c.finalRecord.complete = false) :
    admitsSubscriptChain c = false := by
  simp [admitsSubscriptChain, recordComplete, hinc]

theorem union_final_record_fails_closed (c : SubscriptChain)
    (hu : c.finalRecord.isUnion = true) :
    admitsSubscriptChain c = false := by
  simp [admitsSubscriptChain, recordComplete, hu]

theorem beyond_selection_limit_fails_closed (c : SubscriptChain)
    (hlong : c.selections > ChainedAccess.limit) :
    admitsSubscriptChain c = false := by
  have hnot : ¬ c.selections ≤ ChainedAccess.limit := Nat.not_le.mpr hlong
  simp [admitsSubscriptChain, hnot]

/-! ## Flow obligation: embedded array subscript = same-object; pointer subscript = deref -/

/-- One step in the flow walk for a subscript chain:
- `embeddedSubscript`: `[i]` on an embedded struct/scalar array (`struct T b[N]`, `int b[N]`),
  staying in the same object without dereferencing a pointer;
- `pointerSubscript field`: `[i]` on a pointer member (`struct T *b`) or `b[i]->` on a
  record-pointer array (`struct T *b[N]`), carrying the exact `->` link obligation;
- `arrow field`: ordinary `->` pointer dereference. -/
inductive SubscriptFlowStep where
  | embeddedSubscript
  | pointerSubscript (field : Nat)
  | arrow (field : Nat)
  deriving DecidableEq, Repr

/-- Erase same-object embedded subscripts to obtain the exact dereferenced link list
checked by `QCore.IndirectChainAccess.walk`. -/
def derefLinks : List SubscriptFlowStep → List Nat
  | [] => []
  | .embeddedSubscript :: rest => derefLinks rest
  | .pointerSubscript field :: rest => field :: derefLinks rest
  | .arrow field :: rest => field :: derefLinks rest

/-- Flow walk over mixed embedded-array subscripts, pointer subscripts, and `->` links. -/
def walkSubscriptSteps (s : State) (c : Obligation) :
    Nat → List SubscriptFlowStep → Owner → Option Owner
  | _, [], owner => some owner
  | depth, .embeddedSubscript :: rest, owner => walkSubscriptSteps s c depth rest owner
  | depth, .pointerSubscript field :: rest, owner =>
      match linkOwner s c depth field owner with
      | some next => walkSubscriptSteps s c (depth + 1) rest next
      | none => none
  | depth, .arrow field :: rest, owner =>
      match linkOwner s c depth field owner with
      | some next => walkSubscriptSteps s c (depth + 1) rest next
      | none => none

/-- Full resolution check for a subscript chain. -/
def resolvesSubscriptSteps (s : State) (c : Obligation)
    (steps : List SubscriptFlowStep) : Bool :=
  match rootOwner s c with
  | some owner => (walkSubscriptSteps s c 0 steps owner).isSome
  | none => false

/-- A subscript on an embedded struct array stays in the exact same object and
adds no new pointer dereference obligation. -/
theorem embedded_array_subscript_same_object (s : State) (c : Obligation)
    (depth : Nat) (owner : Owner) :
    walkSubscriptSteps s c depth [.embeddedSubscript] owner = some owner := rfl

/-- A subscript on a struct pointer carries the exact same `linkOwner` dereference
obligation as `->`. -/
theorem pointer_subscript_carries_deref_obligation (s : State) (c : Obligation)
    (depth field : Nat) (owner : Owner) :
    walkSubscriptSteps s c depth [.pointerSubscript field] owner =
      walkSubscriptSteps s c depth [.arrow field] owner := rfl

/-- Core equivalence: walking mixed subscript steps produces the exact same owner
as `QCore.IndirectChainAccess.walk` on the dereferenced links alone. -/
theorem walkSubscriptSteps_eq_walk_derefLinks (s : State) (c : Obligation) :
    ∀ (depth : Nat) (steps : List SubscriptFlowStep) (owner : Owner),
      walkSubscriptSteps s c depth steps owner = walk s c depth (derefLinks steps) owner := by
  intro depth steps
  induction steps generalizing depth with
  | nil => intro owner; rfl
  | cons step rest ih =>
    intro owner
    cases step with
    | embeddedSubscript =>
      simp only [walkSubscriptSteps, derefLinks]
      exact ih depth owner
    | pointerSubscript field =>
      simp only [walkSubscriptSteps, derefLinks, walk]
      cases linkOwner s c depth field owner with
      | none => rfl
      | some next => exact ih (depth + 1) next
    | arrow field =>
      simp only [walkSubscriptSteps, derefLinks, walk]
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

/-- Therefore, `resolvesSubscriptSteps` agrees identically with
`IndirectChainAccess.resolves` on `{ c with links := derefLinks steps }`. -/
theorem resolvesSubscriptSteps_eq_resolves (s : State) (c : Obligation)
    (steps : List SubscriptFlowStep) :
    resolvesSubscriptSteps s c steps = resolves s { c with links := derefLinks steps } := by
  have hroot : rootOwner s { c with links := derefLinks steps } = rootOwner s c := rfl
  simp only [resolvesSubscriptSteps, resolves, hroot,
    walkSubscriptSteps_eq_walk_derefLinks, walk_links_irrel]
  rfl

/-- A released, nullable, or invalid root before a subscript refuses identically
to `->`. -/
theorem released_or_invalid_root_before_subscript_refuses (s : State) (c : Obligation)
    (steps : List SubscriptFlowStep) (hroot : rootOwner s c = none) :
    resolvesSubscriptSteps s c steps = false := by
  simp [resolvesSubscriptSteps, hroot]

/-- Because a dereferenced root (`struct T *a` / formal `struct T a[N]`) is added
to `plan.bases` identically to `a->f`, a released root produces the exact same
`use_after_release` accusation (`IndirectScalarAccess.accuses`). -/
theorem released_root_accused_identically_to_arrow (s : State) (root site : Nat)
    (hb : s.base.binding root = some ⟨[site], false, false, .identity⟩)
    (hunres : s.base.unresolved site = false)
    (hrel : s.base.status site = some ⟨false, true, false⟩) :
    accuses s.base root = some site := by
  simp [accuses, hb, hunres, hrel]

/-- An unlinked pointer member before a subscript (`a->b[i].c` where `a` is tracked
and `a->b` is unbound) refuses identically to `a->b->c`. -/
theorem unlinked_pointer_member_before_subscript_refuses (s : State) (c : Obligation)
    (field site : Nat) (hp : s.base.binding c.firstPlace = none) :
    walkSubscriptSteps s c 0 [.pointerSubscript field] (.tracked site) = none := by
  simp [walkSubscriptSteps, IndirectChainAccess.a_tracked_owner_needs_a_bound_place s c field site hp]

/-- A released child pointer before a subscript (`a->b[i].c` where `a->b` points to
a released child) refuses identically to `a->b->c`. -/
theorem released_child_before_subscript_refuses (s : State) (c : Obligation)
    (field site child : Nat) (hd : c.dereferencedRoot = true)
    (hp : s.base.binding c.firstPlace = some ⟨[child], false, false, .identity⟩)
    (hdead : IndirectChainAccess.exactlyLive s.base child = false) :
    walkSubscriptSteps s c 0 [.pointerSubscript field] (.tracked site) = none := by
  simp [walkSubscriptSteps, IndirectChainAccess.a_released_child_refuses s c field site child hd hp hdead]

/-! ## Non-vacuity examples -/

private def completeStruct : RecordMeta := ⟨false, true, 1⟩

theorem admits_root_subscript_chain :
    admitsSubscriptChain
      { declarationsRead := true
        baseMatches := true
        continuesAfterLast := false
        selections := 2
        steps := [⟨completeStruct, .structPointer, .pureScalar⟩]
        finalRecord := completeStruct
        finalScalar := true } = true := by decide

theorem admits_embedded_array_member_subscript_chain :
    admitsSubscriptChain
      { declarationsRead := true
        baseMatches := true
        continuesAfterLast := false
        selections := 3
        steps := [⟨completeStruct, .embeddedStructArray, .pureScalar⟩]
        finalRecord := completeStruct
        finalScalar := true } = true := by decide

theorem tracked_live_root_embedded_subscript_resolves :
    resolvesSubscriptSteps IndirectChainAccess.example_state
      ⟨1, true, false, 99, []⟩ [.embeddedSubscript] = true := by decide

theorem tracked_live_child_pointer_subscript_resolves :
    resolvesSubscriptSteps IndirectChainAccess.example_state
      ⟨1, true, false, 2, [4]⟩ [.pointerSubscript 4] = true := by decide

theorem tracked_released_child_pointer_subscript_refuses :
    resolvesSubscriptSteps IndirectChainAccess.example_state
      ⟨1, true, false, 3, [5]⟩ [.pointerSubscript 5] = false := by decide

end QCore.ChainSubscript
