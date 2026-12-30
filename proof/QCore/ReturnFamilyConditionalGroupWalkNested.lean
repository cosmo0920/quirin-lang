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

import QCore.ReturnFamilyArithWalkConditional
import QCore.ReturnFamilyUntrackedConditionalAccess

/-!
# Rule 74x's conditional-group walk stops at an outer conditional's arm (card RETURN-FAMILY-CONDITIONAL-GROUP-WALK-NESTED)

Card `RETURN-FAMILY-ARITH-WALK-CROSSES-CONDITIONAL` (rule 82) fixed rule
74w's `accessed_through_arithmetic` walk so that crossing a parenthesised
conditional within one of its arms no longer returns `Unclassified`, but left
rule 74x's `conditional_group_access` (`legacy_return_family.rs`), which
widens a parenthesised conditional group with the same loop. When a nested
conditional group is a later term of an outer conditional's arm sum followed
by an operator or `)` — `( c ? 1 + ( d ? p : a ) - n : b ) - > m` or
`( c ? 1 + ( d ? 1 + p - n : a ) - n : b ) - > m` — `conditional_group_access`
took the outer conditional's parentheses as the additive group, found `?`,
and returned `Unclassified`, causing `conditional_roots` to refuse.

This card mirrors rule 82 in `conditional_group_access` and guards the
resulting `Walk.arm` in `conditional_roots`:
* `conditional_group_access` keeps its path and its old classification
  (`oldGroupAccess`), and also classifies each crossed outer conditional
  group within the arm holding the span (`Crossing.arm`). When the old
  outcome is `unclassified`, some crossing was an arm (`delimited`) and
  every crossing is classified under the arm reading (`inArms`), it returns
  `Walk.arm`.
* `conditional_roots` refuses `Walk.arm` unless rule 74x already accepted
  an enclosing outer conditional group (`CondGroup.coveredByOuter`), which
  read the outer arm recursively via `arm_roots`.

* **The only refusal removed** is `Walk.arm` on a group covered by an
  accepted outer conditional (`the_only_refusal_removed`,
  `an_arm_was_unclassified`, `uncovered_arm_still_refuses`). No refusal is
  added (`no_new_refusal`).
* **Everything else stays unclassified**: a nested conditional in an outer
  condition or in an unclassified outer arm keeps its refusal
  (`a_condition_keeps_its_refusal`, `an_unclassified_arm_keeps_its_refusal`).
* **Fail closed.** Every group the base did not refuse keeps its exact walk
  and roots (`old_group_roots_kept`); where the base admitted all groups,
  the tip admits only what the base admitted
  (`where_the_base_admitted_nothing_admits_more`); wherever the tip admits
  an expression whose group the base refused, that group's walk was `arm`
  and it was covered by an accepted outer conditional
  (`a_relaxed_group_is_covered_by_outer`).

## What this is not

A model of the token scan or of the flow check. Each group's crossings,
context, arms and outer-group containment are the Rust reader's output
(trust boundary 28), bound by `nestedVectors`, which the Rust unit test
checks against `conditional_group_access` and `scalar_read`.
-/

namespace QCore.ReturnFamilyConditionalGroupWalkNested

open QCore.ReturnFamilyUntrackedArithAccess (Layer Ctx Outcome classified)
open QCore.ReturnFamilyArithWalkConditional (Crossing layers delimited inArms Walk)
open QCore.ReturnFamilyUntrackedConditionalAccess (Arm armRoots Root admits)

/-- `conditional_group_access` at the base: rule 74w's widening without
requiring an additive group to be crossed. -/
def oldGroupAccess (cs : List Crossing) (ctx : Ctx) : Outcome :=
  match ctx with
  | .none => .none
  | .arrow => if classified (layers cs) then .arrow else .unclassified
  | .element => if classified (layers cs) then .element else .unclassified

/-- The relaxed case: the old refusal, caused only by an outer arm's
delimiters. -/
def groupRelaxed (cs : List Crossing) (ctx : Ctx) : Bool :=
  oldGroupAccess cs ctx == .unclassified && delimited cs && inArms cs

/-- `conditional_group_access` at the tip. -/
def newGroupAccess (cs : List Crossing) (ctx : Ctx) : Walk :=
  if groupRelaxed cs ctx then .arm (ctx == .arrow) else .old (oldGroupAccess cs ctx)

