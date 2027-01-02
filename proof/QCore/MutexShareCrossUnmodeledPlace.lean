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

import QCore.MutexShareCrossArms
import QCore.Transferability

/-!
# Card `MUTEX-SHARE-CROSS-UNMODELED-PLACE-UNMEASURED`: fail-closed refusal of unmodeled places at declared mutex share crossings

Formalizes the fail-closed conformance boundary for
`MUTEX-SHARE-CROSS-UNMODELED-PLACE-UNMEASURED`, corresponding to:

* `crates/qcore-frontend/src/source_mutex.rs` (`lower_declared_share`)
* `crates/qcore-core/src/transfer.rs` (`TransferKind::Unmodeled`,
  `transferable`, `admits`, `admits_capture`, `of_declared_type`)

## Measurement summary

`lower_declared_share` classifies the payload name of
`thread scope NAME share PLACE under MUTEX { ... }` into:
1. `TransferKind::ProtectedResource` if `PLACE` is in `state.resource_of`,
2. `TransferKind::MutexGeneration` if `PLACE` is in `state.mutex_of`,
3. `TransferKind::Unmodeled` otherwise.

Because `source.mutex.guard.v1` admits declared bindings of third sorts that
pass name resolution (`Q013`) without being in `resource_of` or `mutex_of`
— specifically refinement facts (`let f = fact buf;`), critical-section guards
(`with lock m as g`), and guard-derived borrows (`let b = borrow buf with g;`)
— the `TransferKind::Unmodeled` branch IS reachable at `lower_declared_share`.

This module proves that:
1. Every such third-sort declared binding classifies to `Kind.unmodeled`, which
   is in `fedKinds`.
2. `Kind.unmodeled` has class `.never .unmodeledType` and is refused fail-closed
   under every transfer mode and every received kind at `shareUnderMutex`
   (`admitsCapture .unmodeled .shareUnderMutex received = none`).
3. Every `DeclaredTag` that maps to `Kind.unmodeled` is likewise refused
   fail-closed at `shareUnderMutex`.
4. The full declared-crossing place gate admits `(p, m)` if and only if the
   place is a modeled `protectedResource` bound to `p` and protected by `m`;
   an unmodeled place is never admitted, while a modeled `protectedResource`
   crossing succeeds.
-/

namespace QCore.MutexShareCrossUnmodeledPlace

open QCore.Transferability
open QCore.MutexShareCrossArms

/-! ## 1. Payload place classification at `lower_declared_share` -/

/-- The sorts of resolved bindings that can appear at the payload position
    `PLACE` of `thread scope NAME share PLACE under MUTEX { ... }` after name
    resolution (`Q013`). -/
inductive DeclaredPlaceSort where
  /-- `let NAME = protected ...;` (tracked in `state.resource_of`). -/
  | protectedResource
  /-- `let NAME = mutex guards ...;` (tracked in `state.mutex_of`). -/
  | mutexGeneration
  /-- `let NAME = fact RESOURCE;` (tracked in `state.fact_resource`). -/
  | refinementFact
  /-- `with lock MUTEX as GUARD` (tracked in enclosing `Section`). -/
  | sectionGuard
  /-- `let NAME = borrow RESOURCE with GUARD;` (tracked in `state.borrows`). -/
  | guardBorrow
  /-- Any other resolved non-resource, non-mutex binding in lexical scope. -/
  | otherDeclaredBinding
  deriving DecidableEq, Repr

/-- Mirrors `lower_declared_share`'s three-way classification of `resource_name`
    in `crates/qcore-frontend/src/source_mutex.rs`. -/
def classifyDeclaredPlace : DeclaredPlaceSort → Kind
  | .protectedResource => .protectedResource
  | .mutexGeneration => .mutexGeneration
  | .refinementFact => .unmodeled
  | .sectionGuard => .unmodeled
  | .guardBorrow => .unmodeled
  | .otherDeclaredBinding => .unmodeled

/-- `TransferKind.unmodeled` is reachable from declared third-sort bindings
    (refinement facts, section guards, and guard-derived borrows) that pass
    name resolution. -/
theorem unmodeled_branch_is_reachable_from_declared_bindings :
    classifyDeclaredPlace .refinementFact = .unmodeled ∧
    classifyDeclaredPlace .sectionGuard = .unmodeled ∧
    classifyDeclaredPlace .guardBorrow = .unmodeled ∧
    classifyDeclaredPlace .otherDeclaredBinding = .unmodeled := by
  decide

