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

import QCore.ReturnFamilyConditionalConstant

/-!
# Token-position pruning of unevaluated constant-conditional arms (card RETURN-FAMILY-UNTAKEN-ARM-DIRECT-BASES)

Rule 74z (`QCore.ReturnFamilyConditionalConstant`) pruned only rule 74x's
`conditional_roots` bases of an arm a constant condition never evaluates,
leaving Family S's direct tests (`p->n`, `p[i]`, `*p`), rules 74r/74t/74w/74y
walks, and may-bind refusal reading every root of both arms. So
`return 0 ? p->n : q->n;` and `return (0 ? p->next : q)->n;` with a null
local `p` remained `Unknown` (`unknown_alias:p`), while `if (0) return p->n;`
is `Safe`.

This module formalizes token-position pruning (`untaken_conditional_positions`
and the `if untaken[index]` skip in `scalar_read` of `legacy_return_family.rs`):

* **Token-positioned expression tree (`Node`).** Every identifier occurrence
  `Occ` carries its token position, name, whether direct/walk tests make it a
  base (`oldBase`) or `->` root (`oldArrow`), whether it is a may-bind root
  (`mayBind`), and whether it raises a walk or may-bind refusal (`refuses`).
  Conditionals carry a rule 74z condition `Expr` evaluated by `decideCond`.
* **Exactness of pruning.** `markUntaken` mirrors `mark_untaken_in_span`:
  under `decideCond c = some true`, every occurrence in the false arm is
  marked untaken; under `some false`, every occurrence in the true arm is
  marked untaken; under `none`, neither arm is marked and recursion continues
  into all three sub-spans.
* **Key parity theorems:**
  1. `keptOccs_eq_evalOccs`: pruning keeps **exactly** the occurrences on
     evaluated paths (C11 6.5.15p4).
  2. `droppedOccs_eq_untakenOccs` and `every_dropped_base_is_unevaluated`:
     every dropped occurrence (and every dropped base / `->` root) lies
     strictly inside an unevaluated arm of a decided conditional.
  3. `undecided_keeps_all_occs` and `undecided_keeps_every_refusal`: whenever
     no condition is decided by rule 74z, zero occurrences are dropped and no
     refusal is lost (fail-closed).
  4. `no_evaluated_base_is_dropped`, `no_evaluated_arrow_is_dropped`, and
     `no_evaluated_refusal_is_lost`: no base, `->` root, or refusal (including
     may-bind refusal) on an evaluated arm, condition, or outside conditionals
     is ever lost.
  5. `syntactic_refusal_preserved`: syntactic refusals (calls, assignments,
     commas, unary `&`, unclassified 74x arms) are never pruned.
  6. `only_untaken_obligations_discharged`: if the pruned read admits and
     every occurrence strictly inside an unevaluated arm would discharge, then
     the unpruned read admits too.
-/

namespace QCore.ReturnFamilyUntakenArmDirectBases

open QCore.ReturnFamilyConditionalConstant (Expr decideCond)
open QCore.ReturnFamilyUntrackedConditionalAccess (admits)

/-! ## Token-positioned occurrences and expression tree -/

/-- A positioned identifier occurrence in a Family S return expression. -/
structure Occ where
  pos : Nat
  name : String
  /-- Direct test or 74r/74t/74w/74y walk reads this occurrence as a base. -/
  oldBase : Bool
  /-- Direct test or 74t/74w walk reads this occurrence as a `->` root. -/
  oldArrow : Bool
  /-- This occurrence is a may-bind root (not untracked, not declared scalar). -/
  mayBind : Bool
  /-- This occurrence raises a walk refusal (unclassified 74w/74y) or a
  may-bind refusal (conditional position or non-single dereference). -/
  refuses : Bool
  deriving DecidableEq, Repr

/-- An expression tree with token-positioned occurrences and conditionals
whose conditions are decided by rule 74z's `decideCond`. -/
inductive Node where
  | occ (o : Occ)
  | cond (c : Expr) (condNode : Node) (t : Node) (f : Node)
  | seq (children : List Node)
  deriving Repr

