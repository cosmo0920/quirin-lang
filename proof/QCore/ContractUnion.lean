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
# Contract Union for Same-Named Custody Contracts (`QCore.ContractUnion`)

Formalizes fail-closed unioning of two custody contracts that name the same
function. Primary custody positions (parameter modes, return mode, parameter
kinds, result kind) must agree identically; orthogonal contract facets (writes,
confined writes, failure uses, field invariance, event-loop registrations,
optional SIMD alignment, counted-user neutrality/effects) union monotonically
when compatible and refuse fail-closed on any contradiction.
-/

namespace QCore.ContractUnion

/-- Fail-closed conflict reasons when two same-named custody contracts cannot union. -/
inductive UnionConflict where
  | parameterModeMismatch
  | returnModeMismatch
  | parameterKindMismatch
  | resultKindMismatch
  | simdAlignMismatch
  | eventRegistrationConflict
  | countedUserConflict
  deriving DecidableEq, Repr

/-- Result of attempting to union two values. -/
inductive UnionResult (α : Type) where
  | ok (value : α)
  | conflict (reason : UnionConflict)
  deriving DecidableEq, Repr

/-- Event registration direction for a `(loop_param, event_param)` pair. -/
inductive EventRegEffect where
  | register
  | unregister
  deriving DecidableEq, Repr

/-- Counted-user facet state: unset, neutral, or active effect tag. -/
inductive CountedUserState where
  | empty
  | neutral
  | active (tag : Nat)
  deriving DecidableEq, Repr

/-- Abstract model of a `ResourceFunctionContract` for union semantics. -/
structure ContractModel where
  paramModes : List Nat
  returnMode : Nat
  paramKinds : List Nat
  resultKind : Nat
  simdAlign : Option Nat
  written : Nat → Bool
  confinedWrites : Nat → Bool
  failureUses : Nat → Bool
  fieldUnchanged : Nat → Bool
  eventReg : Nat → Option EventRegEffect
  countedUsers : CountedUserState

/-- Merge an optional scalar attribute: `none` is identity, unequal `some` fails closed. -/
def unionOption {α : Type} [DecidableEq α] (reason : UnionConflict)
    (a b : Option α) : UnionResult (Option α) :=
  match a, b with
  | none, x => .ok x
  | x, none => .ok x
  | some x, some y => if x = y then .ok (some x) else .conflict reason

/-- Merge counted-user facets: `empty` is identity; `neutral` conflicts with `active`;
    distinct `active` tags conflict. -/
def unionCountedUsers (a b : CountedUserState) : UnionResult CountedUserState :=
  match a, b with
  | .empty, x => .ok x
  | x, .empty => .ok x
  | .neutral, .neutral => .ok .neutral
  | .active x, .active y =>
      if x = y then .ok (.active x) else .conflict .countedUserConflict
  | _, _ => .conflict .countedUserConflict

/-- Pointwise compatibility of two event-registration maps on a finite domain `bound`. -/
def eventRegCompatible (f g : Nat → Option EventRegEffect) (bound : Nat) : Bool :=
  (List.range bound).all fun i =>
    match f i, g i with
    | some x, some y => decide (x = y)
    | _, _ => true

/-- Pointwise union of compatible event-registration maps. -/
def unionEventReg (f g : Nat → Option EventRegEffect) (i : Nat) : Option EventRegEffect :=
  match f i, g i with
  | some x, _ => some x
  | none, y => y

/-- Pointwise boolean set union. -/
def unionSet (f g : Nat → Bool) (i : Nat) : Bool :=
  f i || g i

/-- Fail-closed union of two same-named custody contracts over event domain `bound`. -/
def tryUnion (bound : Nat) (a b : ContractModel) : UnionResult ContractModel :=
  if a.paramModes ≠ b.paramModes then
    .conflict .parameterModeMismatch
  else if a.returnMode ≠ b.returnMode then
    .conflict .returnModeMismatch
  else if a.paramKinds ≠ b.paramKinds then
    .conflict .parameterKindMismatch
  else if a.resultKind ≠ b.resultKind then
    .conflict .resultKindMismatch
  else
    match unionOption .simdAlignMismatch a.simdAlign b.simdAlign with
    | .conflict r => .conflict r
    | .ok align =>
        match unionCountedUsers a.countedUsers b.countedUsers with
        | .conflict r => .conflict r
        | .ok cu =>
            if !eventRegCompatible a.eventReg b.eventReg bound then
              .conflict .eventRegistrationConflict
            else
              .ok {
                paramModes := a.paramModes
                returnMode := a.returnMode
                paramKinds := a.paramKinds
                resultKind := a.resultKind
                simdAlign := align
                written := unionSet a.written b.written
                confinedWrites := unionSet a.confinedWrites b.confinedWrites
                failureUses := unionSet a.failureUses b.failureUses
                fieldUnchanged := unionSet a.fieldUnchanged b.fieldUnchanged
                eventReg := unionEventReg a.eventReg b.eventReg
                countedUsers := cu
              }

