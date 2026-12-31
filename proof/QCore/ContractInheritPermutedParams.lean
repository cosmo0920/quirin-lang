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

import QCore.ContractInherit

namespace QCore.ContractInheritPermutedParams

open QCore.ContractInherit

/-! Lean 4 parity for card `CONTRACT-INHERIT-PERMUTED-PARAMETER-NAMES` (`QI021`).

`qcore_contract::contract_inclusion::check_no_permuted_parameter_names` refuses
any inheriting child declaration whose parameter at index `i` carries the name
of a parent parameter at a different index `j ≠ i`.

This module models the non-permutation guard alongside `rename_clauses`
(`renameClauses`) and proves:

* `hasPermutedParamName_eq_false_iff`: the executable guard equals `false` iff
  `NoPermutedParamNames P C` (`∀ i j, C[i] = P[j] → i = j`);
* `renameWord_injective_on_parent_params`: `renameWord P C` is injective on
  parent parameter names;
* `renameWord_never_maps_to_other_parent_index`: under `NoPermutedParamNames`,
  `renameWord P C` never maps a parent parameter name at index `i` to a
  different parent parameter's index `j ≠ i`;
* `renameClauses_injective_on_parent_param_clauses` and
  `renameClauses_never_maps_parent_param_to_other_index`: the corresponding
  injectivity and non-reindexing theorems lifted to `renameClauses`;
* `same_names_admitted` and `fresh_names_admitted`: keeping the same names at
  the same positions or renaming to fresh names are always admitted;
* `swap_refused` and `cyclic3_refused`: 2-parameter swap and 3-parameter cyclic
  permutation of parameter names are refused.

Correspondence with the Rust implementation is maintained by review; it is not
an extraction theorem (constraint 28). -/

/-- The non-permutation guard: no child parameter at index `i` carries the
name of a parent parameter at a different index `j ≠ i`. -/
def NoPermutedParamNames (P C : List Word) : Prop :=
  ∀ (i j : Nat) (hi : i < C.length) (hj : j < P.length),
    C[i] = P[j] → i = j

/-- Executable check matching `check_no_permuted_parameter_names` in
`crates/qcore-contract/src/contract_inclusion.rs`. -/
def hasPermutedParamName (P C : List Word) : Bool :=
  (List.range C.length).any fun i =>
    (List.range P.length).any fun j =>
      match C[i]?, P[j]? with
      | some c, some p => decide (c = p ∧ i ≠ j)
      | _, _ => false

/-- Clause-list renaming matching `rename_clauses` in
`crates/qcore-contract/src/contract_inclusion.rs`. -/
def renameClauses (P C : List Word) (cls : List Clause) : List Clause :=
  cls.map (renameClause P C)

/-- Guarded clause-list renaming: refuses with `none` when any child parameter
carries a parent parameter's name at another index. -/
def guardedRenameClauses (P C : List Word) (cls : List Clause) : Option (List Clause) :=
  if hasPermutedParamName P C then none
  else some (renameClauses P C cls)

theorem hasPermutedParamName_eq_false_iff (P C : List Word) :
    hasPermutedParamName P C = false ↔ NoPermutedParamNames P C := by
  unfold hasPermutedParamName NoPermutedParamNames
  simp only [List.any_eq_false, List.mem_range, Bool.not_eq_true]
  constructor
  · intro h i j hi hj heq
    have hij := h i hi j hj
    rw [List.getElem?_eq_getElem hi, List.getElem?_eq_getElem hj] at hij
    simp only [decide_eq_false_iff_not, not_and, Classical.not_not] at hij
    exact hij heq
  · intro h i hi j hj
    rw [List.getElem?_eq_getElem hi, List.getElem?_eq_getElem hj]
    simp only [decide_eq_false_iff_not, not_and, Classical.not_not]
    exact h i j hi hj

theorem renameWord_at_parent_index {P C : List Word} (hP : P.Nodup)
    (hlen : P.length = C.length) {i : Nat} (hi : i < P.length) :
    renameWord P C P[i] = C[i]'(hlen ▸ hi) := by
  unfold renameWord
  rw [indexOf?_nodup hP hi]
  have hiC : i < C.length := hlen ▸ hi
  simp [List.getD, hiC]