/-- Every declared place sort maps into the three-element `fedKinds` vocabulary
    fed to `admits_capture` by `lower_declared_share`. -/
theorem classifyDeclaredPlace_mem_fedKinds (s : DeclaredPlaceSort) :
    classifyDeclaredPlace s ∈ fedKinds := by
  cases s <;> decide

/-! ## 2. Fail-closed refusal of `Kind.unmodeled` at mutex share crossings -/

/-- `Kind.unmodeled` is classified as never transferable with reason
    `NotTransferable.unmodeledType`. -/
theorem unmodeled_transferable_never :
    transferable .unmodeled = .never .unmodeledType := by
  decide

/-- `Kind.unmodeled` is refused under every transfer mode in `allModes`. -/
theorem unmodeled_refused_under_all_modes :
    ∀ m ∈ allModes, admits .unmodeled m = none := by
  decide

/-- `Kind.unmodeled` is refused fail-closed at `shareUnderMutex` for every
    received kind in `allKinds`. -/
theorem unmodeled_capture_refused_under_mutex_share :
    ∀ received ∈ allKinds,
      admitsCapture .unmodeled .shareUnderMutex received = none := by
  decide

/-- Unrestricted version over any `received : Kind`, using completeness of
    `allKinds`. -/
theorem unmodeled_capture_refused_for_any_received (received : Kind) :
    admitsCapture .unmodeled .shareUnderMutex received = none :=
  unmodeled_capture_refused_under_mutex_share received (kindInventoryIsComplete received)

/-- Every declared-type tag that lowers to `Kind.unmodeled` is refused
    fail-closed at a `shareUnderMutex` crossing. -/
theorem unmodeled_declared_tags_refused_under_mutex_share :
    ∀ t ∈ allTags,
      ofDeclaredTag t = .unmodeled →
        admitsCapture (ofDeclaredTag t) .shareUnderMutex .mutexShare = none := by
  decide

/-- Any declared place sort classified as `Kind.unmodeled` is refused
    fail-closed by `admitsCapture`. -/
theorem unmodeled_declared_place_refused (s : DeclaredPlaceSort)
    (h : classifyDeclaredPlace s = .unmodeled) :
    admitsCapture (classifyDeclaredPlace s) .shareUnderMutex .mutexShare = none := by
  rw [h]
  exact unmodeled_capture_refused_for_any_received .mutexShare

/-- All third-sort bindings (`refinementFact`, `sectionGuard`, `guardBorrow`,
    `otherDeclaredBinding`) are refused fail-closed by `admitsCapture`. -/
theorem third_sort_bindings_refused_fail_closed :
    admitsCapture (classifyDeclaredPlace .refinementFact) .shareUnderMutex .mutexShare = none ∧
    admitsCapture (classifyDeclaredPlace .sectionGuard) .shareUnderMutex .mutexShare = none ∧
    admitsCapture (classifyDeclaredPlace .guardBorrow) .shareUnderMutex .mutexShare = none ∧
    admitsCapture (classifyDeclaredPlace .otherDeclaredBinding) .shareUnderMutex .mutexShare = none := by
  decide

/-! ## 3. Declared-crossing place gate and modeled vs. unmodeled contrast -/

/-- Outcome of the declared-crossing place gate in `lower_declared_share`. -/
inductive CrossingPlaceDecision where
  | admitted (payload mutex : Nat)
  | refusedUnmodeledPlace
  | refusedNonValuePlace
  | refusedJudgmentOther
  | refusedMissingPayloadBinding
  | refusedMissingOrMismatchedMutex
  deriving DecidableEq, Repr

/-- Whether a crossing-place decision admits the crossing. -/
def CrossingPlaceDecision.isAdmitted : CrossingPlaceDecision → Bool
  | .admitted _ _ => true
  | _ => false

/-- Models `lower_declared_share`'s classification, `admits_capture` gate,
    payload-binding lookup, and mutex-protection check. -/
def decideCrossingPlace
    (sort : DeclaredPlaceSort)
    (payloadId : Option Nat)
    (mutexId : Nat)
    (protects : Nat → Option Nat) : CrossingPlaceDecision :=
  let place := classifyDeclaredPlace sort
  match admitsCapture place .shareUnderMutex .mutexShare with
  | none =>
      match place with
      | .unmodeled => .refusedUnmodeledPlace
      | .mutexGeneration => .refusedNonValuePlace
      | _ => .refusedJudgmentOther
  | some (.shareUnderMutex .checkedMutex) =>
      match payloadId with
      | none => .refusedMissingPayloadBinding
      | some p =>
          if protects mutexId == some p then
            .admitted p mutexId
          else
            .refusedMissingOrMismatchedMutex
  | some _ => .refusedJudgmentOther

