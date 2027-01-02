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

import QCore.SubObjectStore

/-!
# Tracked identity stored into a record keeps its refusal (card W45-SUB-OBJECT-STORE-OWNED-VALUE)

Formalizes the soundness boundary for storing an owned or tracked identity
into a record member via `W45-SUB-OBJECT-STORES` (`legacy_sub_object_store.rs`)
or `CG11-POINTER-VALUED-STORES` (`pointer_store.rs` / `legacy_pointer_store.rs`).

Every tracked value — an owned local pointer (`s.p = p`, `r->p = p`), an
aliased owned local (`q = p; s.p = q`), a derived pointer (`d = x_derive(p);
s.p = d`), an owned/derived/reallocated call result (`s.p = x_alloc(8)`,
`r->p = x_alloc(8)`), or an unknown/poisoned binding — refuses fail-closed on
sub-object store:

1. No such store is admitted (`Outcome.refused`, verdict `Verdict.unknown`,
   never `Verdict.safe`).
2. The fallback hands on every target of the stored value by marking it
   `unresolved` without changing any resource `status`, withdrawing any false
   leak claim while keeping the function non-`Safe`.
3. Releasing an identity after storing it into a caller-visible record
   (`r->p = p; x_free(p);`) composes with the store's `Unknown` refusal and is
   never `Safe`.
4. Custody-neutral values (`NULL`, string literals, `None`-result all-borrowed
   calls) into an admissible base remain admitted and custody-neutral.
-/

namespace QCore.SubObjectStoreOwnedValue

open QCore.IndirectScalarAccess (State Binding Derivation Flags resolves)
open QCore.SubObjectStore
  (Destination Value Outcome ResultMode tracked baseOk storesNoIdentity forget
   store handOn admitsCall)

/-- Four-value verdict lattice (`Safe < Pending < Unknown < Unsafe`, spec §L21.2). -/
inductive Verdict where
  | safe
  | pending
  | unknown
  | violated
  deriving DecidableEq, Repr

/-- Join on the four-value verdict lattice (`Safe < Pending < Unknown < Unsafe`). -/
def Verdict.join (a b : Verdict) : Verdict :=
  match a, b with
  | .violated, _ | _, .violated => .violated
  | .unknown, _ | _, .unknown => .unknown
  | .pending, _ | _, .pending => .pending
  | .safe, .safe => .safe

/-- Result of executing one sub-object store step (admitted or fail-closed
fallback with hand-on). -/
structure StepResult where
  state : State
  verdict : Verdict

/-- Execute a `SubObjectStore` step with fail-closed fallback and hand-on. -/
def stepStore (s : State) (d : Destination) (v : Value) : StepResult :=
  match store s d v with
  | .admitted s' => ⟨s', .safe⟩
  | .refused => ⟨handOn s v, .unknown⟩

/-- Execute a call-valued `SubObjectStore` step (`StoredValue::Call`):
1. Classifier checks `admitsCall mode borrowed`. Any non-`None` result or
   non-borrowed parameter refuses immediately (`Unknown`).
2. Even after the call binds `tempName`, transfer checks `baseOk` and
   `storesNoIdentity sPost tempName`; on failure it marks `tempName`'s targets
   unresolved (`handOn`) and refuses (`Unknown`). -/
def stepCallStore (sPost : State) (d : Destination) (tempName : Nat)
    (mode : ResultMode) (borrowed : Bool) : StepResult :=
  if !admitsCall mode borrowed then
    ⟨handOn sPost (.name tempName), .unknown⟩
  else
    stepStore sPost d (.name tempName)

/-- Whether a site is a leak candidate at exit: live, not released, not
escaped, and NOT marked unresolved by a refused hand-on. -/
def isLeakCandidate (s : State) (site : Nat) : Bool :=
  match s.status site with
  | some flags => flags.live && !flags.released && !flags.escaped && !s.unresolved site
  | none => false

/-- Abstract effect of a subsequent release statement `x_free(n)` on the state
after a store into a caller-visible record (`r->p = p; x_free(p);`), returning
the release's own verdict and composing it with the prior step's verdict. -/
def releaseAfterStore (s : State) (d : Destination) (n : Nat)
    (releaseVerdict : State → Verdict) : Verdict :=
  let afterStore := stepStore s d (.name n)
  Verdict.join afterStore.verdict (releaseVerdict afterStore.state)

/-! ## Verdict lattice properties -/

theorem verdict_join_unknown_never_safe (v : Verdict) :
    Verdict.join .unknown v ≠ .safe := by
  cases v <;> decide

