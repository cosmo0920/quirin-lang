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

import QCore.PointerStore

/-!
# Static-result call pointer stores (card K3-STATIC-RESULT-POINTER-STORES, rule 10v amended)

The abstract rule implemented by
`crates/qcore-c-gateway/src/pointer_store_static_call.rs`
(`classify_contract`, `admits_static_result_store`, `peel_direct_call`) and its
lowering in `legacy_static_result_pointer_store.rs` and `pointer_store.rs`.

Production code such as `rd_kafka_sasl_scram_conf_validate` stores static
digest descriptors (`EVP_sha1()`, `EVP_sha256()`, `EVP_sha512()`) into nested
pointer members (`rk->rk_conf.sasl.scram_evp = EVP_sha256();`). These callees
carry an active, non-held, non-withdrawn contract declaring
`ResourceReturnMode::None` with every parameter `Borrowed` and no
custody-transferring side clauses.

This module proves that:
* admitting a `staticNone` call result into a pointer member of an untracked
  owner (with no tracked old value and no const-dropped base) preserves the
  resource frame (`live`, `links`), introduces no tracked alias, and causes no
  double release or leak;
* every non-`staticNone` call — `owned`, `derived`, `reallocated`,
  `otherReturn`, `effectfulParams` (e.g. a `None`-returning callee that also
  releases or consumes a parameter), and `uncontractedOrHeld` (uncontracted,
  held, or withdrawn) — is refused fail-closed;
* a tracked owner, unresolved owner, tracked old value, or const-dropped base
  is refused fail-closed even for a `staticNone` callee.

## What this is not

A model of Clang or of OpenSSL's implementation. Faithful Clang AST extraction
and contract accuracy are trust boundary 28 premises; `decisionVectors` binds
the Rust `DECISION_VECTORS` table mechanically.
-/

namespace QCore.StaticResultPointerStores

open QCore.PointerStore (OwnerClass Facts oldValueFree overwrite releaseThrough)

/-! ## Callee contract classification -/

/-- The contract class of a direct callee in a pointer-store RHS, mirroring
`pointer_store_static_call::CallContractKind`. -/
inductive CallContractKind where
  | staticNone
  | owned
  | derived
  | reallocated
  | otherReturn
  | effectfulParams
  | uncontractedOrHeld
  deriving DecidableEq, Repr

/-- Whether the callee's contract guarantees a custody-free static result with
no custody-transferring parameter or side clause. -/
def CallContractKind.isStaticNone : CallContractKind → Bool
  | .staticNone => true
  | _ => false

/-- The identities added to the projection by storing a call's result: none
for `staticNone`. -/
def callResultIdentities : CallContractKind → List Nat
  | .staticNone => []
  | _ => [0]

/-! ## Admission decision -/

/-- Pure admission predicate, mirroring
`pointer_store_static_call::admits_static_result_store`. -/
def admitsStaticResultStore
    (callKind : CallContractKind)
    (owner : OwnerClass)
    (oldValueTracked : Bool)
    (constDropped : Bool) : Bool :=
  callKind.isStaticNone && (owner == .untracked) && !oldValueTracked && !constDropped

/-- The decision vectors shared mechanically with Rust's `DECISION_VECTORS`. -/
def decisionVectors : List (CallContractKind × OwnerClass × Bool × Bool × Bool) := [
  (.staticNone, .untracked, false, false, true),
  (.staticNone, .tracked, false, false, false),
  (.staticNone, .unresolved, false, false, false),
  (.staticNone, .untracked, true, false, false),
  (.staticNone, .untracked, false, true, false),
  (.owned, .untracked, false, false, false),
  (.derived, .untracked, false, false, false),
  (.reallocated, .untracked, false, false, false),
  (.otherReturn, .untracked, false, false, false),
  (.effectfulParams, .untracked, false, false, false),
  (.uncontractedOrHeld, .untracked, false, false, false)
]

theorem decision_vectors_hold :
    decisionVectors.all (fun (k, o, oldT, cd, expected) =>
      admitsStaticResultStore k o oldT cd == expected) = true := by
  decide

/-- Admission holds if and only if the callee is `staticNone`, the owner is
`untracked`, the old value is untracked, and the base is not const-dropped. -/
theorem admitted_iff
    (k : CallContractKind) (o : OwnerClass) (oldT cd : Bool) :
    admitsStaticResultStore k o oldT cd = true ↔
      (k = .staticNone ∧ o = .untracked ∧ oldT = false ∧ cd = false) := by
  cases k <;> cases o <;> cases oldT <;> cases cd <;> simp [admitsStaticResultStore, CallContractKind.isStaticNone]

/-! ## Fail-closed refusals for non-static call kinds -/

theorem owned_call_refuses (o : OwnerClass) (oldT cd : Bool) :
    admitsStaticResultStore .owned o oldT cd = false := by
  rfl