/-- Master characterization: a declared crossing is admitted with `(p, m)` if
    and only if the place is a modeled `protectedResource` bound to `p` and
    protected by `m`. -/
theorem crossing_admitted_iff_modeled_protected_resource
    (sort : DeclaredPlaceSort) (payloadId : Option Nat) (mutexId : Nat)
    (protects : Nat → Option Nat) (p m : Nat) :
    decideCrossingPlace sort payloadId mutexId protects = .admitted p m ↔
      sort = .protectedResource ∧
      payloadId = some p ∧
      mutexId = m ∧
      protects m = some p := by
  cases sort with
  | protectedResource =>
      unfold decideCrossingPlace
      simp only [classifyDeclaredPlace, theAdmittingCaseExists, true_and]
      cases payloadId with
      | none => simp
      | some p0 =>
          cases hProt : (protects mutexId == some p0) with
          | false =>
              have hNe : protects mutexId ≠ some p0 := by
                simpa [beq_eq_false_iff_ne] using hProt
              simp only [hProt, Bool.false_eq_true, ↓reduceIte, reduceCtorEq, false_iff, not_and]
              intro hp hm hEq
              cases hp
              cases hm
              exact hNe hEq
          | true =>
              have hEq : protects mutexId = some p0 := by
                simpa [beq_iff_eq] using hProt
              simp only [hProt, ↓reduceIte, CrossingPlaceDecision.admitted.injEq,
                Option.some.injEq]
              constructor
              · rintro ⟨rfl, rfl⟩
                exact ⟨rfl, rfl, hEq⟩
              · rintro ⟨rfl, rfl, _⟩
                exact ⟨rfl, rfl⟩
  | mutexGeneration =>
      simp [decideCrossingPlace, classifyDeclaredPlace, admitsCapture, admits, transferable]
  | refinementFact =>
      simp [decideCrossingPlace, classifyDeclaredPlace, admitsCapture, admits, transferable]
  | sectionGuard =>
      simp [decideCrossingPlace, classifyDeclaredPlace, admitsCapture, admits, transferable]
  | guardBorrow =>
      simp [decideCrossingPlace, classifyDeclaredPlace, admitsCapture, admits, transferable]
  | otherDeclaredBinding =>
      simp [decideCrossingPlace, classifyDeclaredPlace, admitsCapture, admits, transferable]

/-- Fail-closed negative theorem: any unmodeled place reaching a declared mutex
    share crossing is refused as `.refusedUnmodeledPlace` and is never admitted,
    regardless of `payloadId`, `mutexId`, or `protects`. -/
theorem unmodeled_place_never_admitted
    (sort : DeclaredPlaceSort) (payloadId : Option Nat) (mutexId : Nat)
    (protects : Nat → Option Nat)
    (h : classifyDeclaredPlace sort = .unmodeled) :
    decideCrossingPlace sort payloadId mutexId protects = .refusedUnmodeledPlace ∧
    (decideCrossingPlace sort payloadId mutexId protects).isAdmitted = false := by
  unfold decideCrossingPlace
  rw [h]
  simp [admitsCapture, admits, transferable, CrossingPlaceDecision.isAdmitted]

/-- Positive control: a modeled `protectedResource` bound to payload `1` under
    its protecting mutex `1` is admitted. -/
theorem modeled_protected_resource_admitted :
    decideCrossingPlace .protectedResource (some 1) 1
      (fun m => if m == 1 then some 1 else none) = .admitted 1 1 := by
  decide

/-- Direct contrast between modeled and unmodeled places at the transferability
    gate: `protectedResource` admits under `checkedMutex`, while `unmodeled` is
    refused (`none`). -/
theorem modeled_vs_unmodeled_contrast :
    admitsCapture .protectedResource .shareUnderMutex .mutexShare
      = some (.shareUnderMutex .checkedMutex) ∧
    admitsCapture .unmodeled .shareUnderMutex .mutexShare = none :=
  ⟨theAdmittingCaseExists, unmodeled_capture_refused_for_any_received .mutexShare⟩

end QCore.MutexShareCrossUnmodeledPlace
