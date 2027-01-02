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

import QCore.MutexShareCross
import QCore.MutexShareCrossArms
import QCore.MutexShareCrossEmission
import QCore.Transferability

/-!
# Card `MUTEX-SHARE-CROSS-MULTI`: single-wrapper / single-payload / single-mutex boundary

Formalizes the fail-closed conformance boundary for `MUTEX-SHARE-CROSS-MULTI`,
corresponding to:

* `crates/qcore-frontend/src/source_mutex.rs` (`lower_declared_share`,
  `Frame::admits_reach`, and unranked nested `StatementKind::WithLock`)
* `crates/qcore-core/src/mutex_invariant.rs` (`check_mutex_invariant_program`)
* `crates/qcore-core/src/mutex_c_emit.rs` (`classify_trace`, `emit_mutex_c11`)
* `crates/qcore-core/src/transfer.rs` (`admits_capture`, `admits_aggregate`)

The declared mutex-share crossing admits **only**:
1. One wrapper (not nested inside an enclosing declared crossing),
2. One payload (no multi-payload header, and every reached resource inside the
   crossing body equals the single declared payload),
3. One mutex generation protecting that exact payload, and
4. No nested lock acquisition inside the unranked crossing.

Any nested crossing, nested mutex acquisition, second mutex, mismatched mutex,
or multi-payload crossing is refused fail-closed, while the canonical
single-wrapper / single-payload / single-mutex crossing is admitted.
-/

namespace QCore.MutexShareCrossMulti

open QCore.Concurrency.MutexInvariant
open QCore.MutexShareCross
open QCore.MutexShareCrossArms
open QCore.MutexShareCrossEmission
open QCore.Transferability

/-! ## 1. Declared crossing boundary model -/

/-- Structural summary of a declared `thread scope NAME share ... under ...`
    crossing checked by `lower_declared_share`, `Frame::admits_reach`, and the
    unranked nested-lock gate. -/
structure DeclaredCrossing where
  /-- Enclosing declared crossing's resource id, if this child sits inside
      another declaring child (`frame.shared`). -/
  enclosingShared : Option Nat
  /-- Declared payload resource ids in the `share` clause. -/
  payloads : List Nat
  /-- Declared mutex generation ids in the `under` clause. -/
  mutexes : List Nat
  /-- Map from declared mutex generation id to the resource id it protects. -/
  protects : Nat → Option Nat
  /-- Whether the crossing body performs an unranked nested lock acquisition. -/
  nestedLock : Bool
  /-- Resource ids reached (accessed, borrowed, asserted, or grown) in the body. -/
  reachedPayloads : List Nat

/-- Fail-closed decision for a declared crossing. -/
inductive CrossingDecision where
  | admitted (payload mutex : Nat)
  | refusedNestedCrossing
  | refusedMultiPayload
  | refusedMultiMutex
  | refusedUnboundOrMismatchedMutex
  | refusedNestedLock
  | refusedUnsharedPayloadReach
  deriving DecidableEq, Repr

/-- Whether a decision admits the crossing. -/
def CrossingDecision.isAdmitted : CrossingDecision → Bool
  | .admitted _ _ => true
  | _ => false

/-- Fail-closed boundary check mirroring `lower_declared_share`,
    `Frame::admits_reach`, and the unranked nested-section gate. -/
def admitDeclaredCrossing (c : DeclaredCrossing) : CrossingDecision :=
  if c.enclosingShared.isSome then
    .refusedNestedCrossing
  else
    match c.payloads with
    | [p] =>
      match c.mutexes with
      | [m] =>
        if c.protects m != some p then
          .refusedUnboundOrMismatchedMutex
        else if c.nestedLock then
          .refusedNestedLock
        else if c.reachedPayloads.all (· == p) then
          .admitted p m
        else
          .refusedUnsharedPayloadReach
      | _ => .refusedMultiMutex
    | _ => .refusedMultiPayload

/-! ## 2. Exact characterization and fail-closed refusal theorems -/