theorem group_walk_off_the_arm (cs : List Crossing) (ctx : Ctx) (h : delimited cs = false) :
    newGroupAccess cs ctx = .old (oldGroupAccess cs ctx) := by
  simp [newGroupAccess, groupRelaxed, h]

theorem an_arm_was_unclassified (cs : List Crossing) (ctx : Ctx) (a : Bool)
    (h : newGroupAccess cs ctx = .arm a) :
    oldGroupAccess cs ctx = .unclassified ∧ delimited cs = true ∧ inArms cs = true := by
  unfold newGroupAccess at h
  cases hr : groupRelaxed cs ctx with
  | false => simp [hr] at h
  | true =>
    simp only [groupRelaxed, Bool.and_eq_true, beq_iff_eq] at hr
    exact ⟨hr.1.1, hr.1.2, hr.2⟩

theorem a_condition_keeps_its_refusal (cs : List Crossing) (ctx : Ctx) (a : Bool)
    (c : Crossing) (hc : c ∈ cs) (hn : c.arm = none) (hg : c.group = false) :
    newGroupAccess cs ctx ≠ .arm a := by
  intro h
  have := (an_arm_was_unclassified cs ctx a h).2.2
  simp only [inArms, List.all_eq_true] at this
  have := this c hc
  simp [Crossing.inArm, hn, hg] at this

theorem an_unclassified_arm_keeps_its_refusal (cs : List Crossing) (ctx : Ctx) (a : Bool)
    (c : Crossing) (hc : c ∈ cs) (hn : c.arm = some false) :
    newGroupAccess cs ctx ≠ .arm a := by
  intro h
  have := (an_arm_was_unclassified cs ctx a h).2.2
  simp only [inArms, List.all_eq_true] at this
  have := this c hc
  simp [Crossing.inArm, hn] at this

/-! ## One conditional group -/

/-- One parenthesised conditional group visited by `conditional_roots`:
its crossings outward, what accesses what they reached, its own arms, and
whether an enclosing outer conditional group was already accepted by
`conditional_roots`. -/
structure CondGroup where
  crossings : List Crossing
  ctx : Ctx
  arms : Arm
  coveredByOuter : Bool
  deriving DecidableEq, Repr

/-- `conditional_roots` at the base for one group: `none` refuses. -/
def oldGroupRoots (g : CondGroup) : Option (List String) :=
  match oldGroupAccess g.crossings g.ctx with
  | .none => some []
  | .unclassified => none
  | _ => armRoots g.arms

/-- `conditional_roots` at the tip for one group: `Walk.arm` refuses unless
an enclosing outer conditional group was accepted (which already read this
arm via `arm_roots`). -/
def newGroupRoots (g : CondGroup) : Option (List String) :=
  match newGroupAccess g.crossings g.ctx with
  | .old .none => some []
  | .old .unclassified => none
  | .arm _ => if g.coveredByOuter then some [] else none
  | .old .arrow | .old .element => armRoots g.arms

theorem old_refuses_the_arm (g : CondGroup) (a : Bool)
    (h : newGroupAccess g.crossings g.ctx = .arm a) : oldGroupRoots g = none := by
  simp [oldGroupRoots, (an_arm_was_unclassified _ _ a h).1]

theorem uncovered_arm_still_refuses (g : CondGroup) (a : Bool)
    (hw : newGroupAccess g.crossings g.ctx = .arm a) (hc : g.coveredByOuter = false) :
    newGroupRoots g = none := by
  simp [newGroupRoots, hw, hc]

theorem no_new_refusal (g : CondGroup) (h : newGroupRoots g = none) :
    oldGroupRoots g = none := by
  unfold newGroupRoots at h
  cases hw : newGroupAccess g.crossings g.ctx with
  | arm a => exact old_refuses_the_arm g a hw
  | old o =>
    rw [hw] at h
    unfold newGroupAccess at hw
    cases hr : groupRelaxed g.crossings g.ctx with
    | true => simp [hr] at hw
    | false =>
      simp only [hr, Bool.false_eq_true, ite_false, Walk.old.injEq] at hw
      unfold oldGroupRoots
      rw [hw]
      cases o <;> exact h

