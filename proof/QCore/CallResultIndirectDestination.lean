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
# Call result stored through an indirect scalar destination (card W44-CALL-RESULT-INDIRECT-DESTINATION)

The abstract rule implemented by `legacy_sub_object_store::read_value`
(`MemberKind::Scalar` whole-call branch with optional leading scalar cast),
`Parser::sub_object_store_statement` (`ValueSyntax::Call` gated by
`contract_is_static_none`), and `legacy_sub_object_store::transfer`
(`StoredValue::Call`) in `crates/qcore-c-gateway`.

A statement storing a single whole call result into a typed scalar sub-object
(`p->f = g(x)`, `a[i].f = g(x)`, `s.f = g(x)`, `p->inner.f = g(x)`, optionally
with a leading non-`volatile`, non-`_Atomic` scalar cast `(T) g(x)`) is
admitted only when:

1. The right-hand side is one whole call after zero or more scalar casts
   (pointer casts, `volatile`/`_Atomic` casts, and compound expressions stay
   refused).
2. The callee's contract in force satisfies `contract_is_static_none`
   (`ResourceReturnMode::None`, every parameter `Borrowed`, no descriptor,
   owned, derived, reallocated, or releasing custody clauses).
3. At transfer time, the destination base resolves (`baseOk s d = true`) and
   every intermediate chain link resolves (`chainsOk = true`).
4. The call executes under the ordinary call transfer (checking all borrowed
   argument liveness and nullness obligations) and binds its result to the
   temporary `tmp`, which must satisfy `storesNoIdentity sCall tmp = true`.
5. The destination member's place fact is forgotten (`forget sCall d.place`),
   leaving all other bindings and all custody/status maps unchanged.