-- ============================================================================
-- Helper lemmas for component unions
-- ============================================================================

theorem unionOption_idem {α : Type} [DecidableEq α] (r : UnionConflict) (a : Option α) :
    unionOption r a a = .ok a := by
  cases a with
  | none => rfl
  | some x => simp [unionOption]

theorem unionOption_comm {α : Type} [DecidableEq α] (r : UnionConflict) (a b : Option α) :
    unionOption r a b = unionOption r b a := by
  cases a <;> cases b <;> simp [unionOption]
  rename_i x y
  by_cases h : x = y
  · subst h; simp
  · have h' : y ≠ x := Ne.symm h
    simp [h, h']

theorem unionOption_none_left {α : Type} [DecidableEq α] (r : UnionConflict) (a : Option α) :
    unionOption r none a = .ok a := by
  cases a <;> rfl

theorem unionOption_none_right {α : Type} [DecidableEq α] (r : UnionConflict) (a : Option α) :
    unionOption r a none = .ok a := by
  cases a <;> rfl

theorem unionOption_conflict_distinct {α : Type} [DecidableEq α] (r : UnionConflict)
    {x y : α} (h : x ≠ y) :
    unionOption r (some x) (some y) = .conflict r := by
  simp [unionOption, h]

theorem unionCountedUsers_idem (a : CountedUserState) :
    unionCountedUsers a a = .ok a := by
  cases a <;> simp [unionCountedUsers]

theorem unionCountedUsers_comm (a b : CountedUserState) :
    unionCountedUsers a b = unionCountedUsers b a := by
  cases a <;> cases b <;> simp [unionCountedUsers]
  rename_i x y
  by_cases h : x = y
  · subst h; simp
  · have h' : y ≠ x := Ne.symm h
    simp [h, h']

theorem unionCountedUsers_empty_left (a : CountedUserState) :
    unionCountedUsers .empty a = .ok a := by
  cases a <;> rfl

theorem unionCountedUsers_empty_right (a : CountedUserState) :
    unionCountedUsers a .empty = .ok a := by
  cases a <;> rfl

theorem unionCountedUsers_neutral_active_conflict (t : Nat) :
    unionCountedUsers .neutral (.active t) = .conflict .countedUserConflict := rfl

theorem unionCountedUsers_active_neutral_conflict (t : Nat) :
    unionCountedUsers (.active t) .neutral = .conflict .countedUserConflict := rfl

theorem unionCountedUsers_distinct_active_conflict {x y : Nat} (h : x ≠ y) :
    unionCountedUsers (.active x) (.active y) = .conflict .countedUserConflict := by
  simp [unionCountedUsers, h]

theorem unionSet_idem (f : Nat → Bool) : unionSet f f = f := by
  funext i
  simp [unionSet]

theorem unionSet_comm (f g : Nat → Bool) : unionSet f g = unionSet g f := by
  funext i
  simp [unionSet, Bool.or_comm]

theorem unionSet_assoc (f g h : Nat → Bool) :
    unionSet (unionSet f g) h = unionSet f (unionSet g h) := by
  funext i
  simp [unionSet, Bool.or_assoc]

theorem unionSet_monotone_left (f g : Nat → Bool) (i : Nat) (h : f i = true) :
    unionSet f g i = true := by
  simp [unionSet, h]

theorem unionSet_monotone_right (f g : Nat → Bool) (i : Nat) (h : g i = true) :
    unionSet f g i = true := by
  simp [unionSet, h]

theorem eventRegCompatible_refl (f : Nat → Option EventRegEffect) (bound : Nat) :
    eventRegCompatible f f bound = true := by
  unfold eventRegCompatible
  rw [List.all_eq_true]
  intro i _
  cases f i <;> simp

theorem eventRegCompatible_symm (f g : Nat → Option EventRegEffect) (bound : Nat) :
    eventRegCompatible f g bound = eventRegCompatible g f bound := by
  unfold eventRegCompatible
  congr 1
  funext i
  cases f i <;> cases g i <;> simp [eq_comm]

theorem unionEventReg_idem (f : Nat → Option EventRegEffect) :
    unionEventReg f f = f := by
  funext i
  cases h : f i <;> simp [unionEventReg, h]

theorem unionEventReg_comm_on_compatible (f g : Nat → Option EventRegEffect) (bound : Nat)
    (hcompat : eventRegCompatible f g bound = true) (i : Nat) (hi : i < bound) :
    unionEventReg f g i = unionEventReg g f i := by
  unfold eventRegCompatible at hcompat
  rw [List.all_eq_true] at hcompat
  have hi_mem : i ∈ List.range bound := List.mem_range.mpr hi
  have hcell := hcompat i hi_mem
  unfold unionEventReg
  cases hf : f i <;> cases hg : g i <;> simp [hf, hg] at hcell ⊢
  exact hcell

theorem unionEventReg_preserves_left (f g : Nat → Option EventRegEffect) (i : Nat)
    {e : EventRegEffect} (hf : f i = some e) :
    unionEventReg f g i = some e := by
  simp [unionEventReg, hf]

theorem unionEventReg_preserves_right (f g : Nat → Option EventRegEffect) (bound : Nat)
    (hcompat : eventRegCompatible f g bound = true) (i : Nat) (hi : i < bound)
    {e : EventRegEffect} (hg : g i = some e) :
    unionEventReg f g i = some e := by
  rw [unionEventReg_comm_on_compatible f g bound hcompat i hi]
  simp [unionEventReg, hg]

-- ============================================================================
-- Main ContractUnion theorems
-- ============================================================================

/-- Idempotence: unioning a contract with itself always succeeds and yields itself. -/
theorem tryUnion_idem (bound : Nat) (a : ContractModel) :
    tryUnion bound a a = .ok a := by
  cases a
  simp [tryUnion, unionOption_idem, unionCountedUsers_idem, eventRegCompatible_refl,
        unionSet_idem, unionEventReg_idem]

/-- Fail-closed: differing parameter modes always produce `parameterModeMismatch`. -/
theorem tryUnion_paramModes_conflict (bound : Nat) (a b : ContractModel)
    (h : a.paramModes ≠ b.paramModes) :
    tryUnion bound a b = .conflict .parameterModeMismatch := by
  simp [tryUnion, h]

/-- Fail-closed: differing return modes (when parameter modes agree) produce `returnModeMismatch`. -/
theorem tryUnion_returnMode_conflict (bound : Nat) (a b : ContractModel)
    (hp : a.paramModes = b.paramModes) (hr : a.returnMode ≠ b.returnMode) :
    tryUnion bound a b = .conflict .returnModeMismatch := by
  simp [tryUnion, hp, hr]

/-- Fail-closed: differing parameter kinds (when modes agree) produce `parameterKindMismatch`. -/
theorem tryUnion_paramKinds_conflict (bound : Nat) (a b : ContractModel)
    (hp : a.paramModes = b.paramModes) (hr : a.returnMode = b.returnMode)
    (hk : a.paramKinds ≠ b.paramKinds) :
    tryUnion bound a b = .conflict .parameterKindMismatch := by
  simp [tryUnion, hp, hr, hk]

/-- Fail-closed: differing result kinds (when modes and param kinds agree) produce `resultKindMismatch`. -/
theorem tryUnion_resultKind_conflict (bound : Nat) (a b : ContractModel)
    (hp : a.paramModes = b.paramModes) (hr : a.returnMode = b.returnMode)
    (hpk : a.paramKinds = b.paramKinds) (hrk : a.resultKind ≠ b.resultKind) :
    tryUnion bound a b = .conflict .resultKindMismatch := by
  simp [tryUnion, hp, hr, hpk, hrk]

/-- Fail-closed: contradictory event-registration directions on any slot `< bound` conflict. -/
theorem tryUnion_eventReg_conflict (bound : Nat) (a b : ContractModel)
    (hp : a.paramModes = b.paramModes) (hr : a.returnMode = b.returnMode)
    (hpk : a.paramKinds = b.paramKinds) (hrk : a.resultKind = b.resultKind)
    {align : Option Nat} (ha : unionOption .simdAlignMismatch a.simdAlign b.simdAlign = .ok align)
    {cu : CountedUserState} (hcu : unionCountedUsers a.countedUsers b.countedUsers = .ok cu)
    (i : Nat) (hi : i < bound) {e1 e2 : EventRegEffect}
    (h1 : a.eventReg i = some e1) (h2 : b.eventReg i = some e2) (hne : e1 ≠ e2) :
    tryUnion bound a b = .conflict .eventRegistrationConflict := by
  have hnotcompat : eventRegCompatible a.eventReg b.eventReg bound = false := by
    unfold eventRegCompatible
    rw [List.all_eq_false]
    exact ⟨i, List.mem_range.mpr hi, by simp [h1, h2, hne]⟩
  simp [tryUnion, hp, hr, hpk, hrk, ha, hcu, hnotcompat]

/-- Custody preservation: a successful union preserves the exact primary custody
    of both inputs without weakening or silently upgrading any position. -/
theorem tryUnion_preserves_custody (bound : Nat) (a b u : ContractModel)
    (hok : tryUnion bound a b = .ok u) :
    u.paramModes = a.paramModes ∧ u.paramModes = b.paramModes ∧
    u.returnMode = a.returnMode ∧ u.returnMode = b.returnMode ∧
    u.paramKinds = a.paramKinds ∧ u.paramKinds = b.paramKinds ∧
    u.resultKind = a.resultKind ∧ u.resultKind = b.resultKind := by
  unfold tryUnion at hok
  split at hok; · cases hok
  split at hok; · cases hok
  split at hok; · cases hok
  split at hok; · cases hok
  cases ha : unionOption .simdAlignMismatch a.simdAlign b.simdAlign with
  | conflict _ => simp [ha] at hok
  | ok align =>
      simp [ha] at hok
      cases hcu : unionCountedUsers a.countedUsers b.countedUsers with
      | conflict _ => simp [hcu] at hok
      | ok cu =>
          simp [hcu] at hok
          split at hok; · cases hok
          cases hok
          simp_all

/-- Monotonicity: every `written`, `confinedWrites`, `failureUses`, and
    `fieldUnchanged` clause from either input is preserved in the union. -/
theorem tryUnion_preserves_facets (bound : Nat) (a b u : ContractModel)
    (hok : tryUnion bound a b = .ok u) (i : Nat) :
    (a.written i = true → u.written i = true) ∧
    (b.written i = true → u.written i = true) ∧
    (a.confinedWrites i = true → u.confinedWrites i = true) ∧
    (b.confinedWrites i = true → u.confinedWrites i = true) ∧
    (a.failureUses i = true → u.failureUses i = true) ∧
    (b.failureUses i = true → u.failureUses i = true) ∧
    (a.fieldUnchanged i = true → u.fieldUnchanged i = true) ∧
    (b.fieldUnchanged i = true → u.fieldUnchanged i = true) := by
  unfold tryUnion at hok
  split at hok; · cases hok
  split at hok; · cases hok
  split at hok; · cases hok
  split at hok; · cases hok
  cases ha : unionOption .simdAlignMismatch a.simdAlign b.simdAlign with
  | conflict _ => simp [ha] at hok
  | ok align =>
      simp [ha] at hok
      cases hcu : unionCountedUsers a.countedUsers b.countedUsers with
      | conflict _ => simp [hcu] at hok
      | ok cu =>
          simp [hcu] at hok
          split at hok; · cases hok
          cases hok
          refine ⟨unionSet_monotone_left _ _ i, unionSet_monotone_right _ _ i,
                  unionSet_monotone_left _ _ i, unionSet_monotone_right _ _ i,
                  unionSet_monotone_left _ _ i, unionSet_monotone_right _ _ i,
                  unionSet_monotone_left _ _ i, unionSet_monotone_right _ _ i⟩

/-- Conflict symmetry: `tryUnion bound a b` conflicts with the exact same reason
    iff `tryUnion bound b a` conflicts with that reason. -/
theorem tryUnion_conflict_symm (bound : Nat) (a b : ContractModel) (r : UnionConflict) :
    tryUnion bound a b = .conflict r ↔ tryUnion bound b a = .conflict r := by
  cases a with
  | mk pm1 rm1 pk1 rk1 sa1 wr1 cw1 fu1 fi1 ev1 cu1 =>
  cases b with
  | mk pm2 rm2 pk2 rk2 sa2 wr2 cw2 fu2 fi2 ev2 cu2 =>
  unfold tryUnion
  dsimp only
  by_cases hp : pm1 = pm2
  · subst hp
    by_cases hr : rm1 = rm2
    · subst hr
      by_cases hpk : pk1 = pk2
      · subst hpk
        by_cases hrk : rk1 = rk2
        · subst hrk
          simp only [ne_eq, not_true_eq_false, ↓reduceIte,
            unionOption_comm .simdAlignMismatch sa2 sa1,
            unionCountedUsers_comm cu2 cu1,
            eventRegCompatible_symm ev2 ev1 bound]
          cases unionOption .simdAlignMismatch sa1 sa2 <;>
            cases unionCountedUsers cu1 cu2 <;>
            cases eventRegCompatible ev1 ev2 bound <;>
            simp
        · have hrk' : rk2 ≠ rk1 := Ne.symm hrk
          simp [hrk, hrk']
      · have hpk' : pk2 ≠ pk1 := Ne.symm hpk
        simp [hpk, hpk']
    · have hr' : rm2 ≠ rm1 := Ne.symm hr
      simp [hr, hr']
  · have hp' : pm2 ≠ pm1 := Ne.symm hp
    simp [hp, hp']

end QCore.ContractUnion
