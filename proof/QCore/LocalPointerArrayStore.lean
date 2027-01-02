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
# Local Pointer-Array Element Stores (`QCore.LocalPointerArrayStore`)

Formalizes card **W45-LOCAL-POINTER-ARRAY-STORE** in
`crates/qcore-c-gateway/src/legacy_sub_object_store.rs` and
`crates/qcore-c-gateway/src/legacy_classify.rs`.

A store `A[I] = RHS` is admitted iff:
1. `A` is a function-local, non-formal, non-static, non-volatile, non-atomic
   single-level pointer array (`char *labels[N]`), and `I` is a pure scalar
   index expression.
2. Every base/chain dereferenced by `RHS` resolves on the current state.
3. `RHS` carries no tracked or unknown ownership identity (`storesNoIdentity`).
   Unlike a store into a caller-owned record, storing a non-tracked formal
   pointer into a local stack array does not escape the formal into a caller
   record.
-/

namespace QCore.LocalPointerArrayStore

structure ArrayDecl where
  isFormal : Bool
  stars : Nat
  dimensions : Nat
  isStaticOrExtern : Bool
  isVolatileOrAtomic : Bool
  deriving DecidableEq, Repr

/-- `legacy_sub_object_store::RecordRoots::read` admission for `LocalPointerArray`. -/
def isLocalPointerArray (d : ArrayDecl) : Bool :=
  !d.isFormal && d.stars == 1 && d.dimensions == 1 &&
  !d.isStaticOrExtern && !d.isVolatileOrAtomic

inductive RhsKind where
  | literalOrNull
  | name (targetsEmpty : Bool) (unknown : Bool)
  | staticNoneCall (resultTargetsEmpty : Bool) (resultUnknown : Bool)
  | memberRead (basesResolve : Bool) (chainsResolve : Bool)
  | literalTernary (condBasesResolve : Bool) (condChainsResolve : Bool)
  | unsupported
  deriving DecidableEq, Repr

def rhsAdmitted : RhsKind → Bool
  | .literalOrNull => true
  | .name targetsEmpty unknown => targetsEmpty && !unknown
  | .staticNoneCall targetsEmpty unknown => targetsEmpty && !unknown
  | .memberRead basesOk chainsOk => basesOk && chainsOk
  | .literalTernary basesOk chainsOk => basesOk && chainsOk
  | .unsupported => false

structure CustodyState where
  live : List Nat
  released : List Nat
  deriving DecidableEq, Repr

inductive Outcome where
  | admitted (state : CustodyState)
  | refused (state : CustodyState)
  deriving DecidableEq, Repr

def transfer (d : ArrayDecl) (indexScalar : Bool) (rhs : RhsKind)
    (st : CustodyState) : Outcome :=
  if isLocalPointerArray d && indexScalar && rhsAdmitted rhs then
    .admitted st
  else
    .refused st

/-- An admitted local pointer-array store moves no custody (`live`/`released` unchanged). -/
theorem admitted_store_preserves_custody (d : ArrayDecl) (indexScalar : Bool)
    (rhs : RhsKind) (st st' : CustodyState)
    (h : transfer d indexScalar rhs st = .admitted st') :
    st' = st := by
  unfold transfer at h
  split at h <;> cases h
  rfl

/-- Formal arrays (`char *labels[]`) are never admitted. -/
theorem formal_array_refused (d : ArrayDecl) (indexScalar : Bool)
    (rhs : RhsKind) (st : CustodyState) (hf : d.isFormal = true) :
    transfer d indexScalar rhs st = .refused st := by
  simp [transfer, isLocalPointerArray, hf]

/-- Static or extern arrays are never admitted. -/
theorem static_or_extern_array_refused (d : ArrayDecl) (indexScalar : Bool)
    (rhs : RhsKind) (st : CustodyState) (hs : d.isStaticOrExtern = true) :
    transfer d indexScalar rhs st = .refused st := by
  simp [transfer, isLocalPointerArray, hs]

/-- Volatile or atomic arrays are never admitted. -/
theorem volatile_or_atomic_array_refused (d : ArrayDecl) (indexScalar : Bool)
    (rhs : RhsKind) (st : CustodyState) (hv : d.isVolatileOrAtomic = true) :
    transfer d indexScalar rhs st = .refused st := by
  simp [transfer, isLocalPointerArray, hv]

/-- Non-scalar index expressions are refused fail-closed. -/
theorem non_scalar_index_refused (d : ArrayDecl) (rhs : RhsKind) (st : CustodyState) :
    transfer d false rhs st = .refused st := by
  simp [transfer]

/-- Storing a tracked identity (`targetsEmpty = false`) is refused fail-closed. -/
theorem tracked_name_refused (d : ArrayDecl) (indexScalar : Bool)
    (unknown : Bool) (st : CustodyState) :
    transfer d indexScalar (.name false unknown) st = .refused st := by
  simp [transfer, rhsAdmitted]

/-- Storing an unknown pointer (`unknown = true`) is refused fail-closed. -/
theorem unknown_name_refused (d : ArrayDecl) (indexScalar : Bool)
    (targetsEmpty : Bool) (st : CustodyState) :
    transfer d indexScalar (.name targetsEmpty true) st = .refused st := by
  simp [transfer, rhsAdmitted]

/-- Storing an owned call result (`resultTargetsEmpty = false`) is refused fail-closed. -/
theorem owned_call_result_refused (d : ArrayDecl) (indexScalar : Bool)
    (unknown : Bool) (st : CustodyState) :
    transfer d indexScalar (.staticNoneCall false unknown) st = .refused st := by
  simp [transfer, rhsAdmitted]

/-- A member-read RHS with an unresolved base or chain link is refused fail-closed. -/
theorem unresolved_member_read_refused (d : ArrayDecl) (indexScalar : Bool)
    (basesOk chainsOk : Bool) (st : CustodyState)
    (h : basesOk = false ∨ chainsOk = false) :
    transfer d indexScalar (.memberRead basesOk chainsOk) st = .refused st := by
  rcases h with rfl | rfl <;> simp [transfer, rhsAdmitted]

/-- A literal-ternary RHS with an unresolved condition base or chain is refused fail-closed. -/
theorem unresolved_ternary_cond_refused (d : ArrayDecl) (indexScalar : Bool)
    (basesOk chainsOk : Bool) (st : CustodyState)
    (h : basesOk = false ∨ chainsOk = false) :
    transfer d indexScalar (.literalTernary basesOk chainsOk) st = .refused st := by
  rcases h with rfl | rfl <;> simp [transfer, rhsAdmitted]

/-- Concrete witness: `fts_recipe_count` / `fts_report_policy_error` local `char *labels[6]`. -/
theorem fts_labels_witness :
    let d : ArrayDecl := ⟨false, 1, 1, false, false⟩
    let st : CustodyState := ⟨[], []⟩
    transfer d true .literalOrNull st = .admitted st ∧
    transfer d true (.name true false) st = .admitted st ∧
    transfer d true (.memberRead true true) st = .admitted st ∧
    transfer d true (.literalTernary true true) st = .admitted st := by
  decide

end QCore.LocalPointerArrayStore