/-- Master characterization: a declared crossing is admitted with `(p, m)` if
    and only if it is non-nested, names exactly one payload `p`, names exactly
    one mutex `m` that protects `p`, performs no nested lock acquisition, and
    reaches no resource other than `p`. -/
theorem admitted_iff_canonical_single_boundary (c : DeclaredCrossing) (p m : Nat) :
    admitDeclaredCrossing c = .admitted p m ↔
      c.enclosingShared = none ∧
      c.payloads = [p] ∧
      c.mutexes = [m] ∧
      c.protects m = some p ∧
      c.nestedLock = false ∧
      ∀ r ∈ c.reachedPayloads, r = p := by
  unfold admitDeclaredCrossing
  cases hEnc : c.enclosingShared with
  | some _ =>
      simp
  | none =>
      simp only [Option.isSome_none, Bool.false_eq_true, ↓reduceIte, true_and]
      cases hPay : c.payloads with
      | nil => simp
      | cons p0 ps =>
          cases ps with
          | cons p1 ps' => simp
          | nil =>
              cases hMut : c.mutexes with
              | nil => simp
              | cons m0 ms =>
                  cases ms with
                  | cons m1 ms' => simp
                  | nil =>
                      cases hProt : (c.protects m0 != some p0) with
                      | true =>
                          have hne : c.protects m0 ≠ some p0 := by
                            simpa [bne_iff_ne] using hProt
                          simp only [hProt, ↓reduceIte, reduceCtorEq, false_iff, not_and]
                          intro hp hm hEq _ _
                          cases hp
                          cases hm
                          exact hne hEq
                      | false =>
                          have hEq : c.protects m0 = some p0 := by
                            simpa [bne_eq_false_iff_eq] using hProt
                          simp only [hProt, Bool.false_eq_true, ↓reduceIte]
                          cases hNest : c.nestedLock with
                          | true => simp
                          | false =>
                              simp only [Bool.false_eq_true, ↓reduceIte]
                              cases hAll : c.reachedPayloads.all (· == p0) with
                              | false =>
                                  simp only [Bool.false_eq_true, ↓reduceIte, reduceCtorEq,
                                    false_iff, not_and]
                                  intro hp _ _ _ hReach
                                  cases hp
                                  have hTrue : c.reachedPayloads.all (· == p) = true := by
                                    rw [List.all_eq_true]
                                    intro r hr
                                    simp [hReach r hr]
                                  rw [hTrue] at hAll
                                  exact Bool.noConfusion hAll
                              | true =>
                                  have hReach : ∀ r ∈ c.reachedPayloads, r = p0 := by
                                    rw [List.all_eq_true] at hAll
                                    intro r hr
                                    exact of_decide_eq_true (by simpa using hAll r hr)
                                  simp only [↓reduceIte, CrossingDecision.admitted.injEq,
                                    List.cons.injEq, and_true, true_and]
                                  constructor
                                  · rintro ⟨rfl, rfl⟩
                                    exact ⟨rfl, rfl, hEq, hReach⟩
                                  · rintro ⟨rfl, rfl, _, _⟩
                                    exact ⟨rfl, rfl⟩

/-- Negative control 1a: a declared crossing nested inside another declared
    crossing is always refused fail-closed. -/
theorem nested_crossing_refused (c : DeclaredCrossing) (outer : Nat)
    (h : c.enclosingShared = some outer) :
    admitDeclaredCrossing c = .refusedNestedCrossing := by
  simp [admitDeclaredCrossing, h]

/-- Negative control 1b: any unranked nested mutex lock acquisition inside a
    crossing is never admitted. -/
theorem nested_lock_refused (c : DeclaredCrossing) (h : c.nestedLock = true) :
    (admitDeclaredCrossing c).isAdmitted = false := by
  cases hDec : admitDeclaredCrossing c with
  | admitted p m =>
      have hCanon := (admitted_iff_canonical_single_boundary c p m).mp hDec
      rw [h] at hCanon
      exact Bool.noConfusion hCanon.2.2.2.2.1
  | refusedNestedCrossing => rfl
  | refusedMultiPayload => rfl
  | refusedMultiMutex => rfl
  | refusedUnboundOrMismatchedMutex => rfl
  | refusedNestedLock => rfl
  | refusedUnsharedPayloadReach => rfl