/-- All occurrences in a node (both arms of every conditional), matching the
pre-card scan of direct tests, 74r/74t/74w/74y walks, and may-bind refusal. -/
def allOccs : Node → List Occ
  | .occ o => [o]
  | .cond _ cn t f => allOccs cn ++ allOccs t ++ allOccs f
  | .seq cs => allOccsList cs
where
  allOccsList : List Node → List Occ
    | [] => []
    | c :: cs => allOccs c ++ allOccsList cs

/-- Occurrences that C11 6.5.15p4 may evaluate: the condition is always
evaluated; a decided condition evaluates only its selected arm; an undecided
condition may evaluate either arm. -/
def evalOccs : Node → List Occ
  | .occ o => [o]
  | .cond c cn t f =>
    match decideCond c with
    | some true => evalOccs cn ++ evalOccs t
    | some false => evalOccs cn ++ evalOccs f
    | none => evalOccs cn ++ evalOccs t ++ evalOccs f
  | .seq cs => evalOccsList cs
where
  evalOccsList : List Node → List Occ
    | [] => []
    | c :: cs => evalOccs c ++ evalOccsList cs

/-- Occurrences lying strictly inside an unevaluated arm of a conditional whose
condition rule 74z decides. -/
def untakenOccs : Node → List Occ
  | .occ _ => []
  | .cond c cn t f =>
    match decideCond c with
    | some true => untakenOccs cn ++ untakenOccs t ++ allOccs f
    | some false => untakenOccs cn ++ allOccs t ++ untakenOccs f
    | none => untakenOccs cn ++ untakenOccs t ++ untakenOccs f
  | .seq cs => untakenOccsList cs
where
  untakenOccsList : List Node → List Occ
    | [] => []
    | c :: cs => untakenOccs c ++ untakenOccsList cs

/-- Token-position marking (`mark_untaken_in_span` in `legacy_return_family.rs`):
pairs each occurrence with `true` iff it is marked untaken. -/
def markUntaken : Node → List (Occ × Bool)
  | .occ o => [(o, false)]
  | .cond c cn t f =>
    match decideCond c with
    | some true => markUntaken cn ++ markUntaken t ++ (allOccs f).map (fun o => (o, true))
    | some false => markUntaken cn ++ (allOccs t).map (fun o => (o, true)) ++ markUntaken f
    | none => markUntaken cn ++ markUntaken t ++ markUntaken f
  | .seq cs => markUntakenList cs
where
  markUntakenList : List Node → List (Occ × Bool)
    | [] => []
    | c :: cs => markUntaken c ++ markUntakenList cs

/-- True when no conditional in the node is decided by rule 74z. -/
def allUndecided : Node → Bool
  | .occ _ => true
  | .cond c cn t f => (decideCond c).isNone && allUndecided cn && allUndecided t && allUndecided f
  | .seq cs => allUndecidedList cs
where
  allUndecidedList : List Node → Bool
    | [] => true
    | c :: cs => allUndecided c && allUndecidedList cs

/-- Occurrences kept after skipping `untaken[index]`. -/
def keptOccs (n : Node) : List Occ :=
  (markUntaken n).filterMap (fun (o, u) => if u then none else some o)

/-- Occurrences dropped by skipping `untaken[index]`. -/
def droppedOccs (n : Node) : List Occ :=
  (markUntaken n).filterMap (fun (o, u) => if u then some o else none)

/-! ## FilterMap helpers -/

private theorem filterMap_append {α β : Type} (f : α → Option β) (xs ys : List α) :
    (xs ++ ys).filterMap f = xs.filterMap f ++ ys.filterMap f := by
  induction xs with
  | nil => rfl
  | cons x xs ih =>
    simp only [List.cons_append, List.filterMap_cons]
    cases f x <;> simp [ih]

private theorem filterMap_map_true_kept (xs : List Occ) :
    (xs.map (fun o => (o, true))).filterMap (fun (o, u) => if u then none else some o) = [] := by
  induction xs with
  | nil => rfl
  | cons x xs ih => simp [ih]

private theorem filterMap_map_true_dropped (xs : List Occ) :
    (xs.map (fun o => (o, true))).filterMap (fun (o, u) => if u then some o else none) = xs := by
  induction xs with
  | nil => rfl
  | cons x xs ih => simp [ih]

/-! ## Core parity theorems -/