theorem verdict_join_never_safe_of_left (a b : Verdict) (ha : a ≠ .safe) :
    Verdict.join a b ≠ .safe := by
  cases a <;> cases b <;> simp_all [Verdict.join]

/-! ## Fail-closed refusal for all tracked value classes -/

/-- A local owned pointer (`derivation = .identity`, `site ∈ b.targets`)
refuses fail-closed on sub-object store, hands on `site` as `unresolved`,
preserves all statuses, and yields verdict `Unknown` (never `Safe`). -/
theorem local_owned_store_refuses_and_hands_on (s : State) (d : Destination)
    (p site : Nat) (b : Binding)
    (hb : s.binding p = some b) (hmem : site ∈ b.targets)
    (_hderiv : b.derivation = .identity) :
    store s d (.name p) = .refused ∧
    (stepStore s d (.name p)).verdict = .unknown ∧
    (stepStore s d (.name p)).verdict ≠ .safe ∧
    (stepStore s d (.name p)).state.unresolved site = true ∧
    (stepStore s d (.name p)).state.status = s.status := by
  have href : store s d (.name p) = .refused :=
    QCore.SubObjectStore.a_stored_identity_keeps_the_refusal s d p site b hb hmem
  refine ⟨href, ?_, ?_, ?_, ?_⟩
  · simp [stepStore, href]
  · simp [stepStore, href]
  · simp [stepStore, href, QCore.SubObjectStore.the_fallback_marks_the_stored_identity s p site b hb hmem]
  · simp [stepStore, href, QCore.SubObjectStore.the_fallback_changes_no_status]