/-- The only refusal removed is `Walk.arm` on a group covered by an accepted
outer conditional group. -/
theorem the_only_refusal_removed (g : CondGroup) (ho : oldGroupRoots g = none)
    (hn : newGroupRoots g ≠ none) :
    (∃ a, newGroupAccess g.crossings g.ctx = .arm a) ∧ g.coveredByOuter = true := by
  unfold newGroupRoots at hn
  cases hw : newGroupAccess g.crossings g.ctx with
  | arm a =>
    rw [hw] at hn
    cases hc : g.coveredByOuter with
    | false => simp [hc] at hn
    | true => exact ⟨⟨a, rfl⟩, rfl⟩
  | old o =>
    rw [hw] at hn
    unfold newGroupAccess at hw
    cases hr : groupRelaxed g.crossings g.ctx with
    | true => simp [hr] at hw
    | false =>
      simp only [hr, Bool.false_eq_true, ite_false, Walk.old.injEq] at hw
      unfold oldGroupRoots at ho
      rw [hw] at ho
      cases o <;> exact absurd ho hn

/-- For every group the base did not refuse, the tip keeps the exact same
walk outcome and roots. -/
theorem old_group_roots_kept (g : CondGroup) (xs : List String)
    (h : oldGroupRoots g = some xs) :
    newGroupAccess g.crossings g.ctx = .old (oldGroupAccess g.crossings g.ctx) ∧
      newGroupRoots g = some xs := by
  have hne : oldGroupAccess g.crossings g.ctx ≠ .unclassified := by
    intro hu
    simp [oldGroupRoots, hu] at h
  have hr : groupRelaxed g.crossings g.ctx = false := by
    simp [groupRelaxed, hne]
  have hw : newGroupAccess g.crossings g.ctx = .old (oldGroupAccess g.crossings g.ctx) := by
    simp [newGroupAccess, hr]
  refine ⟨hw, ?_⟩
  unfold newGroupRoots
  rw [hw]
  cases hga : oldGroupAccess g.crossings g.ctx <;> simp_all [oldGroupRoots]

/-! ## All conditional groups in an expression -/

def oldGroupsRefuse (gs : List CondGroup) : Bool :=
  gs.any (fun g => oldGroupRoots g == none)

def newGroupsRefuse (gs : List CondGroup) : Bool :=
  gs.any (fun g => newGroupRoots g == none)

def oldRootOf (gs : List CondGroup) (name : String) : Bool :=
  gs.any (fun g => ((oldGroupRoots g).getD []).contains name)

def newRootOf (gs : List CondGroup) (name : String) : Bool :=
  gs.any (fun g => ((newGroupRoots g).getD []).contains name)

def oldArrowOf (gs : List CondGroup) (name : String) : Bool :=
  gs.any (fun g => oldGroupAccess g.crossings g.ctx == .arrow &&
    ((oldGroupRoots g).getD []).contains name)

def newArrowOf (gs : List CondGroup) (name : String) : Bool :=
  gs.any (fun g => newGroupAccess g.crossings g.ctx == .old .arrow &&
    ((newGroupRoots g).getD []).contains name)

def oldBase (gs : List CondGroup) (r : Root) : Bool := r.oldBase || oldRootOf gs r.name
def newBase (gs : List CondGroup) (r : Root) : Bool := r.oldBase || newRootOf gs r.name

def oldArrow (gs : List CondGroup) (r : Root) : Bool := r.oldArrow || oldArrowOf gs r.name
def newArrow (gs : List CondGroup) (r : Root) : Bool := r.oldArrow || newArrowOf gs r.name

def oldRead (refused : Bool) (gs : List CondGroup) (roots : List Root) :
    Option (List String × List String) :=
  if refused || oldGroupsRefuse gs then none
  else some ((roots.filter (oldBase gs)).map (·.name), (roots.filter (oldArrow gs)).map (·.name))

def newRead (refused : Bool) (gs : List CondGroup) (roots : List Root) :
    Option (List String × List String) :=
  if refused || newGroupsRefuse gs then none
  else some ((roots.filter (newBase gs)).map (·.name), (roots.filter (newArrow gs)).map (·.name))

theorem old_base_kept_when_old_admits (gs : List CondGroup) (hb : oldGroupsRefuse gs = false)
    (r : Root) (h : oldBase gs r = true) : newBase gs r = true := by
  simp only [oldBase, newBase, Bool.or_eq_true] at h ⊢
  rcases h with h | h
  · exact Or.inl h
  · refine Or.inr ?_
    simp only [oldRootOf, newRootOf, List.any_eq_true] at h ⊢
    obtain ⟨g, hm, hc⟩ := h
    have hne : oldGroupRoots g ≠ none := by
      simp only [oldGroupsRefuse, List.any_eq_false, beq_iff_eq] at hb
      exact hb g hm
    cases hx : oldGroupRoots g with
    | none => exact absurd hx hne
    | some xs =>
      have hk := (old_group_roots_kept g xs hx).2
      exact ⟨g, hm, by simpa [hx, hk] using hc⟩

