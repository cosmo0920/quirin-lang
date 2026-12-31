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
Card `W48-POINTER-RETURN-THROUGH-CALL-ACTUAL-ROOT`:
Generalized body-verified pure scalar read-only same-unit callee model for the
pointer-return root premise and nested record-member pointer returns.

This module proves:
1. Only a same-unit callee with a verified body performing exclusively pure
   scalar reads (zero writes, zero calls, zero address-taking, zero
   releases/escapes, scalar return type, single pointer formal) is certified.
2. A `Borrowed` contract mode alone — without a verified same-unit body — is
   never certified (fail-closed).
3. Any write, call, address-taking, release/escape, or pointer return in the
   callee body refuses certification (fail-closed).
4. A certified read-only call on a formal root (`formal` or
   `&formal->field[.field]*`) preserves pointer custody/liveness on that root
   and preserves the pointer-return root decision, while any other binding
   event still refuses.
5. A nested record-member pointer return (`formal->field.ptr_field`) is
   admitted when its root is admitted and the member chain is pure/read-only,
   and refuses otherwise.
-/

namespace QCore.PointerReturnReadOnlyCallee

/-- Observable effect of one operation in a callee body. -/
inductive BodyEffect where
  | pureScalarRead
  | writesMemory
  | callsCallee
  | takesAddress
  | releasesOrEscapes
  deriving DecidableEq, Repr

def BodyEffect.isPureReadOnly : BodyEffect → Bool
  | .pureScalarRead => true
  | .writesMemory => false
  | .callsCallee => false
  | .takesAddress => false
  | .releasesOrEscapes => false

/-- Same-unit callee summary for read-only body certification.
    Note that `borrowedContract` is explicitly ignored by `isCertified`:
    a `Borrowed` contract mode is NEVER trusted as a read-only frame. -/
structure CalleeInfo where
  hasVerifiedBody : Bool
  uniqueDefinition : Bool
  scalarReturn : Bool
  singlePointerParam : Bool
  borrowedContract : Bool
  effects : List BodyEffect
  deriving DecidableEq, Repr

def CalleeInfo.isCertified (info : CalleeInfo) : Bool :=
  info.hasVerifiedBody
    && info.uniqueDefinition
    && info.scalarReturn
    && info.singlePointerParam
    && info.effects.all BodyEffect.isPureReadOnly

/-- Shape of the actual expression passed to a 1-parameter callee. -/
inductive ActualShape where
  | formalRoot
  | formalMemberAddress
  | otherActual
  deriving DecidableEq, Repr

def ActualShape.isFramed : ActualShape → Bool
  | .formalRoot => true
  | .formalMemberAddress => true
  | .otherActual => false

/-- Custody/liveness state of a formal pointer root. -/
inductive CustodyState where
  | liveBorrowed
  | mutated
  | released
  | unknown
  deriving DecidableEq, Repr

/-- Effect of a body-verified callee step on the caller's formal root custody. -/
def stepEffect (state : CustodyState) : BodyEffect → CustodyState
  | .pureScalarRead => state
  | .writesMemory => .mutated
  | .callsCallee => .unknown
  | .takesAddress => .unknown
  | .releasesOrEscapes => .released

def runEffects (state : CustodyState) (effects : List BodyEffect) : CustodyState :=
  effects.foldl stepEffect state

/-- Custody transition of calling `info` on a root in `state`. -/
def callCustodyStep (info : CalleeInfo) (state : CustodyState) : CustodyState :=
  if info.hasVerifiedBody then runEffects state info.effects else .unknown

/-- Call-site certificate combining body verification, directness, and actual shape. -/
structure CallCertificate where
  callee : CalleeInfo
  directCallee : Bool
  actualShape : ActualShape
  deriving DecidableEq, Repr

def CallCertificate.accepts (c : CallCertificate) : Bool :=
  c.callee.isCertified && c.directCallee && c.actualShape.isFramed