theorem derived_call_refuses (o : OwnerClass) (oldT cd : Bool) :
    admitsStaticResultStore .derived o oldT cd = false := by
  rfl

theorem reallocated_call_refuses (o : OwnerClass) (oldT cd : Bool) :
    admitsStaticResultStore .reallocated o oldT cd = false := by
  rfl

theorem other_return_call_refuses (o : OwnerClass) (oldT cd : Bool) :
    admitsStaticResultStore .otherReturn o oldT cd = false := by
  rfl

theorem effectful_params_call_refuses (o : OwnerClass) (oldT cd : Bool) :
    admitsStaticResultStore .effectfulParams o oldT cd = false := by
  rfl

theorem uncontracted_or_held_call_refuses (o : OwnerClass) (oldT cd : Bool) :
    admitsStaticResultStore .uncontractedOrHeld o oldT cd = false := by
  rfl

theorem tracked_owner_refuses (k : CallContractKind) (oldT cd : Bool) :
    admitsStaticResultStore k .tracked oldT cd = false := by
  cases k <;> cases oldT <;> cases cd <;> rfl

theorem unresolved_owner_refuses (k : CallContractKind) (oldT cd : Bool) :
    admitsStaticResultStore k .unresolved oldT cd = false := by
  cases k <;> cases oldT <;> cases cd <;> rfl

theorem tracked_old_value_refuses (k : CallContractKind) (o : OwnerClass) (cd : Bool) :
    admitsStaticResultStore k o true cd = false := by
  cases k <;> cases o <;> cases cd <;> rfl

theorem const_dropped_base_refuses (k : CallContractKind) (o : OwnerClass) (oldT : Bool) :
    admitsStaticResultStore k o oldT true = false := by
  cases k <;> cases o <;> cases oldT <;> rfl

/-! ## Store transition and frame preservation -/

/-- State transition of a static-result pointer store: `some (overwrite f)` on
admission, `none` on refusal (fallback to the gate's refusal). -/
def storeStaticCall
    (f : Facts)
    (k : CallContractKind)
    (o : OwnerClass)
    (cd : Bool) : Option Facts :=
  if admitsStaticResultStore k o (!oldValueFree f) cd then
    some (overwrite f)
  else
    none

/-- Frame preservation: an admitted static-result call store leaves every live
obligation and field link unchanged and introduces no tracked identity. -/
theorem frame_preserved
    (f g : Facts) (k : CallContractKind) (o : OwnerClass) (cd : Bool)
    (h : storeStaticCall f k o cd = some g) :
    g.live = f.live ∧ g.links = f.links ∧ callResultIdentities k = [] := by
  unfold storeStaticCall at h
  split at h
  · rename_i hadm
    cases h
    have hk := ((admitted_iff k o (!oldValueFree f) cd).mp hadm).1
    subst hk
    exact ⟨rfl, rfl, rfl⟩
  · cases h

/-- No obligation is lost on overwrite and no leak is introduced: the old value
carried no tracked identity, the owner is untracked, and every live site before
the store remains live afterwards. -/
theorem no_leak_or_lost_obligation
    (f g : Facts) (k : CallContractKind) (o : OwnerClass) (cd : Bool)
    (h : storeStaticCall f k o cd = some g) :
    oldValueFree f = true ∧ o = .untracked ∧ ∀ site, site ∈ f.live → site ∈ g.live := by
  unfold storeStaticCall at h
  split at h
  · rename_i hadm
    cases h
    have hparts := (admitted_iff k o (!oldValueFree f) cd).mp hadm
    have hfree : oldValueFree f = true := by
      cases hf : oldValueFree f
      · simp [hf] at hparts
      · rfl
    exact ⟨hfree, hparts.2.1, fun _ hs => hs⟩
  · cases h

/-- No alias or double-release is introduced: after an admitted store, any
release through the stored place names no tracked identity. -/
theorem no_alias_introduced
    (f g : Facts) (k : CallContractKind) (o : OwnerClass) (cd : Bool) (place : Nat)
    (h : storeStaticCall f k o cd = some g) :
    releaseThrough g place = [] := by
  unfold storeStaticCall at h
  split at h
  · cases h; simp [releaseThrough, overwrite]
  · cases h

/-- Non-`staticNone` calls always fail closed at the store transition. -/
theorem non_static_call_store_refuses
    (f : Facts) (k : CallContractKind) (o : OwnerClass) (cd : Bool)
    (hk : k ≠ .staticNone) :
    storeStaticCall f k o cd = none := by
  unfold storeStaticCall
  have hfalse : admitsStaticResultStore k o (!oldValueFree f) cd = false := by
    cases k <;> cases o <;> cases oldValueFree f <;> cases cd <;> simp_all [admitsStaticResultStore, CallContractKind.isStaticNone]
  simp [hfalse]

end QCore.StaticResultPointerStores