/-- `renameWord P C` is injective on parent parameter names when child parameter
names are distinct and have the same length as `P`. -/
theorem renameWord_injective_on_parent_params {P C : List Word}
    (hC : C.Nodup) (hlen : P.length = C.length)
    {w₁ w₂ : Word} (hw₁ : w₁ ∈ P) (hw₂ : w₂ ∈ P)
    (heq : renameWord P C w₁ = renameWord P C w₂) : w₁ = w₂ := by
  cases h1 : indexOf? P w₁ with
  | none => exact absurd hw₁ (indexOf?_none.mp h1)
  | some i =>
    cases h2 : indexOf? P w₂ with
    | none => exact absurd hw₂ (indexOf?_none.mp h2)
    | some j =>
      obtain ⟨hi, hget1⟩ := indexOf?_some h1
      obtain ⟨hj, hget2⟩ := indexOf?_some h2
      have hiC : i < C.length := hlen ▸ hi
      have hjC : j < C.length := hlen ▸ hj
      unfold renameWord at heq
      rw [h1, h2] at heq
      simp [List.getD, hiC, hjC] at heq
      have hij : i = j := by
        have h1' := indexOf?_nodup hC hiC
        have h2' := indexOf?_nodup hC hjC
        rw [heq] at h1'
        rw [h1'] at h2'
        exact Option.some.inj h2'
      subst hij
      rw [← hget1, ← hget2]

/-- Under the non-permutation guard, `renameWord P C` never maps a parent
parameter name at index `i` to a different parent parameter's index `j ≠ i`. -/
theorem renameWord_never_maps_to_other_parent_index {P C : List Word}
    (hlen : P.length = C.length) (hguard : NoPermutedParamNames P C)
    {w : Word} {i j : Nat}
    (hi : indexOf? P w = some i)
    (hj : indexOf? P (renameWord P C w) = some j) : i = j := by
  obtain ⟨hiP, _⟩ := indexOf?_some hi
  obtain ⟨hjP, hgetj⟩ := indexOf?_some hj
  have hiC : i < C.length := hlen ▸ hiP
  unfold renameWord at hgetj
  rw [hi] at hgetj
  simp [List.getD, hiC] at hgetj
  exact hguard i j hiC hjP hgetj.symm

/-- Specialized to `P[i]`: if `renameWord P C P[i] = P[j]`, then `i = j`. -/
theorem renameWord_never_maps_to_other_parent_param {P C : List Word}
    (hP : P.Nodup) (hlen : P.length = C.length) (hguard : NoPermutedParamNames P C)
    {i j : Nat} (hi : i < P.length) (hj : j < P.length)
    (heq : renameWord P C P[i] = P[j]) : i = j := by
  rw [renameWord_at_parent_index hP hlen hi] at heq
  exact hguard i j (hlen ▸ hi) hj heq

/-- Lift injectivity on parent parameter words to a word list. -/
theorem map_renameWord_injective_on_parent_params {P C : List Word}
    (hC : C.Nodup) (hlen : P.length = C.length) :
    ∀ {ws₁ ws₂ : List Word},
      (∀ w ∈ ws₁, w ∈ P) → (∀ w ∈ ws₂, w ∈ P) →
      ws₁.map (renameWord P C) = ws₂.map (renameWord P C) → ws₁ = ws₂
  | [], [], _, _, _ => rfl
  | [], _ :: _, _, _, h => by cases h
  | _ :: _, [], _, _, h => by cases h
  | x :: xs, y :: ys, h1, h2, h => by
    simp only [List.map_cons, List.cons.injEq] at h
    have hxy := renameWord_injective_on_parent_params hC hlen
      (h1 x List.mem_cons_self) (h2 y List.mem_cons_self) h.1
    have hxs := map_renameWord_injective_on_parent_params hC hlen
      (fun w hw => h1 w (List.mem_cons_of_mem x hw))
      (fun w hw => h2 w (List.mem_cons_of_mem y hw)) h.2
    rw [hxy, hxs]

/-- `renameClauses P C` is injective on clauses whose body words are parent
parameter names. -/
theorem renameClauses_injective_on_parent_param_clauses {P C : List Word}
    (hC : C.Nodup) (hlen : P.length = C.length) :
    ∀ {cls₁ cls₂ : List Clause},
      (∀ cl ∈ cls₁, ∀ w ∈ cl.body, w ∈ P) →
      (∀ cl ∈ cls₂, ∀ w ∈ cl.body, w ∈ P) →
      renameClauses P C cls₁ = renameClauses P C cls₂ → cls₁ = cls₂
  | [], [], _, _, _ => rfl
  | [], _ :: _, _, _, h => by cases h
  | _ :: _, [], _, _, h => by cases h
  | c₁ :: cs₁, c₂ :: cs₂, h1, h2, h => by
    unfold renameClauses at h
    simp only [List.map_cons, List.cons.injEq] at h
    have hcl : c₁ = c₂ := by
      cases c₁ with | mk intro₁ body₁ =>
      cases c₂ with | mk intro₂ body₂ =>
      unfold renameClause at h
      simp only [Clause.mk.injEq] at h
      have hbody : body₁ = body₂ := map_renameWord_injective_on_parent_params hC hlen
        (h1 ⟨intro₁, body₁⟩ List.mem_cons_self)
        (h2 ⟨intro₂, body₂⟩ List.mem_cons_self) h.1.2
      rw [h.1.1, hbody]
    have hcs := renameClauses_injective_on_parent_param_clauses hC hlen
      (fun cl hmem => h1 cl (List.mem_cons_of_mem c₁ hmem))
      (fun cl hmem => h2 cl (List.mem_cons_of_mem c₂ hmem)) h.2
    rw [hcl, hcs]

/-- Under `NoPermutedParamNames P C`, `renameClauses P C` never maps any parent
parameter word at any clause position to a different parent parameter's index. -/
theorem renameClauses_never_maps_parent_param_to_other_index {P C : List Word}
    (hlen : P.length = C.length) (hguard : NoPermutedParamNames P C)
    {cls : List Clause} {cIdx k i j : Nat}
    (hc : cIdx < cls.length)
    (hk : k < cls[cIdx].body.length)
    (hi : indexOf? P cls[cIdx].body[k] = some i)
    (hj : indexOf? P
      (((renameClauses P C cls)[cIdx]'(by simp [renameClauses, hc])).body[k]'(by
        simp [renameClauses, renameClause, hk])) = some j) :
    i = j := by
  simp only [renameClauses, renameClause, List.getElem_map] at hj
  exact renameWord_never_maps_to_other_parent_index hlen hguard hi hj

/-- When `guardedRenameClauses` succeeds, the non-permutation guard holds, the
result is `renameClauses P C cls`, and no parent parameter word is mapped to a
different parent parameter's index. -/
theorem guardedRenameClauses_sound {P C : List Word} {cls out : List Clause}
    (hlen : P.length = C.length)
    (h : guardedRenameClauses P C cls = some out) :
    NoPermutedParamNames P C ∧
    out = renameClauses P C cls ∧
    ∀ (w : Word) (i j : Nat),
      indexOf? P w = some i →
      indexOf? P (renameWord P C w) = some j →
      i = j := by
  unfold guardedRenameClauses at h
  cases hchk : hasPermutedParamName P C with
  | true => simp [hchk] at h
  | false =>
    simp [hchk] at h
    have hguard := (hasPermutedParamName_eq_false_iff P C).mp hchk
    refine ⟨hguard, h.symm, ?_⟩
    intro w i j hi hj
    exact renameWord_never_maps_to_other_parent_index hlen hguard hi hj

/-- Keeping the same parameter names at the same positions is always admitted
when parent parameter names are distinct. -/
theorem same_names_admitted {P : List Word} (hP : P.Nodup) :
    hasPermutedParamName P P = false := by
  rw [hasPermutedParamName_eq_false_iff]
  intro i j hi hj heq
  have h1 := indexOf?_nodup hP hi
  have h2 := indexOf?_nodup hP hj
  rw [heq] at h1
  rw [h1] at h2
  exact Option.some.inj h2

/-- Renaming to fresh parameter names (none occurring in the parent's parameter
list) is always admitted. -/
theorem fresh_names_admitted {P C : List Word} (hfresh : ∀ c ∈ C, c ∉ P) :
    hasPermutedParamName P C = false := by
  rw [hasPermutedParamName_eq_false_iff]
  intro i j hi hj heq
  have hmemC : C[i] ∈ C := List.getElem_mem hi
  have hmemP : C[i] ∈ P := heq ▸ List.getElem_mem hj
  exact absurd hmemP (hfresh C[i] hmemC)

/-- Negative control: swapping two parameter names (`[a, b]` vs `[b, a]`) is
refused. -/
theorem swap_refused {a b : Word} :
    hasPermutedParamName [a, b] [b, a] = true := by
  cases h : hasPermutedParamName [a, b] [b, a] with
  | true => rfl
  | false =>
    have hguard := (hasPermutedParamName_eq_false_iff [a, b] [b, a]).mp h
    have h01 := hguard 0 1 (by simp) (by simp) rfl
    exact absurd h01 (by decide)

/-- Negative control: a cyclic 3-parameter permutation (`[a, b, c]` vs
`[b, c, a]`) is refused. -/
theorem cyclic3_refused {a b c : Word} :
    hasPermutedParamName [a, b, c] [b, c, a] = true := by
  cases h : hasPermutedParamName [a, b, c] [b, c, a] with
  | true => rfl
  | false =>
    have hguard := (hasPermutedParamName_eq_false_iff [a, b, c] [b, c, a]).mp h
    have h01 := hguard 0 1 (by simp) (by simp) rfl
    exact absurd h01 (by decide)

end QCore.ContractInheritPermutedParams
