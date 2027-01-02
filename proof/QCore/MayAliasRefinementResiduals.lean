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

import QCore.MayAlias

/-!
# May-alias refinement residuals (`C02-P-ALIAS-O`)

Lean 4 parity for the `BranchOnDistinct` edge refinement and copy-reassignment
boundary in `crates/qcore-c-gateway/src/may_alias.rs` and
`crates/qcore-c-gateway/src/legacy_transfer.rs` (`alias_facts`,
`propagate_distinct_copy`, `distinct_by_guard`, `require_unaliased_reads`).

This module establishes that:

1. `BranchOnDistinct` (`if (p != q)` / `if (p == q)`) refines **only** the
   exact normalized pair `(p, q)` and **only** on its distinct edge;
2. the non-distinct (`p == q`) edge adds no distinctness fact at all;
3. an unrelated third formal `r` is never refined by `if (p != q)`;
4. reassigning either pointer after the branch — either via a general rebind or
   via a plain-name copy `q = p` (`propagate_distinct_copy`) — invalidates
   distinctness of `(p, q)`;
5. joining the two arms of `if (p != q)` drops the branch-local distinctness
   fact (must-fact intersection);
6. the negative fail-closed controls refuse (`refuses = true`) while the clean
   guarded forms (`if (p != q) { q_free(p); q_free(q); } else { q_free(p); }`
   and `if (p == q) { q_free(p); } else { q_free(p); q_free(q); }`) admit
   (`refuses = false`).
-/

namespace QCore.MayAliasRefinementResiduals

open QCore.MayAlias

/-- Outgoing CFG edge of a `BranchOnDistinct` node (`edge == 0` vs `edge == 1`
    in `legacy_transfer::alias_facts`). -/
inductive BranchEdge where
  | thenEdge
  | elseEdge
  deriving DecidableEq, Repr

/-- Model of `LegacyInstruction::BranchOnDistinct`. -/
structure BranchOnDistinct where
  left : Name
  right : Name
  trueIsDistinct : Bool
  deriving DecidableEq, Repr

/-- Edge transfer of `BranchOnDistinct` in `legacy_transfer::alias_facts`. -/
def refineEdge (b : BranchOnDistinct) (edge : BranchEdge) (s : State) : State :=
  let isDistinct := match edge with
    | .thenEdge => b.trueIsDistinct
    | .elseEdge => !b.trueIsDistinct
  if isDistinct then
    assumeDistinct s b.left b.right
  else
    s

/-- Model of `may_alias::propagate_distinct_copy` plus the custody binding copy
    for `LegacyInstruction::Alias { destination := dst, source := src }`. -/
def propagateDistinctCopy (s : State) (dst src : Name) : State :=
  if dst == src then
    s
  else
    let kept := s.distinct.filter (fun p => !(p.1 == dst) && !(p.2 == dst))
    let propagated := kept.filterMap fun p =>
      if p.1 == src then some (normalize dst p.2)
      else if p.2 == src then some (normalize dst p.1)
      else none
    { s with
      distinct := propagated ++ kept,
      bound := fun n => if n == dst then s.bound src else s.bound n }

private theorem normalize_symm (a b : Name) : normalize a b = normalize b a := by
  unfold normalize
  by_cases h1 : a ≤ b
  · by_cases h2 : b ≤ a
    · have hab : a = b := Nat.le_antisymm h1 h2
      simp [hab]
    · simp [h1, h2]
  · have h2 : b ≤ a := Nat.le_of_lt (Nat.lt_of_not_ge h1)
    simp [h1, h2]

private theorem normalize_fst_or_snd (a b : Name) :
    (normalize a b).1 = a ∧ (normalize a b).2 = b ∨
    (normalize a b).1 = b ∧ (normalize a b).2 = a := by
  unfold normalize
  split
  · exact Or.inl ⟨rfl, rfl⟩
  · exact Or.inr ⟨rfl, rfl⟩

/-! ## Exact edge refinement properties -/

/-- On the non-distinct edge (`p == q`), `refineEdge` leaves the state
    unchanged. -/
theorem refineEdge_non_distinct_noop (p q : Name) (s : State) :
    refineEdge ⟨p, q, false⟩ .thenEdge s = s ∧
    refineEdge ⟨p, q, true⟩ .elseEdge s = s := by
  simp [refineEdge]

/-- On the `p == q` edge, no pair gains a guard discharge. -/
theorem refineEdge_equal_edge_preserves_guard (p q x y : Name) (s : State) :
    dischargedByGuard (refineEdge ⟨p, q, false⟩ .thenEdge s) x y =
      dischargedByGuard s x y := by
  simp [refineEdge]