/-- Binding events that may affect a pointer-return root in the caller. -/
inductive CallerEvent where
  | written (root : Nat)
  | addressTaken (root : Nat)
  | otherCallActual (root : Nat)
  | callActual (root : Nat) (cert : CallCertificate)
  deriving DecidableEq, Repr

def CallerEvent.mayBind (root : Nat) : CallerEvent → Bool
  | .written n => n == root
  | .addressTaken n => n == root
  | .otherCallActual n => n == root
  | .callActual n cert => n == root && !cert.accepts

def cleanRoot (root : Nat) (events : List CallerEvent) : Bool :=
  events.all fun ev => !ev.mayBind root

def admitsPointerReturnRoot (neverBound : Bool) (root : Nat)
    (events : List CallerEvent) : Bool :=
  neverBound && cleanRoot root events

/-- Nested record-member pointer return (`formal->field[.field]*`) admission. -/
structure MemberPointerReturn where
  root : Nat
  chainPureReadOnly : Bool
  deriving DecidableEq, Repr

def admitsMemberPointerReturn (neverBound : Bool) (events : List CallerEvent)
    (ret : MemberPointerReturn) : Bool :=
  admitsPointerReturnRoot neverBound ret.root events && ret.chainPureReadOnly

/-! ### Helper lemma: pure read-only effects preserve any custody state -/

theorem runEffects_pure_preserves (state : CustodyState) (effects : List BodyEffect)
    (h : effects.all BodyEffect.isPureReadOnly = true) :
    runEffects state effects = state := by
  induction effects generalizing state with
  | nil => rfl
  | cons e es ih =>
    simp only [List.all_cons, Bool.and_eq_true] at h
    cases e with
    | pureScalarRead =>
      simp only [runEffects, List.foldl_cons, stepEffect]
      exact ih state h.2
    | writesMemory => simp [BodyEffect.isPureReadOnly] at h
    | callsCallee => simp [BodyEffect.isPureReadOnly] at h
    | takesAddress => simp [BodyEffect.isPureReadOnly] at h
    | releasesOrEscapes => simp [BodyEffect.isPureReadOnly] at h

/-! ### Core soundness and fail-closed theorems -/

/-- A body-verified pure scalar read-only callee preserves pointer custody and
    liveness on its actual root. -/
theorem certified_callee_preserves_custody (info : CalleeInfo) (state : CustodyState)
    (h : info.isCertified = true) :
    callCustodyStep info state = state := by
  unfold CalleeInfo.isCertified at h
  simp only [Bool.and_eq_true] at h
  rcases h with ⟨⟨⟨⟨hBody, _⟩, _⟩, _⟩, hEff⟩
  simp only [callCustodyStep, hBody, ↓reduceIte]
  exact runEffects_pure_preserves state info.effects hEff

/-- A `Borrowed` contract mode without a verified same-unit body NEVER
    certifies (fail-closed). -/
theorem borrowed_contract_without_body_refuses (info : CalleeInfo)
    (hNoBody : info.hasVerifiedBody = false) :
    info.isCertified = false := by
  simp [CalleeInfo.isCertified, hNoBody]

/-- Flipping `borrowedContract` has zero effect on certification. -/
theorem borrowed_contract_flag_irrelevant (info : CalleeInfo) (b : Bool) :
    CalleeInfo.isCertified { info with borrowedContract := b } = info.isCertified := by
  rfl

/-- Any memory write in the callee body refuses certification (fail-closed). -/
theorem write_in_body_refuses (info : CalleeInfo)
    (hMem : BodyEffect.writesMemory ∈ info.effects) :
    info.isCertified = false := by
  unfold CalleeInfo.isCertified
  have hAll : info.effects.all BodyEffect.isPureReadOnly = false := by
    rw [List.all_eq_false]
    exact ⟨BodyEffect.writesMemory, hMem, by decide⟩
  simp [hAll]

/-- Any nested call in the callee body refuses certification (fail-closed). -/
theorem call_in_body_refuses (info : CalleeInfo)
    (hMem : BodyEffect.callsCallee ∈ info.effects) :
    info.isCertified = false := by
  unfold CalleeInfo.isCertified
  have hAll : info.effects.all BodyEffect.isPureReadOnly = false := by
    rw [List.all_eq_false]
    exact ⟨BodyEffect.callsCallee, hMem, by decide⟩
  simp [hAll]