/-- Token-position pruning keeps **exactly** the occurrences on evaluated
paths (C11 6.5.15p4). -/
theorem keptOccs_eq_evalOccs (n : Node) : keptOccs n = evalOccs n := by
  unfold keptOccs
  match n with
  | .occ o => rfl
  | .cond c cn t f =>
    simp only [markUntaken, evalOccs]
    cases hc : decideCond c with
    | none =>
      simp only [filterMap_append]
      rw [← keptOccs, ← keptOccs, ← keptOccs,
          keptOccs_eq_evalOccs cn, keptOccs_eq_evalOccs t, keptOccs_eq_evalOccs f]
    | some b =>
      cases b with
      | true =>
        simp only [filterMap_append, filterMap_map_true_kept, List.append_nil]
        rw [← keptOccs, ← keptOccs, keptOccs_eq_evalOccs cn, keptOccs_eq_evalOccs t]
      | false =>
        simp only [filterMap_append, filterMap_map_true_kept, List.append_nil]
        rw [← keptOccs, ← keptOccs, keptOccs_eq_evalOccs cn, keptOccs_eq_evalOccs f]
  | .seq cs =>
    simp only [markUntaken, evalOccs]
    exact keptList_eq_evalList cs
where
  keptList_eq_evalList : (cs : List Node) →
      (markUntaken.markUntakenList cs).filterMap (fun (o, u) => if u then none else some o) =
      evalOccs.evalOccsList cs
    | [] => rfl
    | c :: cs => by
      simp only [markUntaken.markUntakenList, evalOccs.evalOccsList, filterMap_append]
      rw [← keptOccs, keptOccs_eq_evalOccs c, keptList_eq_evalList cs]

/-- Token-position pruning drops **exactly** the occurrences strictly inside an
unevaluated arm of a decided conditional. -/
theorem droppedOccs_eq_untakenOccs (n : Node) : droppedOccs n = untakenOccs n := by
  unfold droppedOccs
  match n with
  | .occ o => rfl
  | .cond c cn t f =>
    simp only [markUntaken, untakenOccs]
    cases hc : decideCond c with
    | none =>
      simp only [filterMap_append]
      rw [← droppedOccs, ← droppedOccs, ← droppedOccs,
          droppedOccs_eq_untakenOccs cn, droppedOccs_eq_untakenOccs t, droppedOccs_eq_untakenOccs f]
    | some b =>
      cases b with
      | true =>
        simp only [filterMap_append, filterMap_map_true_dropped]
        rw [← droppedOccs, ← droppedOccs,
            droppedOccs_eq_untakenOccs cn, droppedOccs_eq_untakenOccs t]
      | false =>
        simp only [filterMap_append, filterMap_map_true_dropped]
        rw [← droppedOccs, ← droppedOccs,
            droppedOccs_eq_untakenOccs cn, droppedOccs_eq_untakenOccs f]
  | .seq cs =>
    simp only [markUntaken, untakenOccs]
    exact droppedList_eq_untakenList cs
where
  droppedList_eq_untakenList : (cs : List Node) →
      (markUntaken.markUntakenList cs).filterMap (fun (o, u) => if u then some o else none) =
      untakenOccs.untakenOccsList cs
    | [] => rfl
    | c :: cs => by
      simp only [markUntaken.markUntakenList, untakenOccs.untakenOccsList, filterMap_append]
      rw [← droppedOccs, droppedOccs_eq_untakenOccs c, droppedList_eq_untakenList cs]