/-- The `else` edge of `if (p == q)` produces the exact same state as the
    `then` edge of `if (p != q)`. -/
theorem refineEdge_else_of_eq_matches_then_of_ne (p q : Name) (s : State) :
    refineEdge ⟨p, q, false⟩ .elseEdge s = refineEdge ⟨p, q, true⟩ .thenEdge s := by
  simp [refineEdge]

/-- On the distinct edge, `dischargedByGuard` holds for `(x, y)` iff `(x, y)`
    is the exact normalized pair `(p, q)` or was already proved distinct. -/
theorem refineEdge_refines_exact_pair_only (p q x y : Name) (s : State) :
    dischargedByGuard (refineEdge ⟨p, q, true⟩ .thenEdge s) x y = true ↔
      normalize x y = normalize p q ∨ dischargedByGuard s x y = true := by
  simp [refineEdge, assumeDistinct, dischargedByGuard]

/-- Checking `p != q` never refines an unrelated pair `(x, y)`. -/
theorem refineEdge_does_not_refine_unrelated_pair
    {p q x y : Name} {s : State}
    (hne : normalize x y ≠ normalize p q)
    (hprev : dischargedByGuard s x y = false) :
    dischargedByGuard (refineEdge ⟨p, q, true⟩ .thenEdge s) x y = false := by
  cases h : dischargedByGuard (refineEdge ⟨p, q, true⟩ .thenEdge s) x y with
  | false => rfl
  | true =>
    have hiff := (refineEdge_refines_exact_pair_only p q x y s).mp h
    cases hiff with
    | inl heq => exact absurd heq hne
    | inr hold => simp [hprev] at hold

/-- Checking `p != q` never refines `(r, p)` for a third distinct formal `r`. -/
theorem refineEdge_does_not_refine_third_formal
    {p q r : Name} {s : State}
    (hrp : r ≠ p) (hrq : r ≠ q)
    (hprev : dischargedByGuard s r p = false) :
    dischargedByGuard (refineEdge ⟨p, q, true⟩ .thenEdge s) r p = false := by
  apply refineEdge_does_not_refine_unrelated_pair _ hprev
  intro heq
  rcases normalize_fst_or_snd r p with ⟨h1, h2⟩ | ⟨h1, h2⟩ <;>
  rcases normalize_fst_or_snd p q with ⟨h3, h4⟩ | ⟨h3, h4⟩
  · have : r = p := by rw [← h1, heq, h3]
    exact hrp this
  · have : r = q := by rw [← h1, heq, h3]
    exact hrq this
  · have : r = q := by rw [← h2, heq, h4]
    exact hrq this
  · have : r = p := by rw [← h2, heq, h4]
    exact hrp this

/-! ## Rebinding and copy-reassignment invalidation -/