theorem old_arrow_kept_when_old_admits (gs : List CondGroup) (hb : oldGroupsRefuse gs = false)
    (r : Root) (h : oldArrow gs r = true) : newArrow gs r = true := by
  simp only [oldArrow, newArrow, Bool.or_eq_true] at h ⊢
  rcases h with h | h
  · exact Or.inl h
  · refine Or.inr ?_
    simp only [oldArrowOf, newArrowOf, List.any_eq_true, Bool.and_eq_true, beq_iff_eq] at h ⊢
    obtain ⟨g, hm, ha, hc⟩ := h
    have hne : oldGroupRoots g ≠ none := by
      simp only [oldGroupsRefuse, List.any_eq_false, beq_iff_eq] at hb
      exact hb g hm
    cases hx : oldGroupRoots g with
    | none => exact absurd hx hne
    | some xs =>
      obtain ⟨hw, hk⟩ := old_group_roots_kept g xs hx
      exact ⟨g, hm, by simp [hw, ha], by simpa [hx, hk] using hc⟩

theorem names_kept (old new : Root → Bool) (h : ∀ r, old r = true → new r = true)
    (roots : List Root) (name : String)
    (hn : name ∈ (roots.filter old).map (·.name)) : name ∈ (roots.filter new).map (·.name) := by
  simp only [List.mem_map, List.mem_filter] at hn ⊢
  obtain ⟨r, ⟨hm, ho⟩, he⟩ := hn
  exact ⟨r, ⟨hm, h r ho⟩, he⟩

/-- Where the base admitted every conditional group, the tip admits only what
the base admitted. -/
theorem where_the_base_admitted_nothing_admits_more (ok alias : String → Bool)
    (refused : Bool) (gs : List CondGroup) (roots : List Root)
    (hb : oldGroupsRefuse gs = false)
    (h : admits ok alias (newRead refused gs roots) = true) :
    admits ok alias (oldRead refused gs roots) = true := by
  unfold newRead at h
  unfold oldRead
  cases hr : refused with
  | true => simp [hr, admits] at h
  | false =>
    cases hn : newGroupsRefuse gs with
    | true => simp [hr, hn, admits] at h
    | false =>
      simp only [hr, hn, hb, Bool.or_false, Bool.false_eq_true, ite_false, admits,
        Bool.and_eq_true, List.all_eq_true] at h ⊢
      obtain ⟨hba, haw⟩ := h
      exact ⟨fun name hm => hba name (names_kept _ _ (old_base_kept_when_old_admits gs hb) roots name hm),
        fun name hm => haw name (names_kept _ _ (old_arrow_kept_when_old_admits gs hb) roots name hm)⟩

/-- Wherever the tip admits an expression that the base refused because of
some conditional group `g`, that group's walk was `Walk.arm` and an accepted
outer conditional group covered it. -/
theorem a_relaxed_group_is_covered_by_outer (ok alias : String → Bool)
    (refused : Bool) (gs : List CondGroup) (roots : List Root)
    (h : admits ok alias (newRead refused gs roots) = true)
    (g : CondGroup) (hm : g ∈ gs) (ho : oldGroupRoots g = none) :
    (∃ a, newGroupAccess g.crossings g.ctx = .arm a) ∧ g.coveredByOuter = true := by
  unfold newRead at h
  cases hr : refused with
  | true => simp [hr, admits] at h
  | false =>
    cases hn : newGroupsRefuse gs with
    | true => simp [hr, hn, admits] at h
    | false =>
      have hne : newGroupRoots g ≠ none := by
        simp only [newGroupsRefuse, List.any_eq_false, beq_iff_eq] at hn
        exact hn g hm
      exact the_only_refusal_removed g ho hne

/-! ## The readings -/

/-- `( c ? 1 + ( d ? p : a ) - n : b ) - > m`: the inner conditional crosses
the outer conditional's arm sum; the base refused it, and the tip accepts it
because the outer conditional was accepted. -/
theorem the_nested_arm_is_read :
    let g : CondGroup := ⟨[⟨false, some true⟩], .arrow, .cond none (.root "p") (.root "a"), true⟩
    oldGroupRoots g = none ∧ newGroupRoots g = some [] := by
  decide