/-- Every occurrence in `allOccs n` is either evaluated (`evalOccs n`) or
strictly inside an unevaluated arm (`untakenOccs n`). -/
theorem allOccs_mem_eval_or_untaken (n : Node) (o : Occ) (h : o ∈ allOccs n) :
    o ∈ evalOccs n ∨ o ∈ untakenOccs n := by
  match n with
  | .occ o' =>
    simp only [allOccs, evalOccs] at h ⊢
    exact Or.inl h
  | .cond c cn t f =>
    simp only [allOccs, List.mem_append] at h
    simp only [evalOccs, untakenOccs]
    cases hc : decideCond c with
    | none =>
      simp only [List.mem_append]
      rcases h with (hcn | ht) | hf
      · rcases allOccs_mem_eval_or_untaken cn o hcn with h1 | h2
        · exact Or.inl (Or.inl (Or.inl h1))
        · exact Or.inr (Or.inl (Or.inl h2))
      · rcases allOccs_mem_eval_or_untaken t o ht with h1 | h2
        · exact Or.inl (Or.inl (Or.inr h1))
        · exact Or.inr (Or.inl (Or.inr h2))
      · rcases allOccs_mem_eval_or_untaken f o hf with h1 | h2
        · exact Or.inl (Or.inr h1)
        · exact Or.inr (Or.inr h2)
    | some b =>
      cases b with
      | true =>
        simp only [List.mem_append]
        rcases h with (hcn | ht) | hf
        · rcases allOccs_mem_eval_or_untaken cn o hcn with h1 | h2
          · exact Or.inl (Or.inl h1)
          · exact Or.inr (Or.inl (Or.inl h2))
        · rcases allOccs_mem_eval_or_untaken t o ht with h1 | h2
          · exact Or.inl (Or.inr h1)
          · exact Or.inr (Or.inl (Or.inr h2))
        · exact Or.inr (Or.inr hf)
      | false =>
        simp only [List.mem_append]
        rcases h with (hcn | ht) | hf
        · rcases allOccs_mem_eval_or_untaken cn o hcn with h1 | h2
          · exact Or.inl (Or.inl h1)
          · exact Or.inr (Or.inl (Or.inl h2))
        · exact Or.inr (Or.inl (Or.inr ht))
        · rcases allOccs_mem_eval_or_untaken f o hf with h1 | h2
          · exact Or.inl (Or.inr h1)
          · exact Or.inr (Or.inr h2)
  | .seq cs =>
    simp only [allOccs, evalOccs, untakenOccs] at h ⊢
    exact list_mem_eval_or_untaken cs o h
where
  list_mem_eval_or_untaken : (cs : List Node) → (o : Occ) →
      o ∈ allOccs.allOccsList cs →
      o ∈ evalOccs.evalOccsList cs ∨ o ∈ untakenOccs.untakenOccsList cs
    | [], _, h => by simp [allOccs.allOccsList] at h
    | c :: cs, o, h => by
      simp only [allOccs.allOccsList, evalOccs.evalOccsList, untakenOccs.untakenOccsList,
        List.mem_append] at h ⊢
      rcases h with hc | hcs
      · rcases allOccs_mem_eval_or_untaken c o hc with h1 | h2
        · exact Or.inl (Or.inl h1)
        · exact Or.inr (Or.inl h2)
      · rcases list_mem_eval_or_untaken cs o hcs with h1 | h2
        · exact Or.inl (Or.inr h1)
        · exact Or.inr (Or.inr h2)

/-- Every dropped base lies strictly inside an unevaluated arm of a decided
conditional. -/
theorem every_dropped_base_is_unevaluated (n : Node) (o : Occ)
    (hd : o ∈ droppedOccs n) : o ∈ untakenOccs n := by
  rw [droppedOccs_eq_untakenOccs] at hd
  exact hd

/-- Every occurrence on an evaluated path is kept. -/
theorem every_evaluated_occ_is_kept (n : Node) (o : Occ)
    (he : o ∈ evalOccs n) : o ∈ keptOccs n := by
  rw [keptOccs_eq_evalOccs]
  exact he

/-- When no condition is decided by rule 74z, pruning keeps every occurrence
and drops nothing (strict fail-closed preservation). -/
theorem undecided_keeps_all_occs (n : Node) (hu : allUndecided n = true) :
    keptOccs n = allOccs n ∧ droppedOccs n = [] := by
  rw [keptOccs_eq_evalOccs, droppedOccs_eq_untakenOccs]
  exact undecided_eval_and_untaken n hu