/-- Any address-taking in the callee body refuses certification (fail-closed). -/
theorem address_in_body_refuses (info : CalleeInfo)
    (hMem : BodyEffect.takesAddress ∈ info.effects) :
    info.isCertified = false := by
  unfold CalleeInfo.isCertified
  have hAll : info.effects.all BodyEffect.isPureReadOnly = false := by
    rw [List.all_eq_false]
    exact ⟨BodyEffect.takesAddress, hMem, by decide⟩
  simp [hAll]

/-- Any release or escape in the callee body refuses certification (fail-closed). -/
theorem release_in_body_refuses (info : CalleeInfo)
    (hMem : BodyEffect.releasesOrEscapes ∈ info.effects) :
    info.isCertified = false := by
  unfold CalleeInfo.isCertified
  have hAll : info.effects.all BodyEffect.isPureReadOnly = false := by
    rw [List.all_eq_false]
    exact ⟨BodyEffect.releasesOrEscapes, hMem, by decide⟩
  simp [hAll]

/-- A non-scalar (e.g. pointer-returning) callee refuses certification (fail-closed). -/
theorem non_scalar_return_refuses (info : CalleeInfo)
    (hNonScalar : info.scalarReturn = false) :
    info.isCertified = false := by
  simp [CalleeInfo.isCertified, hNonScalar]

/-- A certified direct call on `formalRoot` or `formalMemberAddress` does not
    bind the root and preserves `admitsPointerReturnRoot`. -/
theorem certified_call_preserves_pointer_return_root (neverBound : Bool) (root : Nat)
    (events : List CallerEvent) (cert : CallCertificate) (h : cert.accepts = true) :
    admitsPointerReturnRoot neverBound root (.callActual root cert :: events) =
      admitsPointerReturnRoot neverBound root events := by
  simp [admitsPointerReturnRoot, cleanRoot, CallerEvent.mayBind, h]

/-- Any uncertified call (write, call, release, unverified body, indirect
    callee, or non-framed actual) binds the root and refuses the pointer return. -/
theorem uncertified_call_refuses_pointer_return_root (neverBound : Bool) (root : Nat)
    (events : List CallerEvent) (cert : CallCertificate) (h : cert.accepts = false) :
    admitsPointerReturnRoot neverBound root (.callActual root cert :: events) = false := by
  simp [admitsPointerReturnRoot, cleanRoot, CallerEvent.mayBind, h]

/-- Any caller-side write on the root still refuses the pointer return even
    when a certified read-only call also occurred. -/
theorem caller_write_still_refuses (neverBound : Bool) (root : Nat)
    (events : List CallerEvent) :
    admitsPointerReturnRoot neverBound root (.written root :: events) = false := by
  simp [admitsPointerReturnRoot, cleanRoot, CallerEvent.mayBind]

/-- A nested record-member pointer return (`formal->field.ptr_field`) is
    preserved by a certified read-only call when the chain is pure/read-only. -/
theorem certified_call_preserves_member_pointer_return (neverBound : Bool)
    (events : List CallerEvent) (ret : MemberPointerReturn) (cert : CallCertificate)
    (h : cert.accepts = true) :
    admitsMemberPointerReturn neverBound (.callActual ret.root cert :: events) ret =
      admitsMemberPointerReturn neverBound events ret := by
  simp [admitsMemberPointerReturn, certified_call_preserves_pointer_return_root, h]

/-- An impure member chain refuses fail-closed. -/
theorem impure_member_chain_refuses (neverBound : Bool) (events : List CallerEvent)
    (ret : MemberPointerReturn) (hImpure : ret.chainPureReadOnly = false) :
    admitsMemberPointerReturn neverBound events ret = false := by
  simp [admitsMemberPointerReturn, hImpure]

end QCore.PointerReturnReadOnlyCallee