/-- `( 1 + ( d ? p : a ) - n ? e : b ) - > m`: the inner conditional stands
in the outer condition; the refusal stays. -/
theorem the_nested_condition_still_refuses :
    let g : CondGroup := ⟨[⟨false, none⟩], .arrow, .cond none (.root "p") (.root "a"), true⟩
    newGroupRoots g = none := by
  decide

/-- `( c ? 1 + ( d ? p : a ) - e : b ) - > m`: the outer arm is unclassified
(two pointer terms); the refusal stays. -/
theorem an_unclassified_outer_arm_still_refuses :
    let g : CondGroup := ⟨[⟨false, some false⟩], .arrow, .cond none (.root "p") (.root "a"), false⟩
    newGroupRoots g = none := by
  decide

/-! ## The token reader's vectors -/

/-- `(spelling, crossings, context, coveredByOuter, old refusal, arm,
base_p, arrow_p, refused)` for the innermost parenthesised conditional group
and untracked `p`. The Rust unit test checks `old refusal` and `arm` against
`conditional_group_access` on that innermost conditional group, and the last
three fields against `scalar_read`. -/
def nestedVectors :
    List (String × List Crossing × Ctx × Bool × Bool × Bool × Bool × Bool × Bool) := [
  ("( n ? 1 + ( n ? p : a ) - n : b ) - > m",
    [⟨false, some true⟩], .arrow, true, true, true, true, true, false),
  ("( n ? 1 + ( n ? 1 + p - n : a ) - n : b ) - > m",
    [⟨false, some true⟩], .arrow, true, true, true, true, true, false),
  ("( n ? b : n + ( n ? p : a ) ) [ 0 ]",
    [⟨false, some true⟩], .element, true, true, true, true, false, false),
  ("* ( n ? b : n + ( n ? p : a ) - 1 )",
    [⟨false, some true⟩], .element, true, true, true, true, false, false),
  ("( ( n ? 1 + ( n ? p : a ) - n : b ) + 1 ) - > m",
    [⟨false, some true⟩, ⟨true, none⟩], .arrow, true, true, true, true, true, false),
  ("( n ? 1 + ( long * ) ( n ? p : a ) - n : b ) - > m",
    [⟨false, some true⟩], .arrow, true, true, true, true, true, false),
  ("( n ? 1 + ( n ? 1 + ( n ? p : a ) - n : a ) - n : b ) - > m",
    [⟨false, some true⟩, ⟨false, some true⟩], .arrow, true, true, true, true, true, false),
  ("( n ? 1 + ( n ? p : a ) - n : b ) != 0",
    [⟨false, some true⟩], .none, false, false, false, false, false, false),
  ("( 1 + ( n ? p : a ) - n ? a : b ) - > m",
    [⟨false, none⟩], .arrow, true, true, false, false, false, true),
  ("( n ? 1 + ( n ? p : a ) - a : b ) - > m",
    [⟨false, some false⟩], .arrow, false, true, false, false, false, true),
  ("( n ? 1 + ( n ? p : a ) / 2 : b ) - > m",
    [⟨false, some false⟩], .arrow, false, true, false, false, false, true),
  ("( n ? 1 - ( n ? p : a ) - n : b ) - > m",
    [⟨false, some true⟩], .arrow, false, true, true, false, false, true),
  ("( n ? 1 + ( n ? p : - a ) - n : b ) - > m",
    [⟨false, some true⟩], .arrow, false, true, true, false, false, true),
  ("( ( n ? 1 + ( n ? p : a ) - n : b ) - a ) - > m",
    [⟨false, some true⟩, ⟨false, none⟩], .arrow, false, true, false, false, false, true)
]

def nestedRowAgrees
    (row : String × List Crossing × Ctx × Bool × Bool × Bool × Bool × Bool × Bool) : Bool :=
  let (_, cs, ctx, covered, oldR, arm, _, _, refused) := row
  let g : CondGroup := ⟨cs, ctx, .cond none (.root "p") (.root "a"), covered⟩
  (oldGroupAccess cs ctx == .unclassified) == oldR &&
    (match newGroupAccess cs ctx with | .arm _ => true | .old _ => false) == arm &&
    (newGroupRoots g == none) == refused

def nestedVectorsAgree : Bool := nestedVectors.all nestedRowAgrees

theorem nested_vectors_hold : nestedVectorsAgree = true := by decide

end QCore.ReturnFamilyConditionalGroupWalkNested