where
  undecided_eval_and_untaken : (n : Node) → allUndecided n = true →
      evalOccs n = allOccs n ∧ untakenOccs n = []
    | .occ _, _ => ⟨rfl, rfl⟩
    | .cond c cn t f, hu => by
      simp only [allUndecided, Bool.and_eq_true] at hu
      obtain ⟨⟨⟨hc, hcn⟩, ht⟩, hf⟩ := hu
      cases hdc : decideCond c with
      | some _ => simp [hdc] at hc
      | none =>
        have ihcn := undecided_eval_and_untaken cn hcn
        have iht := undecided_eval_and_untaken t ht
        have ihf := undecided_eval_and_untaken f hf
        simp [evalOccs, untakenOccs, allOccs, hdc, ihcn.1, ihcn.2, iht.1, iht.2, ihf.1, ihf.2]
    | .seq cs, hu => by
      simp only [allUndecided, evalOccs, untakenOccs, allOccs] at hu ⊢
      exact undecided_list cs hu
  undecided_list : (cs : List Node) → allUndecided.allUndecidedList cs = true →
      evalOccs.evalOccsList cs = allOccs.allOccsList cs ∧ untakenOccs.untakenOccsList cs = []
    | [], _ => ⟨rfl, rfl⟩
    | c :: cs, hu => by
      simp only [allUndecided.allUndecidedList, Bool.and_eq_true] at hu
      have ihc := undecided_eval_and_untaken c hu.1
      have ihcs := undecided_list cs hu.2
      simp [evalOccs.evalOccsList, untakenOccs.untakenOccsList, allOccs.allOccsList,
            ihc.1, ihc.2, ihcs.1, ihcs.2]

/-! ## Bases, `->` roots, and refusal preservation -/

/-- The unpruned direct/walk/may-bind read over all occurrences. -/
def unprunedScalarRead (synRefuse : Bool) (n : Node) : Option (List String × List String) :=
  let occs := allOccs n
  if synRefuse || occs.any (·.refuses) then none
  else some ((occs.filter (·.oldBase)).map (·.name),
    (occs.filter (·.oldArrow)).map (·.name))

/-- The pruned direct/walk/may-bind read skipping `untaken[index]`. -/
def prunedScalarRead (synRefuse : Bool) (n : Node) : Option (List String × List String) :=
  let occs := keptOccs n
  if synRefuse || occs.any (·.refuses) then none
  else some ((occs.filter (·.oldBase)).map (·.name),
    (occs.filter (·.oldArrow)).map (·.name))

/-- No base on an evaluated arm (or condition, or outside conditionals) is
ever dropped. -/
theorem no_evaluated_base_is_dropped (n : Node) (o : Occ)
    (he : o ∈ evalOccs n) (hb : o.oldBase = true) :
    o ∈ (keptOccs n).filter (·.oldBase) := by
  rw [List.mem_filter]
  exact ⟨every_evaluated_occ_is_kept n o he, hb⟩

/-- No `->` root on an evaluated arm is ever dropped. -/
theorem no_evaluated_arrow_is_dropped (n : Node) (o : Occ)
    (he : o ∈ evalOccs n) (ha : o.oldArrow = true) :
    o ∈ (keptOccs n).filter (·.oldArrow) := by
  rw [List.mem_filter]
  exact ⟨every_evaluated_occ_is_kept n o he, ha⟩

/-- No refusal (including may-bind refusal and unclassified walk refusal) on an
evaluated arm, condition, or outside conditionals is ever lost. -/
theorem no_evaluated_refusal_is_lost (synRefuse : Bool) (n : Node) (o : Occ)
    (he : o ∈ evalOccs n) (hr : o.refuses = true) :
    prunedScalarRead synRefuse n = none := by
  unfold prunedScalarRead
  have hany : (keptOccs n).any (·.refuses) = true := by
    rw [List.any_eq_true]
    exact ⟨o, every_evaluated_occ_is_kept n o he, hr⟩
  simp [hany]

/-- When no condition is decided by rule 74z, the pruned read is identical to
the unpruned read: no base and no refusal is ever lost. -/
theorem undecided_keeps_every_refusal (synRefuse : Bool) (n : Node) (hu : allUndecided n = true) :
    prunedScalarRead synRefuse n = unprunedScalarRead synRefuse n := by
  unfold prunedScalarRead unprunedScalarRead
  rw [(undecided_keeps_all_occs n hu).1]

/-- Syntactic refusals (calls, assignments, commas, unary `&`, unclassified
74x arms) are never pruned. -/
theorem syntactic_refusal_preserved (synRefuse : Bool) (n : Node) (hs : synRefuse = true) :
    prunedScalarRead synRefuse n = none := by
  simp [prunedScalarRead, hs]