/-- Negative control 2a: a crossing naming zero or multiple mutexes is never
    admitted. -/
theorem multi_mutex_crossing_refused (c : DeclaredCrossing) (h : c.mutexes.length ≠ 1) :
    (admitDeclaredCrossing c).isAdmitted = false := by
  cases hDec : admitDeclaredCrossing c with
  | admitted p m =>
      have hCanon := (admitted_iff_canonical_single_boundary c p m).mp hDec
      rw [hCanon.2.2.1] at h
      exact False.elim (h rfl)
  | refusedNestedCrossing => rfl
  | refusedMultiPayload => rfl
  | refusedMultiMutex => rfl
  | refusedUnboundOrMismatchedMutex => rfl
  | refusedNestedLock => rfl
  | refusedUnsharedPayloadReach => rfl

/-- Negative control 2b: a crossing whose single mutex does not protect its
    declared payload (absent or protecting a different payload) is never
    admitted. -/
theorem mismatched_second_mutex_refused (c : DeclaredCrossing) (p m : Nat)
    (hPay : c.payloads = [p]) (hMut : c.mutexes = [m]) (hProt : c.protects m ≠ some p) :
    (admitDeclaredCrossing c).isAdmitted = false := by
  cases hDec : admitDeclaredCrossing c with
  | admitted p' m' =>
      have hCanon := (admitted_iff_canonical_single_boundary c p' m').mp hDec
      rw [hPay] at hCanon
      rw [hMut] at hCanon
      have hp : p = p' := by simpa using hCanon.2.1
      have hm : m = m' := by simpa using hCanon.2.2.1
      subst hp; subst hm
      exact False.elim (hProt hCanon.2.2.2.1)
  | refusedNestedCrossing => rfl
  | refusedMultiPayload => rfl
  | refusedMultiMutex => rfl
  | refusedUnboundOrMismatchedMutex => rfl
  | refusedNestedLock => rfl
  | refusedUnsharedPayloadReach => rfl

/-- Negative control 3a: a crossing naming zero or multiple payloads is never
    admitted. -/
theorem multi_payload_crossing_refused (c : DeclaredCrossing) (h : c.payloads.length ≠ 1) :
    (admitDeclaredCrossing c).isAdmitted = false := by
  cases hDec : admitDeclaredCrossing c with
  | admitted p m =>
      have hCanon := (admitted_iff_canonical_single_boundary c p m).mp hDec
      rw [hCanon.2.1] at h
      exact False.elim (h rfl)
  | refusedNestedCrossing => rfl
  | refusedMultiPayload => rfl
  | refusedMultiMutex => rfl
  | refusedUnboundOrMismatchedMutex => rfl
  | refusedNestedLock => rfl
  | refusedUnsharedPayloadReach => rfl

/-- Negative control 3b: reaching any second payload inside a single-payload
    crossing is refused fail-closed (`Frame::admits_reach`). -/
theorem unshared_payload_reach_refused (c : DeclaredCrossing) (p r : Nat)
    (hPay : c.payloads = [p]) (hMem : r ∈ c.reachedPayloads) (hNe : r ≠ p) :
    (admitDeclaredCrossing c).isAdmitted = false := by
  cases hDec : admitDeclaredCrossing c with
  | admitted p' m' =>
      have hCanon := (admitted_iff_canonical_single_boundary c p' m').mp hDec
      rw [hPay] at hCanon
      have hp : p = p' := by simpa using hCanon.2.1
      subst hp
      exact False.elim (hNe (hCanon.2.2.2.2.2 r hMem))
  | refusedNestedCrossing => rfl
  | refusedMultiPayload => rfl
  | refusedMultiMutex => rfl
  | refusedUnboundOrMismatchedMutex => rfl
  | refusedNestedLock => rfl
  | refusedUnsharedPayloadReach => rfl

/-- Positive control: the canonical single-wrapper, single-payload,
    single-mutex crossing with no nested locks is admitted. -/