/-- An aliased owned pointer (`q` sharing `p`'s binding) refuses fail-closed,
hands on `site`, and never yields `Safe`. -/
theorem aliased_owned_store_refuses_and_hands_on (s : State) (d : Destination)
    (p q site : Nat) (b : Binding)
    (hp : s.binding p = some b) (halias : s.binding q = s.binding p)
    (hmem : site ∈ b.targets) :
    store s d (.name q) = .refused ∧
    (stepStore s d (.name q)).verdict = .unknown ∧
    (stepStore s d (.name q)).verdict ≠ .safe ∧
    (stepStore s d (.name q)).state.unresolved site = true := by
  have hq : s.binding q = some b := by rw [halias, hp]
  have href : store s d (.name q) = .refused :=
    QCore.SubObjectStore.a_stored_identity_keeps_the_refusal s d q site b hq hmem
  refine ⟨href, ?_, ?_, ?_⟩
  · simp [stepStore, href]
  · simp [stepStore, href]
  · simp [stepStore, href, QCore.SubObjectStore.the_fallback_marks_the_stored_identity s q site b hq hmem]

/-- A derived pointer (`derivation = .derived`, `site ∈ b.targets`) refuses
fail-closed on sub-object store, hands on `site`, and never yields `Safe`. -/
theorem derived_pointer_store_refuses_and_hands_on (s : State) (d : Destination)
    (dPtr site : Nat) (b : Binding)
    (hb : s.binding dPtr = some b) (hmem : site ∈ b.targets)
    (_hderiv : b.derivation = .derived) :
    store s d (.name dPtr) = .refused ∧
    (stepStore s d (.name dPtr)).verdict = .unknown ∧
    (stepStore s d (.name dPtr)).verdict ≠ .safe ∧
    (stepStore s d (.name dPtr)).state.unresolved site = true := by
  have href : store s d (.name dPtr) = .refused :=
    QCore.SubObjectStore.a_stored_identity_keeps_the_refusal s d dPtr site b hb hmem
  refine ⟨href, ?_, ?_, ?_⟩
  · simp [stepStore, href]
  · simp [stepStore, href]
  · simp [stepStore, href, QCore.SubObjectStore.the_fallback_marks_the_stored_identity s dPtr site b hb hmem]

/-- An owned, derived, or reallocated call result (`mode ≠ .none`) is refused
by the classifier (`admitsCall = false`), yields verdict `Unknown` (never
`Safe`), and hands on any site bound to the temporary. -/
theorem owned_call_result_classifier_refuses (sPost : State) (d : Destination)
    (tempName : Nat) (mode : ResultMode) (borrowed : Bool)
    (hmode : mode ≠ .none) :
    admitsCall mode borrowed = false ∧
    (stepCallStore sPost d tempName mode borrowed).verdict = .unknown ∧
    (stepCallStore sPost d tempName mode borrowed).verdict ≠ .safe := by
  have hadm : admitsCall mode borrowed = false :=
    QCore.SubObjectStore.a_custody_result_keeps_the_refusal mode borrowed hmode
  refine ⟨hadm, ?_, ?_⟩
  · simp [stepCallStore, hadm]
  · simp [stepCallStore, hadm]

/-- Even at transfer time, if `STORE_TEMPORARY` carries a tracked target,
`stepCallStore` refuses, marks the target unresolved, and never yields `Safe`. -/
theorem owned_call_result_transfer_fallback_hands_on (sPost : State) (d : Destination)
    (tempName site : Nat) (b : Binding) (mode : ResultMode) (borrowed : Bool)
    (hb : sPost.binding tempName = some b) (hmem : site ∈ b.targets) :
    (stepCallStore sPost d tempName mode borrowed).verdict = .unknown ∧
    (stepCallStore sPost d tempName mode borrowed).verdict ≠ .safe ∧
    (stepCallStore sPost d tempName mode borrowed).state.unresolved site = true := by
  unfold stepCallStore
  by_cases hadm : admitsCall mode borrowed = true
  · have href : store sPost d (.name tempName) = .refused :=
      QCore.SubObjectStore.a_stored_identity_keeps_the_refusal sPost d tempName site b hb hmem
    simp only [hadm, Bool.not_true, Bool.false_eq_true, ite_false, stepStore, href]
    exact ⟨trivial, by decide,
      QCore.SubObjectStore.the_fallback_marks_the_stored_identity sPost tempName site b hb hmem⟩
  · simp only [hadm, Bool.not_false, ite_true]
    exact ⟨trivial, by decide,
      QCore.SubObjectStore.the_fallback_marks_the_stored_identity sPost tempName site b hb hmem⟩

/-- Storing any pointer value into a tracked record destination (`r->p = v` with
`tracked s r = true`) refuses fail-closed and never yields `Safe`. -/
theorem tracked_record_destination_refuses (s : State) (d : Destination) (v : Value)
    (r : Nat) (hr : d.base = some r) (hp : d.pointerMember = true)
    (ht : tracked s r = true) :
    store s d v = .refused ∧
    (stepStore s d v).verdict = .unknown ∧
    (stepStore s d v).verdict ≠ .safe := by
  have href : store s d v = .refused :=
    QCore.SubObjectStore.a_pointer_store_through_a_tracked_base_refuses s d v r hr hp ht
  exact ⟨href, by simp [stepStore, href], by simp [stepStore, href]⟩

/-- An unknown (poisoned) binding refuses fail-closed and never yields `Safe`. -/
theorem unknown_value_store_refuses_and_never_safe (s : State) (d : Destination)
    (n : Nat) (b : Binding) (hb : s.binding n = some b) (hu : b.unknown = true) :
    store s d (.name n) = .refused ∧
    (stepStore s d (.name n)).verdict = .unknown ∧
    (stepStore s d (.name n)).verdict ≠ .safe := by
  have href : store s d (.name n) = .refused :=
    QCore.SubObjectStore.an_unknown_value_refuses s d n b hb hu
  exact ⟨href, by simp [stepStore, href], by simp [stepStore, href]⟩

/-! ## No false leak and release-after-escape is never Safe -/

/-- The refused hand-on withdraws the leak claim for every target of the stored
value: no false leak is reported for an identity handed on by a refused store. -/
theorem refused_store_withdraws_leak_claim (s : State) (d : Destination)
    (n site : Nat) (b : Binding) (hb : s.binding n = some b) (hmem : site ∈ b.targets) :
    isLeakCandidate (stepStore s d (.name n)).state site = false := by
  have href : store s d (.name n) = .refused :=
    QCore.SubObjectStore.a_stored_identity_keeps_the_refusal s d n site b hb hmem
  have hunres : (handOn s (.name n)).unresolved site = true :=
    QCore.SubObjectStore.the_fallback_marks_the_stored_identity s n site b hb hmem
  simp [stepStore, href, isLeakCandidate, hunres]
  cases (handOn s (.name n)).status site <;> rfl

/-- Releasing an identity after storing it into a caller-visible record
(`r->p = p; x_free(p);`) is never `Safe`, regardless of what verdict the
subsequent release produces. -/
theorem release_after_store_into_caller_record_never_safe (s : State) (d : Destination)
    (p site : Nat) (b : Binding) (hb : s.binding p = some b) (hmem : site ∈ b.targets)
    (releaseVerdict : State → Verdict) :
    releaseAfterStore s d p releaseVerdict ≠ .safe := by
  have href : store s d (.name p) = .refused :=
    QCore.SubObjectStore.a_stored_identity_keeps_the_refusal s d p site b hb hmem
  unfold releaseAfterStore stepStore
  simp only [href]
  exact verdict_join_unknown_never_safe _

/-! ## Positive controls -/

/-- Storing `NULL` or a string literal into a valid destination is admitted
with verdict `Safe` and forgets only the destination place. -/
theorem neutral_untracked_store_admitted (s : State) (d : Destination)
    (hbase : baseOk s d = true) :
    stepStore s d .untracked = ⟨forget s d.place, .safe⟩ := by
  simp [stepStore, store, hbase]

/-- Storing a `None`-result, all-borrowed call whose temporary carries no
tracked identity into a valid destination is admitted with verdict `Safe`. -/
theorem static_none_call_store_admitted (sPost : State) (d : Destination) (tempName : Nat)
    (hbase : baseOk sPost d = true) (hno : storesNoIdentity sPost tempName = true) :
    stepCallStore sPost d tempName .none true = ⟨forget sPost d.place, .safe⟩ := by
  simp [stepCallStore, admitsCall, stepStore, store, hbase, hno]

/-! ## Non-vacuity concrete witnesses -/

/-- Concrete state:
- name 0 (`p`): owned local, live site 7 (`.identity`)
- name 1 (`q`): alias of `p`, live site 7 (`.identity`)
- name 2 (`d`): derived pointer from `p`, live site 7 (`.derived`)
- name 3 (`r`): tracked record pointer, live site 9 (`.identity`)
- name 4 (`h`): caller-visible formal record pointer (unbound)
- name 5 (`t`): untracked local pointer (unbound)
- name 6 (`tmp`): temporary holding owned call result, live site 11 (`.identity`) -/
def sampleState : State :=
  { binding := fun n =>
      if n = 0 then some ⟨[7], false, false, .identity⟩
      else if n = 1 then some ⟨[7], false, false, .identity⟩
      else if n = 2 then some ⟨[7], false, false, .derived⟩
      else if n = 3 then some ⟨[9], false, false, .identity⟩
      else if n = 6 then some ⟨[11], false, false, .identity⟩
      else none
    status := fun site =>
      if site = 7 || site = 9 || site = 11 then some ⟨true, false, false⟩
      else none
    nullable := fun _ => false
    unresolved := fun _ => false
    rest := ⟨0, 0, 0⟩ }

def localRecordDest : Destination := ⟨none, 100, true⟩
def trackedRecordDest : Destination := ⟨some 3, 101, true⟩
def callerRecordDest : Destination := ⟨some 4, 102, true⟩

theorem witness_local_owned_into_local_record_refused :
    (stepStore sampleState localRecordDest (.name 0)).verdict = .unknown ∧
    (stepStore sampleState localRecordDest (.name 0)).state.unresolved 7 = true := by
  decide

theorem witness_local_owned_into_tracked_record_refused :
    (stepStore sampleState trackedRecordDest (.name 0)).verdict = .unknown ∧
    (stepStore sampleState trackedRecordDest (.name 0)).state.unresolved 7 = true := by
  decide

theorem witness_aliased_owned_refused :
    (stepStore sampleState localRecordDest (.name 1)).verdict = .unknown ∧
    (stepStore sampleState localRecordDest (.name 1)).state.unresolved 7 = true := by
  decide

theorem witness_derived_pointer_refused :
    (stepStore sampleState callerRecordDest (.name 2)).verdict = .unknown ∧
    (stepStore sampleState callerRecordDest (.name 2)).state.unresolved 7 = true := by
  decide

theorem witness_owned_call_result_refused :
    (stepCallStore sampleState localRecordDest 6 .owned true).verdict = .unknown ∧
    (stepCallStore sampleState localRecordDest 6 .owned true).state.unresolved 11 = true := by
  decide

theorem witness_release_after_escape_never_safe :
    releaseAfterStore sampleState callerRecordDest 0 (fun _ => .safe) ≠ .safe := by
  decide

theorem witness_null_store_into_caller_record_safe :
    (stepStore sampleState callerRecordDest .untracked).verdict = .safe := by
  decide

theorem witness_static_none_call_into_caller_record_safe :
    (stepCallStore sampleState callerRecordDest 5 .none true).verdict = .safe := by
  decide

end QCore.SubObjectStoreOwnedValue