/-- Soundness discharge: if `prunedScalarRead` admits under `(ok, alias)` and
every occurrence strictly inside an unevaluated arm (`untakenOccs n`) would
neither refuse nor fail `(ok, alias)`, then `unprunedScalarRead` admits too. -/
theorem only_untaken_obligations_discharged (ok alias : String → Bool)
    (synRefuse : Bool) (n : Node)
    (hNoRefuse : ∀ o ∈ untakenOccs n, o.refuses = false)
    (hBase : ∀ o ∈ untakenOccs n, o.oldBase = true → ok o.name = true)
    (hArrow : ∀ o ∈ untakenOccs n, o.oldArrow = true → alias o.name = true)
    (h : admits ok alias (prunedScalarRead synRefuse n) = true) :
    admits ok alias (unprunedScalarRead synRefuse n) = true := by
  unfold prunedScalarRead at h
  unfold unprunedScalarRead
  cases hsyn : synRefuse with
  | true => simp [hsyn, admits] at h
  | false =>
    simp only [hsyn, Bool.false_or] at h ⊢
    cases hkept : (keptOccs n).any (·.refuses) with
    | true => simp [hkept, admits] at h
    | false =>
      have hallRefuse : (allOccs n).any (·.refuses) = false := by
        cases h1 : (allOccs n).any (·.refuses) with
        | false => rfl
        | true =>
          rw [List.any_eq_true] at h1
          obtain ⟨o, ho, hr⟩ := h1
          rcases allOccs_mem_eval_or_untaken n o ho with he | hu
          · have hk := every_evaluated_occ_is_kept n o he
            have : (keptOccs n).any (·.refuses) = true :=
              List.any_eq_true.mpr ⟨o, hk, hr⟩
            rw [hkept] at this
            contradiction
          · have := hNoRefuse o hu
            rw [hr] at this
            contradiction
      simp only [hkept, Bool.false_eq_true, ite_false, admits, Bool.and_eq_true,
        List.all_eq_true, List.mem_map, List.mem_filter] at h
      simp only [hallRefuse, Bool.false_eq_true, ite_false, admits, Bool.and_eq_true,
        List.all_eq_true, List.mem_map, List.mem_filter]
      obtain ⟨hb, ha⟩ := h
      refine ⟨?_, ?_⟩
      · rintro name ⟨o, ⟨ho, hob⟩, rfl⟩
        rcases allOccs_mem_eval_or_untaken n o ho with he | hu
        · exact hb o.name ⟨o, ⟨every_evaluated_occ_is_kept n o he, hob⟩, rfl⟩
        · exact hBase o hu hob
      · rintro name ⟨o, ⟨ho, hoa⟩, rfl⟩
        rcases allOccs_mem_eval_or_untaken n o ho with he | hu
        · exact ha o.name ⟨o, ⟨every_evaluated_occ_is_kept n o he, hoa⟩, rfl⟩
        · exact hArrow o hu hoa

/-! ## Concrete readings and cross-checked vectors -/

private def pDirect : Occ := ⟨2, "p", true, true, false, false⟩
private def qDirect : Occ := ⟨6, "q", true, true, false, false⟩
private def mMayBind : Occ := ⟨2, "m", false, false, true, true⟩
private def eZero : Expr := .lit 0 false 0 true
private def eOne : Expr := .lit 1 false 0 true

/-- `0 ? p->n : q->n`: `p` is dropped, `q` is kept. -/
theorem constant_false_prunes_direct_arrow :
    prunedScalarRead false (.cond eZero (.seq []) (.occ pDirect) (.occ qDirect)) =
      some (["q"], ["q"]) := by
  decide

/-- `1 ? q->n : p->n`: `p` is dropped, `q` is kept. -/
theorem constant_true_prunes_direct_arrow :
    prunedScalarRead false (.cond eOne (.seq []) (.occ qDirect) (.occ pDirect)) =
      some (["q"], ["q"]) := by
  decide

/-- `0 ? q->n : p->n`: `p` is in the taken arm and is NOT dropped. -/
theorem taken_arm_base_kept :
    prunedScalarRead false (.cond eZero (.seq []) (.occ qDirect) (.occ pDirect)) =
      some (["p"], ["p"]) := by
  decide