theorem canonical_single_crossing_admitted :
    admitDeclaredCrossing
      { enclosingShared := none
        payloads := [1]
        mutexes := [1]
        protects := fun m => if m == 1 then some 1 else none
        nestedLock := false
        reachedPayloads := [1] } = .admitted 1 1 := by
  decide

/-! ## 3. Bridges to core mutex invariant, emission, and transferability models -/

/-- Core mutex invariant bridge (nested lock): re-acquiring a live generation
    that is already held is refused fail-closed by `MutexInvariant.step`. -/
theorem core_reentrant_nested_lock_refused
    {s : State} {task : TaskId} {mutex : MutexId} {guard held : GuardId}
    (busy : s.mutexSat mutex (fun r => r.holder == some held) = true) :
    step s (.lock task mutex guard) = none :=
  aSecondAcquisitionOfALiveGenerationIsRefused busy

/-- Core mutex invariant bridge (second mutex): accessing a payload protected
    by `m1` using a guard belonging to a distinct mutex `m2 ≠ m1` is refused
    fail-closed by `MutexInvariant.step`. -/
theorem core_second_mutex_guard_refused
    {s : State} {task : TaskId} {f : Footprint} {kind : AccessKind}
    {g2 : GuardId} {m1 : MutexId} {rec2 : GuardRecord}
    (protectedBy : s.protectorOf f = some m1)
    (guardRec : s.guardOf g2 = some rec2)
    (distinctMutex : rec2.mutex ≠ m1) :
    step s (.access task f kind (some g2)) = none := by
  cases hStep : step s (.access task f kind (some g2)) with
  | none => rfl
  | some next =>
      exfalso
      rcases aSharedPayloadIsReachableOnlyThroughTheProtocol protectedBy hStep with
        ⟨g', r', hg, hr, _, hProt⟩
      have hgEq : g' = g2 := Option.some.inj hg.symm
      subst hgEq
      rw [guardRec] at hr
      have hrEq : r' = rec2 := Option.some.inj hr.symm
      subst hrEq
      rw [protectedBy] at hProt
      exact distinctMutex (Option.some.inj hProt.symm)

/-- Core mutex invariant bridge (unguarded reach of a protected payload):
    accessing a protected payload without a guard is refused fail-closed. -/
theorem core_unguarded_payload_reach_refused
    {s : State} {task : TaskId} {f : Footprint} {kind : AccessKind} {m : MutexId}
    (protectedBy : s.protectorOf f = some m) :
    step s (.access task f kind none) = none := by
  cases hStep : step s (.access task f kind none) with
  | none => rfl
  | some next =>
      exfalso
      rcases aSharedPayloadIsReachableOnlyThroughTheProtocol protectedBy hStep with
        ⟨_, _, hg, _, _, _⟩
      cases hg

/-- Core C emission bridge (nested crossing): a nested `spawn` inside an open
    child segment is classified as `.outside 0` (refused fail-closed). -/
theorem emission_nested_spawn_is_outside :
    classify [.spawn 0 1, .spawn 1 2, .join 1 2, .join 0 1] = .outside 0 := by
  decide

/-- Core C emission bridge (canonical single crossing): a single non-nested
    fork/join child acquiring and releasing one mutex is classified as
    `.forkJoin`. -/
theorem emission_canonical_single_crossing_is_fork_join :
    classify [.spawn 0 1, .lock 1 1 1, .access 1 1, .unlock 1 1 1, .join 0 1] =
      .forkJoin [{ parent := 0, child := 1, spawn := 0, join := 4 }] := by
  decide

/-- Transferability bridge: `protectedResource` admits `shareUnderMutex` only
    under `checkedMutex`, while `mutexGeneration` is refused as a payload. -/
theorem transferability_single_payload_protocol_boundary :
    admitsCapture .protectedResource .shareUnderMutex .mutexShare
      = some (.shareUnderMutex .checkedMutex) ∧
    admitsCapture .mutexGeneration .shareUnderMutex .mutexShare = none :=
  ⟨theAdmittingCaseExists, by decide⟩

end QCore.MutexShareCrossMulti
