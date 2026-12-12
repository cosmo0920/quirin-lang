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

import QCore.TaskTraceFailures
import QCore.ScopedTasks

/-!
# CT14 proof leg — child finishes but parent has not joined: no restored parent authority

Case CT14 (`compiler/tests/fixtures/ct/CT14/case.qr`): "Child finishes but
parent has not joined — No restored parent authority."

Card `CTP-6` takes route (c) to give CT14 a distinct source artifact whose
worker mutates the moved buffer (`7 -> 42`) before returning it into the
completion capsule. CT14's 8-event reference trace over
`QCore.TaskTraceFailures` is distinct from both CT01's 7-event `roundTrip`
and CT12's 5-event creation-failure trace:

`allocated 0 1 7`, `spawned 1 0`, `written 1 1 42`, `completed 1 (.buffer 1)`,
`joined 1`, `read 0 1 42`, `dropped 0 1`, `completed 0 (.i32 42)`.

This module establishes:
* `ct14_trace_digest`: the Lean-kernel-proved F02 digest pin
  (`5713052221730004585`, distinct from CT01's `13023433800416048247`).
* `dischargesCompletedUnjoinedCustody`: total decision procedure over `FEvent`
  traces requiring child write-then-complete, parent allocate-spawn-join-read-
  drop-complete, strict completion-before-join ordering, and zero parent buffer
  accesses while unjoined; closed over every F02-admitted rendering
  (`every_admitted_rendering_discharges_completed_unjoined_custody`).
* Custody-model theorems via `QCore.ScopedTasks`: once the child completes into
  `Custodian.capsule 1`, neither the parent (`task 0`) nor the completed child
  (`task 1`) can use buffer `1` (`ct14_completed_unjoined_parent_has_no_authority`,
  `ct14_completed_unjoined_child_has_no_authority`); only explicit creator join
  transfers buffer `1` back to `task 0` and restores authority
  (`ct14_explicit_join_restores_parent_authority`).
* Six named refusals (controls) showing the decision procedure is non-vacuous.

Bound by `compiler/tests/ct14_proof_leg.rs::ct14_artifact_is_the_lean_proved_completed_unjoined_custody_shape`.
-/

namespace QCore.Ct14CompletedUnjoinedCustody

open QCore.TaskTraceFailures

def allocation : FEvent := .allocated 0 1 7
def creation : FEvent := .spawned 1 0
def childWrite : FEvent := .written 1 1 42
def childReturn : FEvent := .completed 1 (.buffer 1)
def collection : FEvent := .joined 1
def readBack : FEvent := .read 0 1 42
def release : FEvent := .dropped 0 1
def rootResult : FEvent := .completed 0 (.i32 42)

def referenceRun : List FEvent :=
  [ allocation
  , creation
  , childWrite
  , childReturn
  , collection
  , readBack
  , release
  , rootResult
  ]

def parentOrder : List FEvent :=
  [allocation, creation, collection, readBack, release, rootResult]

def childOrder : List FEvent :=
  [childWrite, childReturn]

theorem ct14_reference_run_is_an_admitted_causal_order :
    declare referenceRun = 0 := by decide

theorem ct14_trace_digest : mixTrace referenceRun = 5713052221730004585 := by decide

theorem ct14_digest_distinct_from_ct01 :
    mixTrace referenceRun ≠ 13023433800416048247 := by decide

/-! ## Ordering predicates and total decision procedure -/

/-- Whether child 1's first completion occurs strictly before child 1's first join. -/
def completionPrecedesJoin (trace : List FEvent) : Bool :=
  match (positions trace (isCompletionOf 1)).head?, (positions trace (isJoinOf 1)).head? with
  | some cIdx, some jIdx => decide (cIdx < jIdx)
  | _, _ => false

/-- Whether an event is a parent (task 0) buffer access (read, write, or drop) of buffer 1. -/
def isParentBufferAccess (event : FEvent) : Bool :=
  match event with
  | .read task buffer _ => task == 0 && buffer == 1
  | .written task buffer _ => task == 0 && buffer == 1
  | .dropped task buffer => task == 0 && buffer == 1
  | _ => false

/-- Every parent buffer access (read, write, drop) of buffer 1 occurs strictly
after child 1's join — no parent authority is restored while the child is
running or completed-but-unjoined. -/
def noParentBufferAccessBeforeJoin (trace : List FEvent) : Bool :=
  match (positions trace (isJoinOf 1)).head? with
  | some jIdx =>
      (positions trace isParentBufferAccess).all fun idx => decide (jIdx < idx)
  | none => false

/-- Total decision procedure for CT14's completed-but-unjoined custody property. -/
def dischargesCompletedUnjoinedCustody (trace : List FEvent) : Bool :=
  trace.length == 8
    && projection trace 0 == parentOrder
    && projection trace 1 == childOrder
    && trace.countP (isAllocationOf 1) == 1
    && trace.countP (isReleaseOf 1) == 1
    && trace.countP (isCompletionOf 1) == 1
    && trace.countP (isJoinOf 1) == 1
    && completionPrecedesJoin trace
    && noParentBufferAccessBeforeJoin trace

theorem ct14_reference_run_discharges_completed_unjoined_custody :
    dischargesCompletedUnjoinedCustody referenceRun = true := by decide

/-! ## Meaning theorems -/

theorem discharged_child_completes_before_parent_joins {t : List FEvent}
    (h : dischargesCompletedUnjoinedCustody t = true) :
    completionPrecedesJoin t = true ∧ childOrder.Sublist t := by
  simp only [dischargesCompletedUnjoinedCustody, Bool.and_eq_true, beq_iff_eq] at h
  refine ⟨h.1.2, ?_⟩
  rw [← h.1.1.1.1.1.1.2]
  exact sublist_of_projection

theorem discharged_no_parent_buffer_access_while_unjoined {t : List FEvent}
    (h : dischargesCompletedUnjoinedCustody t = true) :
    noParentBufferAccessBeforeJoin t = true ∧ parentOrder.Sublist t := by
  simp only [dischargesCompletedUnjoinedCustody, Bool.and_eq_true, beq_iff_eq] at h
  refine ⟨h.2, ?_⟩
  rw [← h.1.1.1.1.1.1.1.2]
  exact sublist_of_projection

theorem discharged_release_is_unique_by_parent {t : List FEvent}
    (h : dischargesCompletedUnjoinedCustody t = true) :
    t.countP (isAllocationOf 1) = 1
      ∧ t.countP (isReleaseOf 1) = 1
      ∧ release ∈ t := by
  simp only [dischargesCompletedUnjoinedCustody, Bool.and_eq_true, beq_iff_eq] at h
  refine ⟨h.1.1.1.1.1.2, h.1.1.1.1.2, ?_⟩
  have hmem : release ∈ projection t 0 := by
    rw [h.1.1.1.1.1.1.1.2]; simp [parentOrder]
  exact mem_of_mem_projection hmem

/-! ## Closure over all admitted renderings -/

private theorem positionsFrom_length {p : FEvent → Bool} :
    ∀ (l : List FEvent) (offset : Nat), (positionsFrom offset p l).length = l.countP p
  | [], _ => rfl
  | e :: rest, offset => by
      unfold positionsFrom
      cases hp : p e
      · simp only [Bool.false_eq_true, ↓reduceIte, List.countP_cons, hp, Nat.add_zero,
          positionsFrom_length rest (offset + 1)]
      · simp only [↓reduceIte, List.length_cons, List.countP_cons, hp,
          positionsFrom_length rest (offset + 1)]

private theorem positionsFrom_spec {p : FEvent → Bool} :
    ∀ (l : List FEvent) (offset i : Nat),
      i ∈ positionsFrom offset p l ↔
        ∃ j, i = offset + j ∧ ∃ e, l[j]? = some e ∧ p e = true
  | [], _, _ => by simp [positionsFrom]
  | e :: rest, offset, i => by
      unfold positionsFrom
      cases hp : p e
      · simp only [Bool.false_eq_true, ↓reduceIte, positionsFrom_spec rest (offset + 1) i]
        constructor
        · rintro ⟨j, rfl, x, hx, hpx⟩
          exact ⟨j + 1, by omega, x, hx, hpx⟩
        · rintro ⟨j, hi, x, hx, hpx⟩
          cases j with
          | zero => simp at hx; subst hx; simp [hp] at hpx
          | succ k => exact ⟨k, by omega, x, hx, hpx⟩
      · simp only [↓reduceIte, List.mem_cons, positionsFrom_spec rest (offset + 1) i]
        constructor
        · rintro (rfl | ⟨j, rfl, x, hx, hpx⟩)
          · exact ⟨0, by omega, e, rfl, hp⟩
          · exact ⟨j + 1, by omega, x, hx, hpx⟩
        · rintro ⟨j, hi, x, hx, hpx⟩
          cases j with
          | zero => simp at hx; subst hx; left; omega
          | succ k => right; exact ⟨k, by omega, x, hx, hpx⟩

private theorem positions_spec {p : FEvent → Bool} {t : List FEvent} {i : Nat} :
    i ∈ positions t p ↔ ∃ e, t[i]? = some e ∧ p e = true := by
  rw [positions, positionsFrom_spec]
  constructor
  · rintro ⟨j, rfl, e, he, hpe⟩
    simpa using ⟨e, he, hpe⟩
  · rintro ⟨e, he, hpe⟩
    exact ⟨i, by omega, e, he, hpe⟩

private theorem sublist_of_two_indices {a b : FEvent} {l : List FEvent} {i j : Nat}
    (hij : i < j) (hi : l[i]? = some a) (hj : l[j]? = some b) :
    [a, b].Sublist l := by
  induction l generalizing i j with
  | nil => simp at hi
  | cons x rest ih =>
      cases i with
      | zero =>
          simp at hi; subst hi
          cases j with
          | zero => omega
          | succ k =>
              simp at hj
              have hmem : b ∈ rest := List.mem_of_getElem? hj
              exact List.Sublist.cons_cons x (List.singleton_sublist.mpr hmem)
      | succ i' =>
          cases j with
          | zero => omega
          | succ j' =>
              simp at hi hj
              exact List.Sublist.cons x (ih (by omega) hi hj)

private theorem no_pair_sublist_of_parentOrder_reversed :
    ∀ e ∈ parentOrder, isParentBufferAccess e = true →
      ¬ [e, collection].Sublist parentOrder := by
  intro e he hacc
  simp only [parentOrder, List.mem_cons, List.not_mem_nil, or_false] at he
  rcases he with rfl | rfl | rfl | rfl | rfl | rfl
  · simp [isParentBufferAccess, allocation] at hacc
  · simp [isParentBufferAccess, creation] at hacc
  · simp [isParentBufferAccess, collection] at hacc
  · decide
  · decide
  · simp [isParentBufferAccess, rootResult] at hacc

private theorem completionOrderFlag_false_of_checkOrder_zero {t : List FEvent}
    (hco : checkOrder t = 0) :
    completionOrderFlag t = false := by
  cases hcj : completionOrderFlag t with
  | false => rfl
  | true =>
      unfold checkOrder at hco
      have hne : TaskTraceRelation.firstFailure (orderChecks t) ≠ 0 := by
        apply TaskTraceWrites.firstFailure_ne_zero (c := (17, true))
        · unfold orderChecks; simp [hcj]
        · rfl
        · intro p hp
          unfold orderChecks at hp
          simp only [List.mem_cons, List.not_mem_nil, or_false] at hp
          rcases hp with rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl <;> simp
      exact absurd hco hne

private theorem completion_lt_join_of_admitted {t : List FEvent}
    (hco : checkOrder t = 0)
    (hc1 : t.countP (isCompletionOf 1) = 1)
    (hj1 : t.countP (isJoinOf 1) = 1)
    (hmem_j : collection ∈ t) :
    completionPrecedesJoin t = true := by
  have hcj := completionOrderFlag_false_of_checkOrder_zero hco
  have hplen_c : (positions t (isCompletionOf 1)).length = 1 := by
    rw [positions, positionsFrom_length, hc1]
  have hplen_j : (positions t (isJoinOf 1)).length = 1 := by
    rw [positions, positionsFrom_length, hj1]
  obtain ⟨cIdx, hcEq⟩ := List.length_eq_one_iff.mp hplen_c
  obtain ⟨jIdx, hjEq⟩ := List.length_eq_one_iff.mp hplen_j
  have hmem_c_pos : cIdx ∈ positions t (isCompletionOf 1) := by rw [hcEq]; simp
  have hmem_j_pos : jIdx ∈ positions t (isJoinOf 1) := by rw [hjEq]; simp
  obtain ⟨ec, hec_get, hec_p⟩ := positions_spec.mp hmem_c_pos
  obtain ⟨ej, hej_get, hej_p⟩ := positions_spec.mp hmem_j_pos
  have hne : cIdx ≠ jIdx := by
    intro heq
    subst heq
    rw [hec_get] at hej_get
    cases hej_get
    cases ec <;> simp [isCompletionOf, isJoinOf] at hec_p hej_p
  have h1_in_sort : 1 ∈ TaskTraceRelation.sortNats (t.filterMap subjectOf) := by
    apply TaskTraceWrites.mem_sortNats
    rw [List.mem_filterMap]
    exact ⟨collection, hmem_j, rfl⟩
  have hle : ¬ (jIdx < cIdx) := by
    intro hgt
    have hflag : completionOrderFlag t = true := by
      unfold completionOrderFlag
      rw [List.any_eq_true]
      refine ⟨1, h1_in_sort, ?_⟩
      rw [hcEq, hjEq]
      simp [hgt]
    rw [hflag] at hcj
    contradiction
  unfold completionPrecedesJoin
  rw [hcEq, hjEq]
  simp only [List.head?_cons, decide_eq_true_eq]
  omega

private theorem no_parent_access_before_join_of_projection {t : List FEvent}
    (hp0 : projection t 0 = parentOrder)
    (hj1 : t.countP (isJoinOf 1) = 1) :
    noParentBufferAccessBeforeJoin t = true := by
  have hplen_j : (positions t (isJoinOf 1)).length = 1 := by
    rw [positions, positionsFrom_length, hj1]
  obtain ⟨jIdx, hjEq⟩ := List.length_eq_one_iff.mp hplen_j
  have hmem_j_pos : jIdx ∈ positions t (isJoinOf 1) := by rw [hjEq]; simp
  obtain ⟨ej, hej_get, hej_p⟩ := positions_spec.mp hmem_j_pos
  have hej_eq : ej = collection := by
    cases ej <;> simp [isJoinOf] at hej_p
    subst hej_p; rfl
  subst hej_eq
  unfold noParentBufferAccessBeforeJoin
  rw [hjEq]
  simp only [List.head?_cons, List.all_eq_true, decide_eq_true_eq]
  intro idx hidx
  obtain ⟨e, he_get, he_acc⟩ := positions_spec.mp hidx
  have he_act : actorOf e = some 0 := by
    cases e <;> simp [isParentBufferAccess, actorOf] at he_acc ⊢
    all_goals exact he_acc.1
  have hne : idx ≠ jIdx := by
    intro heq
    subst heq
    rw [he_get] at hej_get
    cases hej_get
    simp [isParentBufferAccess, collection] at he_acc
  rcases Nat.lt_or_gt_of_ne hne with hlt | hgt
  · exfalso
    have hsub : [e, collection].Sublist t := sublist_of_two_indices hlt he_get hej_get
    have hsub_proj : ([e, collection].filter (fun x => actorOf x == some 0)).Sublist (projection t 0) :=
      List.Sublist.filter _ hsub
    have hfilt : [e, collection].filter (fun x => actorOf x == some 0) = [e, collection] := by
      rw [List.filter_cons, he_act]
      simp [collection, actorOf]
    rw [hfilt, hp0] at hsub_proj
    have he_in_p0 : e ∈ parentOrder := by
      have : e ∈ [e, collection] := by simp
      exact hsub_proj.subset this
    exact no_pair_sublist_of_parentOrder_reversed e he_in_p0 he_acc hsub_proj
  · exact hgt

theorem every_admitted_rendering_discharges_completed_unjoined_custody {observed : List FEvent}
    (hrel : relate referenceRun observed = 0) :
    dischargesCompletedUnjoinedCustody observed = true := by
  have hlen := admitted_traces_have_same_length referenceRun observed hrel
  have hsub := admitted_traces_subset referenceRun observed hrel
  have hdup := admitted_traces_have_distinct_occurrences referenceRun observed hrel
  have hco := admitted_traces_satisfy_checkOrder referenceRun observed hrel
  have hp0 : projection observed 0 = parentOrder :=
    (admitted_traces_preserve_projection referenceRun observed hrel (actor := 0) (by decide)).trans
      (by decide)
  have hp1 : projection observed 1 = childOrder :=
    (admitted_traces_preserve_projection referenceRun observed hrel (actor := 1) (by decide)).trans
      (by decide)
  have hmem_al : allocation ∈ observed :=
    mem_of_mem_projection (by rw [hp0]; simp [parentOrder])
  have hmem_rl : release ∈ observed :=
    mem_of_mem_projection (by rw [hp0]; simp [parentOrder])
  have hmem_cr : childReturn ∈ observed :=
    mem_of_mem_projection (by rw [hp1]; simp [childOrder])
  have hmem_jn : collection ∈ observed :=
    mem_of_mem_projection (by rw [hp0]; simp [parentOrder])
  have hc_al : observed.countP (isAllocationOf 1) = 1 :=
    countP_eq_one_of_unique_witness (by decide) hsub hdup hmem_al
  have hc_rl : observed.countP (isReleaseOf 1) = 1 :=
    countP_eq_one_of_unique_witness (by decide) hsub hdup hmem_rl
  have hc_cr : observed.countP (isCompletionOf 1) = 1 :=
    countP_eq_one_of_unique_witness (by decide) hsub hdup hmem_cr
  have hc_jn : observed.countP (isJoinOf 1) = 1 :=
    countP_eq_one_of_unique_witness (by decide) hsub hdup hmem_jn
  have hcpj : completionPrecedesJoin observed = true :=
    completion_lt_join_of_admitted hco hc_cr hc_jn hmem_jn
  have hnpb : noParentBufferAccessBeforeJoin observed = true :=
    no_parent_access_before_join_of_projection hp0 hc_jn
  simp only [dischargesCompletedUnjoinedCustody, Bool.and_eq_true, beq_iff_eq]
  exact ⟨⟨⟨⟨⟨⟨⟨⟨hlen, hp0⟩, hp1⟩, hc_al⟩, hc_rl⟩, hc_cr⟩, hc_jn⟩, hcpj⟩, hnpb⟩

/-! ## Custody-model connection (`QCore.ScopedTasks`) -/

def childCustody : QCore.ScopedTasks.Custody :=
  fun r => if r = 1 then some (.task 1) else none

def capsuleCustody : QCore.ScopedTasks.Custody :=
  fun r => if r = 1 then some (.capsule 1) else none

def restoredCustody : QCore.ScopedTasks.Custody :=
  fun r => if r = 1 then some (.task 0) else none

def completedUnjoinedPhases : Nat → QCore.ScopedTasks.Phase :=
  fun t => if t = 1 then .completed else .active

theorem ct14_capsule_transfer_succeeds :
    QCore.ScopedTasks.transfer childCustody [1] (.task 1) (.capsule 1) = some capsuleCustody := by
  unfold QCore.ScopedTasks.transfer
  have hcond : [1].Nodup ∧ ∀ resource ∈ [1], childCustody resource = some (.task 1) := by
    refine ⟨by decide, ?_⟩
    intro resource hmem
    simp only [List.mem_singleton] at hmem
    subst hmem
    rfl
  rw [ite_eq_left hcond]
  congr 1
  funext r
  by_cases hr : r = 1
  · subst hr; simp [capsuleCustody]
  · simp [hr, childCustody, capsuleCustody]

theorem ct14_completed_unjoined_parent_has_no_authority :
    QCore.ScopedTasks.canUse completedUnjoinedPhases capsuleCustody 0 1 = false :=
  QCore.ScopedTasks.unjoined_capsule_is_unavailable_to_every_task
    completedUnjoinedPhases capsuleCustody 0 1 1 rfl

theorem ct14_completed_unjoined_child_has_no_authority :
    QCore.ScopedTasks.canUse completedUnjoinedPhases capsuleCustody 1 1 = false :=
  QCore.ScopedTasks.completed_task_cannot_execute_resource_use
    completedUnjoinedPhases capsuleCustody 1 1 rfl

theorem ct14_explicit_join_restores_parent_authority :
    QCore.ScopedTasks.transfer capsuleCustody [1] (.capsule 1) (.task 0) = some restoredCustody
      ∧ QCore.ScopedTasks.canUse completedUnjoinedPhases restoredCustody 0 1 = true := by
  refine ⟨?_, ?_⟩
  · unfold QCore.ScopedTasks.transfer
    have hcond : [1].Nodup ∧ ∀ resource ∈ [1], capsuleCustody resource = some (.capsule 1) := by
      refine ⟨by decide, ?_⟩
      intro resource hmem
      simp only [List.mem_singleton] at hmem
      subst hmem
      rfl
    rw [ite_eq_left hcond]
    congr 1
    funext r
    by_cases hr : r = 1
    · subst hr; simp [restoredCustody]
    · simp [hr, capsuleCustody, restoredCustody]
  · simp [QCore.ScopedTasks.canUse, completedUnjoinedPhases, restoredCustody]

/-! ## Named refusals (controls) -/

theorem parent_read_after_child_completion_before_join_is_refused :
    dischargesCompletedUnjoinedCustody
      [allocation, creation, childWrite, childReturn, readBack, collection, release, rootResult] = false := by
  decide

theorem parent_drop_after_child_completion_before_join_is_refused :
    dischargesCompletedUnjoinedCustody
      [allocation, creation, childWrite, childReturn, release, collection, readBack, rootResult] = false := by
  decide

theorem join_before_child_completion_is_refused :
    dischargesCompletedUnjoinedCustody
      [allocation, creation, childWrite, collection, childReturn, readBack, release, rootResult] = false := by
  decide

theorem missing_join_is_refused :
    dischargesCompletedUnjoinedCustody
      [allocation, creation, childWrite, childReturn, readBack, release, rootResult] = false := by
  decide

theorem double_release_is_refused :
    dischargesCompletedUnjoinedCustody
      [allocation, creation, childWrite, childReturn, collection, readBack, release, release, rootResult] = false := by
  decide

theorem stale_initial_payload_read_is_refused :
    dischargesCompletedUnjoinedCustody
      [allocation, creation, childWrite, childReturn, collection, .read 0 1 7, release, rootResult] = false := by
  decide

end QCore.Ct14CompletedUnjoinedCustody