/-- General rebinding of `dst` drops every distinctness pair mentioning `dst`. -/
theorem rebind_drops_distinct (s : State) (dst other : Name) :
    dischargedByGuard (rebind s dst) dst other = false ∧
    dischargedByGuard (rebind s dst) other dst = false := by
  constructor
  · simp only [dischargedByGuard, rebind, decide_eq_false_iff_not, List.mem_filter,
      Bool.and_eq_true, Bool.not_eq_true', beq_eq_false_iff_ne]
    rintro ⟨_, h1, h2⟩
    rcases normalize_fst_or_snd dst other with ⟨ha, _⟩ | ⟨_, hb⟩
    · exact h1 ha
    · exact h2 hb
  · simp only [dischargedByGuard, rebind, decide_eq_false_iff_not, List.mem_filter,
      Bool.and_eq_true, Bool.not_eq_true', beq_eq_false_iff_ne]
    rintro ⟨_, h1, h2⟩
    rcases normalize_fst_or_snd other dst with ⟨_, hb⟩ | ⟨ha, _⟩
    · exact h2 hb
    · exact h1 ha

private theorem normalize_eq_pair_implies_mem_eq {a b c d : Name}
    (h : normalize a b = normalize c d) :
    (a = c ∧ b = d) ∨ (a = d ∧ b = c) := by
  rcases normalize_fst_or_snd a b with ⟨h1, h2⟩ | ⟨h1, h2⟩ <;>
  rcases normalize_fst_or_snd c d with ⟨h3, h4⟩ | ⟨h3, h4⟩
  · exact Or.inl ⟨by rw [← h1, h, h3], by rw [← h2, h, h4]⟩
  · exact Or.inr ⟨by rw [← h1, h, h3], by rw [← h2, h, h4]⟩
  · exact Or.inr ⟨by rw [← h2, h, h4], by rw [← h1, h, h3]⟩
  · exact Or.inl ⟨by rw [← h2, h, h4], by rw [← h1, h, h3]⟩

/-- Copying `dst = src` (`propagateDistinctCopy s dst src`) invalidates
    distinctness between `dst` and `src` whenever `dst ≠ src` (assuming `s`
    contains no reflexive pair `(src, src)`). -/
theorem propagateDistinctCopy_invalidates_pair
    (s : State) {dst src : Name}
    (hne : dst ≠ src)
    (hirref : (src, src) ∉ s.distinct) :
    dischargedByGuard (propagateDistinctCopy s dst src) dst src = false ∧
    dischargedByGuard (propagateDistinctCopy s dst src) src dst = false := by
  have hmem : normalize dst src ∉ (propagateDistinctCopy s dst src).distinct := by
    have hbeq : (dst == src) = false := beq_false_of_ne hne
    simp only [propagateDistinctCopy, hbeq, Bool.false_eq_true, ↓reduceIte,
      List.mem_append, List.mem_filterMap, List.mem_filter, Bool.and_eq_true,
      Bool.not_eq_true', beq_eq_false_iff_ne]
    rintro (⟨⟨a, b⟩, ⟨hab, h1, h2⟩, hmap⟩ | ⟨_, h1, h2⟩)
    · split at hmap
      · rename_i ha
        simp only [Option.some.injEq] at hmap
        have ha' : a = src := eq_of_beq ha
        rcases normalize_eq_pair_implies_mem_eq hmap with ⟨_, hbd⟩ | ⟨hds, _⟩
        · have hb' : b = src := hbd
          subst ha' hb'
          exact hirref hab
        · exact hne hds
      · split at hmap
        · rename_i ha hb
          simp only [Option.some.injEq] at hmap
          have hb' : b = src := eq_of_beq hb
          rcases normalize_eq_pair_implies_mem_eq hmap with ⟨_, had⟩ | ⟨hds, _⟩
          · have ha' : a = src := had
            subst ha' hb'
            exact hirref hab
          · exact hne hds
        · cases hmap
    · rcases normalize_fst_or_snd dst src with ⟨hnd, _⟩ | ⟨_, hnd⟩
      · exact h1 hnd
      · exact h2 hnd
  constructor
  · simp [dischargedByGuard, hmem]
  · rw [dischargedByGuard, normalize_symm]
    simp [hmem]

/-- Copying `dst = src` preserves distinctness against any third name `other`
    that was proved distinct from `src` (when `other ≠ dst`). -/
theorem propagateDistinctCopy_preserves_third_distinct
    (s : State) {dst src other : Name}
    (hne : dst ≠ src) (hod : other ≠ dst)
    (hdist : dischargedByGuard s src other = true) :
    dischargedByGuard (propagateDistinctCopy s dst src) dst other = true := by
  have hbeq : (dst == src) = false := beq_false_of_ne hne
  have hmem : normalize src other ∈ s.distinct := by
    simpa [dischargedByGuard] using hdist
  simp only [dischargedByGuard, propagateDistinctCopy, hbeq, Bool.false_eq_true, ↓reduceIte,
    decide_eq_true_eq, List.mem_append]
  apply Or.inl
  simp only [List.mem_filterMap, List.mem_filter, Bool.and_eq_true, Bool.not_eq_true',
    beq_eq_false_iff_ne]
  refine ⟨normalize src other, ⟨hmem, ?_, ?_⟩, ?_⟩
  · rcases normalize_fst_or_snd src other with ⟨h1, _⟩ | ⟨h1, _⟩
    · rw [h1]; exact Ne.symm hne
    · rw [h1]; exact hod
  · rcases normalize_fst_or_snd src other with ⟨_, h2⟩ | ⟨_, h2⟩
    · rw [h2]; exact hod
    · rw [h2]; exact Ne.symm hne
  · rcases normalize_fst_or_snd src other with ⟨h1, h2⟩ | ⟨h1, h2⟩
    · simp [h1, h2]
    · by_cases hso : src = other
      · rw [h1, h2, hso]; simp
      · have hne_os : (other == src) = false := beq_false_of_ne (Ne.symm hso)
        simp [h1, h2, hne_os]

/-- Joining the two arms of `if (p != q)` drops the branch-local distinctness
    fact unless `(p, q)` was already distinct before the branch. -/
theorem join_after_branch_drops_local_distinct (p q : Name) (s : State) :
    dischargedByGuard
      (join (refineEdge ⟨p, q, true⟩ .thenEdge s) (refineEdge ⟨p, q, true⟩ .elseEdge s))
      p q = dischargedByGuard s p q := by
  simp only [join, refineEdge, assumeDistinct, dischargedByGuard, Bool.not_true,
    Bool.false_eq_true, ↓reduceIte, List.mem_filter, List.mem_cons, decide_eq_true_eq]
  cases h : decide (normalize p q ∈ s.distinct) with
  | true =>
    have hm : normalize p q ∈ s.distinct := of_decide_eq_true h
    simp [hm]
  | false =>
    have hm : normalize p q ∉ s.distinct := of_decide_eq_false h
    simp [hm]

/-! ## End-to-end conformance scenarios -/

/-- A caller-held formal parameter: settled to its own entry site, `bodyMade = false`. -/
def formalBinding (entrySite : Site) : Binding :=
  { site := some entrySite, bodyMade := false, live := true }

/-- Concrete three-formal environment (`p = 0`, `q = 1`, `r = 2`), all pointing
    to the same record tag `0`, with distinct caller-held entry sites. -/
def threeFormalClasses : Classes :=
  { pointed := fun n => if n ≤ 2 then [.record 0] else [] }

def threeFormalState : State :=
  { released := [],
    distinct := [],
    bound := fun n => if n ≤ 2 then some (formalBinding n) else none }

/-- Negative control 1: unguarded `q_free(p); q_free(q);` refuses `q`. -/
theorem unguarded_release_pair_refuses :
    refuses threeFormalClasses (recordRelease threeFormalState 0) 1 = true := by
  decide

/-- Negative control 2: releasing both on the `p == q` edge
    (`if (p == q) { q_free(p); q_free(q); }`) refuses `q`. -/
theorem equal_edge_release_pair_refuses :
    refuses threeFormalClasses
      (recordRelease (refineEdge ⟨0, 1, false⟩ .thenEdge threeFormalState) 0) 1 = true := by
  decide

/-- Negative control 3: checking `p != q` does not refine an unrelated third
    formal `r` (`if (p != q) { q_free(p); q_free(r); }`). -/
theorem unrelated_third_formal_refuses :
    refuses threeFormalClasses
      (recordRelease (refineEdge ⟨0, 1, true⟩ .thenEdge threeFormalState) 0) 2 = true := by
  decide

/-- Negative control 4: reassigning `q = p;` after `if (p != q)` invalidates
    distinctness (`q_free(p); q_free(q);` refuses `q`). -/
theorem reassigned_copy_after_guard_refuses :
    let s1 := refineEdge ⟨0, 1, true⟩ .thenEdge threeFormalState
    let s2 := propagateDistinctCopy s1 1 0
    refuses threeFormalClasses (recordRelease s2 0) 1 = true := by
  decide

/-- Negative control 5: reassigning `q = r;` after `if (p != q)` invalidates
    distinctness (`q_free(p); q_free(q);` refuses `q`). -/
theorem reassigned_third_after_guard_refuses :
    let s1 := refineEdge ⟨0, 1, true⟩ .thenEdge threeFormalState
    let s2 := propagateDistinctCopy s1 1 2
    refuses threeFormalClasses (recordRelease s2 0) 1 = true := by
  decide

/-- Positive control 1: `if (p != q) { q_free(p); q_free(q); } else { q_free(p); }`
    admits both arms. -/
theorem guarded_ne_release_pair_admits :
    let thenState := refineEdge ⟨0, 1, true⟩ .thenEdge threeFormalState
    let elseState := refineEdge ⟨0, 1, true⟩ .elseEdge threeFormalState
    refuses threeFormalClasses thenState 0 = false ∧
    refuses threeFormalClasses (recordRelease thenState 0) 1 = false ∧
    refuses threeFormalClasses elseState 0 = false := by
  decide

/-- Positive control 2: `if (p == q) { q_free(p); } else { q_free(p); q_free(q); }`
    admits both arms. -/
theorem guarded_eq_else_release_pair_admits :
    let thenState := refineEdge ⟨0, 1, false⟩ .thenEdge threeFormalState
    let elseState := refineEdge ⟨0, 1, false⟩ .elseEdge threeFormalState
    refuses threeFormalClasses thenState 0 = false ∧
    refuses threeFormalClasses elseState 0 = false ∧
    refuses threeFormalClasses (recordRelease elseState 0) 1 = false := by
  decide

end QCore.MayAliasRefinementResiduals