/-- `c ? p->n : q->n`: undecided condition keeps BOTH arms. -/
theorem undecided_cond_keeps_both :
    prunedScalarRead false (.cond .other (.seq []) (.occ pDirect) (.occ qDirect)) =
      some (["p", "q"], ["p", "q"]) := by
  decide

/-- May-bind `m` in untaken arm (`0 ? m->n : q->n`) is pruned; in taken arm
(`0 ? q->n : m->n`) or undecided condition (`c ? m->n : q->n`) it refuses. -/
theorem may_bind_untaken_pruned_taken_refused :
    prunedScalarRead false (.cond eZero (.seq []) (.occ mMayBind) (.occ qDirect)) =
      some (["q"], ["q"]) ∧
    prunedScalarRead false (.cond eZero (.seq []) (.occ qDirect) (.occ mMayBind)) = none ∧
    prunedScalarRead false (.cond .other (.seq []) (.occ mMayBind) (.occ qDirect)) = none := by
  decide

/-- `(spelling, node, synRefuse, expectedBases, expectedRefused)`: cross-checked
against `scalar_read` by
`crates/qcore-c-gateway/tests/unit/legacy_return_family_untaken_arm_direct_bases.rs`. -/
def untakenVectors : List (String × Node × Bool × List String × Bool) := [
  ("0 ? p - > n : a - > n",
    .cond eZero (.seq []) (.occ pDirect) (.occ ⟨6, "a", true, true, false, false⟩),
    false, ["a"], false),
  ("1 ? a - > n : p - > n",
    .cond eOne (.seq []) (.occ ⟨2, "a", true, true, false, false⟩) (.occ pDirect),
    false, ["a"], false),
  ("0 ? a - > n : p - > n",
    .cond eZero (.seq []) (.occ ⟨2, "a", true, true, false, false⟩) (.occ pDirect),
    false, ["p"], false),
  ("k ? p - > n : a - > n",
    .cond .other (.seq []) (.occ pDirect) (.occ ⟨6, "a", true, true, false, false⟩),
    false, ["a", "p"], false),
  ("( 0 ? p - > next : a ) - > n",
    .cond eZero (.seq []) (.occ pDirect) (.occ ⟨7, "a", true, true, false, false⟩),
    false, ["a"], false),
  ("0 ? * ( long * ) p : a - > n",
    .cond eZero (.seq []) (.occ ⟨6, "p", true, false, false, false⟩)
      (.occ ⟨8, "a", true, true, false, false⟩),
    false, ["a"], false),
  ("0 ? ( ( long * ) p ) - > n : a - > n",
    .cond eZero (.seq []) (.occ ⟨7, "p", true, true, false, false⟩)
      (.occ ⟨12, "a", true, true, false, false⟩),
    false, ["a"], false),
  ("0 ? ( p + 1 ) - > n : a - > n",
    .cond eZero (.seq []) (.occ ⟨3, "p", true, true, false, false⟩)
      (.occ ⟨11, "a", true, true, false, false⟩),
    false, ["a"], false),
  ("0 ? q - > n : a - > n",
    .cond eZero (.seq []) (.occ mMayBind) (.occ ⟨6, "a", true, true, false, false⟩),
    false, ["a"], false),
  ("0 ? a - > n : q - > n",
    .cond eZero (.seq []) (.occ ⟨2, "a", true, true, false, false⟩) (.occ mMayBind),
    false, [], true),
  ("1 ? q - > n : a - > n",
    .cond eOne (.seq []) (.occ mMayBind) (.occ ⟨6, "a", true, true, false, false⟩),
    false, [], true),
  ("k ? q - > n : a - > n",
    .cond .other (.seq []) (.occ mMayBind) (.occ ⟨6, "a", true, true, false, false⟩),
    false, [], true)
]

def untakenVectorsAgree : Bool :=
  untakenVectors.all (fun (_, node, syn, expectedBases, expectedRefused) =>
    match prunedScalarRead syn node with
    | none => expectedRefused
    | some (bases, _) =>
      !expectedRefused && bases.length == expectedBases.length &&
        expectedBases.all (fun b => bases.contains b))

theorem untaken_vectors_hold : untakenVectorsAgree = true := by decide

end QCore.ReturnFamilyUntakenArmDirectBases