Any failing premise returns `.refused` (the gate's fallback refusal, fail-closed).

## What this is not

A model of the **decision**, matching `QCore.SubObjectStore`. Faithful token
and declaration extraction and Rust/Lean correspondence remain review premises
(trust boundary 28).
-/

namespace QCore.CallResultIndirectDestination

open QCore.IndirectScalarAccess
open QCore.SubObjectStore

/-- Leading cast class on the scalar call right-hand side. -/
inductive CastKind where
  | none
  | scalar
  | pointer
  | volatileOrAtomic
  deriving DecidableEq, Repr

/-- Syntactic shape of the right-hand side for a scalar sub-object store. -/
inductive ValueShape where
  | wholeCall (cast : CastKind)
  | nonCall
  deriving DecidableEq, Repr

/-- Contract classification of the callee (`contract_is_static_none`). -/
inductive ContractClass where
  | staticNone
  | owned
  | descriptor
  | derived
  | reallocated
  | releasing
  | uncontracted
  deriving DecidableEq, Repr

/-- Syntactic admission (`read_value` for `MemberKind::Scalar` call branch):
one whole call with no cast or a non-`volatile`, non-`_Atomic` scalar cast. -/
def admitsScalarCallSyntax (shape : ValueShape) : Bool :=
  match shape with
  | .wholeCall .none => true
  | .wholeCall .scalar => true
  | .wholeCall .pointer => false
  | .wholeCall .volatileOrAtomic => false
  | .nonCall => false

/-- Contract admission (`contract_is_static_none`): `None` result, every
parameter `Borrowed`, no descriptor/owned/released custody. -/
def admitsCallContract (c : ContractClass) : Bool :=
  match c with
  | .staticNone => true
  | _ => false

/-- The transfer decision for storing a call result into a scalar sub-object.
`callOut` is `some sCall` when the inner `ContractCall` succeeds (all argument
liveness/nullness checks pass), and `none` when the call itself is refused.
`tmp` is `STORE_TEMPORARY`. -/
def transferScalarCall
    (s : State)
    (d : Destination)
    (chainsOk : Bool)
    (shape : ValueShape)
    (c : ContractClass)
    (tmp : Nat)
    (callOut : Option State) : Outcome :=
  if d.pointerMember then
    .refused
  else if !admitsScalarCallSyntax shape || !admitsCallContract c then
    .refused
  else if !baseOk s d || !chainsOk then
    .refused
  else
    match callOut with
    | none => .refused
    | some sCall =>
        if storesNoIdentity sCall tmp then
          .admitted (forget sCall d.place)
        else
          .refused

/-! ## Soundness of an admitted scalar call store -/

theorem admitted_premises
    (s s' : State) (d : Destination) (chainsOk : Bool)
    (shape : ValueShape) (c : ContractClass) (tmp : Nat) (callOut : Option State)
    (h : transferScalarCall s d chainsOk shape c tmp callOut = .admitted s') :
    d.pointerMember = false ∧
      admitsScalarCallSyntax shape = true ∧
      admitsCallContract c = true ∧
      baseOk s d = true ∧
      chainsOk = true ∧
      ∃ sCall, callOut = some sCall ∧
        storesNoIdentity sCall tmp = true ∧
        s' = forget sCall d.place := by
  unfold transferScalarCall at h
  by_cases hp : d.pointerMember = true
  · simp [hp] at h
  · have hpf : d.pointerMember = false := by cases hd : d.pointerMember <;> simp_all
    simp only [hpf, Bool.false_eq_true, ↓reduceIte] at h
    by_cases hs : admitsScalarCallSyntax shape = true
    · by_cases hc : admitsCallContract c = true
      · simp only [hs, hc, Bool.not_true, Bool.or_self, Bool.false_eq_true, ↓reduceIte] at h
        by_cases hb : baseOk s d = true
        · by_cases hch : chainsOk = true
          · simp only [hb, hch, Bool.not_true, Bool.or_self, Bool.false_eq_true, ↓reduceIte] at h
            cases callOut with
            | none => simp at h
            | some sCall =>
              simp only at h
              by_cases htmp : storesNoIdentity sCall tmp = true
              · simp only [htmp, ↓reduceIte, Outcome.admitted.injEq] at h
                exact ⟨hpf, hs, hc, hb, hch, sCall, rfl, htmp, h.symm⟩
              · simp [htmp] at h
          · have hchf : chainsOk = false := by cases h1 : chainsOk <;> simp_all
            simp [hb, hchf] at h
        · have hbf : baseOk s d = false := by cases h1 : baseOk s d <;> simp_all
          simp [hbf] at h
      · have hcf : admitsCallContract c = false := by cases h1 : admitsCallContract c <;> simp_all
        simp [hs, hcf] at h
    · have hsf : admitsScalarCallSyntax shape = false := by
        cases h1 : admitsScalarCallSyntax shape <;> simp_all
      simp [hsf] at h

/-- An admitted scalar call store forgets the destination member's old place
binding. -/
theorem admitted_forgets_destination_place
    (s s' : State) (d : Destination) (chainsOk : Bool)
    (shape : ValueShape) (c : ContractClass) (tmp : Nat) (callOut : Option State)
    (h : transferScalarCall s d chainsOk shape c tmp callOut = .admitted s') :
    s'.binding d.place = none := by
  rcases admitted_premises s s' d chainsOk shape c tmp callOut h with
    ⟨_, _, _, _, _, sCall, _, _, rfl⟩
  simp [forget]

/-- Constraint 5i: an admitted scalar call store rebinds no other name. -/
theorem admitted_rebinds_no_other_name
    (s s' sCall : State) (d : Destination) (chainsOk : Bool)
    (shape : ValueShape) (c : ContractClass) (tmp x : Nat)
    (h : transferScalarCall s d chainsOk shape c tmp (some sCall) = .admitted s')
    (hne : x ≠ d.place) :
    s'.binding x = sCall.binding x := by
  rcases admitted_premises s s' d chainsOk shape c tmp (some sCall) h with
    ⟨_, _, _, _, _, sCall', hEq, _, rfl⟩
  cases hEq
  simp [forget, hne]

/-- Custody neutrality: storing the scalar call result after the call executes
changes no status, unresolved marker, nullability, or custody/field-link map. -/
theorem admitted_moves_no_custody
    (s s' sCall : State) (d : Destination) (chainsOk : Bool)
    (shape : ValueShape) (c : ContractClass) (tmp : Nat)
    (h : transferScalarCall s d chainsOk shape c tmp (some sCall) = .admitted s') :
    s'.status = sCall.status ∧
      s'.unresolved = sCall.unresolved ∧
      s'.nullable = sCall.nullable ∧
      s'.rest = sCall.rest := by
  rcases admitted_premises s s' d chainsOk shape c tmp (some sCall) h with
    ⟨_, _, _, _, _, sCall', hEq, _, rfl⟩
  cases hEq
  exact ⟨rfl, rfl, rfl, rfl⟩

/-! ## Fail-closed negative controls -/

theorem descriptor_call_refused
    (s : State) (d : Destination) (chainsOk : Bool)
    (shape : ValueShape) (tmp : Nat) (callOut : Option State) :
    transferScalarCall s d chainsOk shape .descriptor tmp callOut = .refused := by
  unfold transferScalarCall
  cases d.pointerMember <;> simp [admitsCallContract]

theorem owned_call_refused
    (s : State) (d : Destination) (chainsOk : Bool)
    (shape : ValueShape) (tmp : Nat) (callOut : Option State) :
    transferScalarCall s d chainsOk shape .owned tmp callOut = .refused := by
  unfold transferScalarCall
  cases d.pointerMember <;> simp [admitsCallContract]

theorem releasing_call_refused
    (s : State) (d : Destination) (chainsOk : Bool)
    (shape : ValueShape) (tmp : Nat) (callOut : Option State) :
    transferScalarCall s d chainsOk shape .releasing tmp callOut = .refused := by
  unfold transferScalarCall
  cases d.pointerMember <;> simp [admitsCallContract]

theorem uncontracted_call_refused
    (s : State) (d : Destination) (chainsOk : Bool)
    (shape : ValueShape) (tmp : Nat) (callOut : Option State) :
    transferScalarCall s d chainsOk shape .uncontracted tmp callOut = .refused := by
  unfold transferScalarCall
  cases d.pointerMember <;> simp [admitsCallContract]

theorem pointer_cast_call_refused
    (s : State) (d : Destination) (chainsOk : Bool)
    (c : ContractClass) (tmp : Nat) (callOut : Option State) :
    transferScalarCall s d chainsOk (.wholeCall .pointer) c tmp callOut = .refused := by
  unfold transferScalarCall
  cases d.pointerMember <;> simp [admitsScalarCallSyntax]

theorem volatile_cast_call_refused
    (s : State) (d : Destination) (chainsOk : Bool)
    (c : ContractClass) (tmp : Nat) (callOut : Option State) :
    transferScalarCall s d chainsOk (.wholeCall .volatileOrAtomic) c tmp callOut = .refused := by
  unfold transferScalarCall
  cases d.pointerMember <;> simp [admitsScalarCallSyntax]

theorem unresolved_base_refused
    (s : State) (d : Destination) (chainsOk : Bool)
    (shape : ValueShape) (c : ContractClass) (tmp : Nat) (callOut : Option State)
    (h : baseOk s d = false) :
    transferScalarCall s d chainsOk shape c tmp callOut = .refused := by
  unfold transferScalarCall
  cases d.pointerMember <;> simp [h]

theorem unresolved_chain_refused
    (s : State) (d : Destination)
    (shape : ValueShape) (c : ContractClass) (tmp : Nat) (callOut : Option State) :
    transferScalarCall s d false shape c tmp callOut = .refused := by
  unfold transferScalarCall
  cases d.pointerMember <;> simp

theorem failed_call_argument_check_refused
    (s : State) (d : Destination) (chainsOk : Bool)
    (shape : ValueShape) (c : ContractClass) (tmp : Nat) :
    transferScalarCall s d chainsOk shape c tmp none = .refused := by
  unfold transferScalarCall
  cases d.pointerMember <;> simp

theorem tracked_temporary_refused
    (s sCall : State) (d : Destination) (chainsOk : Bool)
    (shape : ValueShape) (c : ContractClass) (tmp : Nat)
    (h : storesNoIdentity sCall tmp = false) :
    transferScalarCall s d chainsOk shape c tmp (some sCall) = .refused := by
  unfold transferScalarCall
  cases d.pointerMember <;> simp [h]

/-! ## Non-vacuity witnesses -/

private def emptyState : State :=
  { binding := fun _ => none
    status := fun _ => none
    unresolved := fun _ => false
    nullable := fun _ => false
    rest := ⟨0, 0, 0⟩ }

private def freedBaseState : State :=
  { emptyState with
    binding := fun x =>
      if x = 1 then some ⟨[10], false, false, .identity⟩ else none
    status := fun id => if id = 10 then some ⟨false, true, false⟩ else none }

private def nullableBaseState : State :=
  { emptyState with
    binding := fun x =>
      if x = 1 then some ⟨[10], false, true, .identity⟩ else none
    status := fun id => if id = 10 then some ⟨true, false, false⟩ else none }

/-- Witness: `p->count = f_int(x)` through an unbound formal base is admitted. -/
theorem direct_scalar_call_witness :
    ∃ s', transferScalarCall emptyState
        { base := some 1, place := 2, pointerMember := false }
        true (.wholeCall .none) .staticNone 99 (some emptyState) = .admitted s' := by
  exact ⟨forget emptyState 2, rfl⟩

/-- Witness: `p->count = (int) f_int(x)` with a leading scalar cast is admitted. -/
theorem cast_scalar_call_witness :
    ∃ s', transferScalarCall emptyState
        { base := some 1, place := 2, pointerMember := false }
        true (.wholeCall .scalar) .staticNone 99 (some emptyState) = .admitted s' := by
  exact ⟨forget emptyState 2, rfl⟩

/-- Witness: `s.count = f_int(x)` into a local struct object is admitted. -/
theorem local_struct_scalar_call_witness :
    ∃ s', transferScalarCall emptyState
        { base := none, place := 2, pointerMember := false }
        true (.wholeCall .none) .staticNone 99 (some emptyState) = .admitted s' := by
  exact ⟨forget emptyState 2, rfl⟩

/-- Witness: `p->count = f_int(x)` through a freed base is refused fail-closed. -/
theorem freed_base_scalar_call_witness :
    transferScalarCall freedBaseState
        { base := some 1, place := 2, pointerMember := false }
        true (.wholeCall .none) .staticNone 99 (some freedBaseState) = .refused := by
  rfl

/-- Witness: `p->count = f_int(x)` through an unchecked nullable base is refused fail-closed. -/
theorem nullable_base_scalar_call_witness :
    transferScalarCall nullableBaseState
        { base := some 1, place := 2, pointerMember := false }
        true (.wholeCall .none) .staticNone 99 (some nullableBaseState) = .refused := by
  rfl

/-- Witness: `p->fd = k_open(path)` (descriptor-returning call) is refused fail-closed. -/
theorem descriptor_scalar_call_witness :
    transferScalarCall emptyState
        { base := some 1, place := 2, pointerMember := false }
        true (.wholeCall .none) .descriptor 99 (some emptyState) = .refused := by
  rfl

end QCore.CallResultIndirectDestination
