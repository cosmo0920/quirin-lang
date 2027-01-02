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

import QCore.DeclaredModeAgreement

/-!
# W46-METRIC-TRACE-REACHABLE-OWNERSHIP: Ownership-replacing setters and trace-ID member aliases

Formalizes custody conservation and fail-closed refusal for:
1. **Ownership-replacing setters** (e.g. `ctr_id_set(cid, buf, len)`):
   destroying any previous owned member allocation `cid->buf`, allocating and
   storing a fresh internal copy of `buf`, and returning a scalar status while
   preserving caller custody of both `cid` and `buf`.
2. **Trace-ID member aliases** (e.g. `ctr_id_get_buf(cid)`):
   returning `cid->buf` as a `Derived(Borrowed, nullable)` alias whose
   lifetime is tied to `cid` (and invalidated if `cid` is released or its
   member is replaced), never an `Owned` allocation.
3. **Gateway body-level gates**:
   - `legacy_sub_object_store.rs`: storing an owned/tracked/unknown pointer,
     a formal parameter, or an owned-returning call into a pointer member —
     or storing any pointer into a tracked aggregate base — fails closed
     (`refused`, keeping `Unknown`).
   - `legacy_member_effect.rs` (P2): a body that releases `B->F` and then
     performs a non-null store into `B->F` fails P2 and publishes no
     member-release effect (`Stale` / `Cleared`).
4. **Fail-closed caller verdicts**:
   - Undeclared setters and undeclared member-alias getters always produce
     `Verdict.unknown` (never `Verdict.safe`).
   - Freeing a borrowed member alias or using a released owner is refused
     (never `Verdict.safe`).
-/

namespace QCore.W46MetricTraceReachableOwnership

open QCore.DeclaredModeAgreement

/-- Four-value verdict lattice (`Safe < Pending < Unknown < Unsafe`). -/
inductive Verdict where
  | safe
  | pending
  | unknown
  | unsafe_
  deriving DecidableEq, Repr

/-- Lattice join matching §L21.2 (`Safe < Pending < Unknown < Unsafe`). -/
def Verdict.join : Verdict → Verdict → Verdict
  | .unsafe_, _ | _, .unsafe_ => .unsafe_
  | .unknown, _ | _, .unknown => .unknown
  | .pending, _ | _, .pending => .pending
  | .safe, .safe => .safe

theorem join_unknown_left (v : Verdict) : Verdict.join .unknown v ≠ .safe := by
  cases v <;> decide

theorem join_unknown_right (v : Verdict) : Verdict.join v .unknown ≠ .safe := by
  cases v <;> decide

theorem join_unsafe_left (v : Verdict) : Verdict.join .unsafe_ v = .unsafe_ := by
  cases v <;> rfl

/-- Lifecycle state of a caller-owned heap object. -/
inductive HandleState where
  | live
  | released
  deriving DecidableEq, Repr

/-- Custody state of a trace-ID container (`cid`), its owned member allocation
    (`memberId`, incremented on each replacement), and a caller-owned source
    buffer (`buf`). -/
structure CustodyState where
  owner : HandleState
  sourceBuf : HandleState
  memberId : Option Nat
  nextFreshId : Nat
  deriving DecidableEq, Repr

/-- Well-formedness: any live member ID was allocated before `nextFreshId`,
    and a released owner holds no live member allocation. -/
def CustodyState.wellFormed (s : CustodyState) : Prop :=
  (∀ mid, s.memberId = some mid → mid < s.nextFreshId) ∧
  (s.owner = .released → s.memberId = none)

/-- Count of live caller-owned handles (`owner` and `sourceBuf`). -/
def CustodyState.callerLiveCount (s : CustodyState) : Nat :=
  (match s.owner with | .live => 1 | .released => 0) +
  (match s.sourceBuf with | .live => 1 | .released => 0)

/-- Outcome of an ownership-replacing setter (`ctr_id_set`). -/
inductive ReplaceOutcome where
  | succeeded
  | failed
  deriving DecidableEq, Repr

/-- Concrete transition of a declared ownership-replacing setter on a live
    owner and live source buffer:
    - On `succeeded`: releases any old `memberId`, allocates `s.nextFreshId`
      as the new `memberId`, and advances `nextFreshId`. Caller's `owner` and
      `sourceBuf` remain `live`.
    - On `failed`: leaves the state unchanged. -/
def replaceMember (s : CustodyState) (outcome : ReplaceOutcome) : CustodyState :=
  match outcome with
  | .failed => s
  | .succeeded =>
      { s with
        memberId := some s.nextFreshId
        nextFreshId := s.nextFreshId + 1 }

/-- A declared ownership-replacing setter conserves caller custody of both
    the container `owner` and the copied `sourceBuf` on both success and
    failure paths. -/
theorem replacing_setter_conserves_caller_custody
    (s : CustodyState) (outcome : ReplaceOutcome) :
    (replaceMember s outcome).owner = s.owner ∧
    (replaceMember s outcome).sourceBuf = s.sourceBuf ∧
    (replaceMember s outcome).callerLiveCount = s.callerLiveCount := by
  cases outcome <;> simp [replaceMember, CustodyState.callerLiveCount]

/-- On success, the replacing setter installs a fresh member allocation
    distinct from any previous member allocation, while preserving
    well-formedness when the owner is live. -/
theorem replacing_setter_fresh_member_and_well_formed
    (s : CustodyState) (hwf : s.wellFormed) (hlive : s.owner = .live) :
    (replaceMember s .succeeded).wellFormed ∧
    (∀ oldId, s.memberId = some oldId →
      (replaceMember s .succeeded).memberId ≠ some oldId) := by
  rcases hwf with ⟨hlt, _⟩
  refine ⟨⟨?_, ?_⟩, ?_⟩
  · intro mid hmid
    simp [replaceMember] at hmid ⊢
    omega
  · intro hrel
    simp [replaceMember, hlive] at hrel
  · intro oldId hold hEq
    simp [replaceMember] at hEq
    have hltOld := hlt oldId hold
    omega

/-- Contract declaration for an ownership-replacing setter (`ctr_id_set`):
    all three parameters `(cid, buf, len)` are borrowed, result is `absent`. -/
def replacingSetterContract : Contract :=
  { parameters := [.borrowed, .borrowed, .borrowed], result := .absent }

/-- Contract declaration for a trace-ID member alias getter (`ctr_id_get_buf`):
    `cid` is borrowed, result is `derived 0 2 true false` (`Borrowed`, nullable). -/
def memberAliasGetterContract : Contract :=
  { parameters := [.borrowed], result := .derived 0 2 true false }

/-- The replacing setter contract retains custody of every formal and
    produces no caller-owned resource. -/
theorem replacing_setter_contract_retains_custody :
    replacingSetterContract.parameters.map parameterDuty =
      [.retained, .retained, .retained] ∧
    resultDuty replacingSetterContract.result = .absent := by
  decide

/-- The member-alias getter contract retains custody of `cid` and returns a
    derived (non-owned) alias whose result duty is `absent`, never `produced`. -/
theorem member_alias_getter_contract_is_derived :
    memberAliasGetterContract.parameters.map parameterDuty = [.retained] ∧
    resultDuty memberAliasGetterContract.result = .absent := by
  decide

/-- Declaring a member-alias getter as returning `Owned` contradicts its
    derived `Borrowed` body summary and is withdrawn by the mode gate. -/
theorem owned_declaration_for_member_alias_contradicts :
    contradiction
      { parameters := [.borrowed], result := .owned true }
      memberAliasGetterContract = some .resultCustody := by
  decide

/-- Declaring an ownership-replacing setter as releasing its owner formal
    contradicts the borrowed replacing-setter contract. -/
theorem releasing_declaration_for_replacing_setter_contradicts :
    contradiction
      replacingSetterContract
      { parameters := [.released false, .borrowed, .borrowed], result := .absent } =
        some .parameterCustody := by
  decide

/-- Declaration status of a callee at a caller site. -/
inductive CalleeDecl where
  | undeclared
  | declared (c : Contract)
  deriving DecidableEq, Repr

/-- Caller-side check of calling an ownership-replacing setter. -/
def checkSetterCall (decl : CalleeDecl) (s : CustodyState) : Verdict :=
  match decl with
  | .undeclared => .unknown
  | .declared _ =>
      match s.owner, s.sourceBuf with
      | .live, .live => .safe
      | _, _ => .unsafe_

/-- An undeclared setter always fails closed (`Unknown`, never `Safe`),
    even when all arguments are live. -/
theorem undeclared_setter_fails_closed (s : CustodyState) :
    checkSetterCall .undeclared s = .unknown ∧
    checkSetterCall .undeclared s ≠ .safe := by
  simp [checkSetterCall]

/-- Calling a declared setter on a released owner or released source buffer
    is rejected (`Unsafe`, never `Safe`). -/
theorem declared_setter_on_released_owner_is_unsafe (c : Contract) (s : CustodyState)
    (h : s.owner = .released) :
    checkSetterCall (.declared c) s = .unsafe_ := by
  simp [checkSetterCall, h]

theorem declared_setter_on_released_buf_is_unsafe (c : Contract) (s : CustodyState)
    (h : s.sourceBuf = .released) :
    checkSetterCall (.declared c) s = .unsafe_ := by
  cases ho : s.owner <;> simp [checkSetterCall, ho, h]

/-- Caller-side custody obligation after a declared setter call: both `owner`
    and `sourceBuf` must still be released before exit, otherwise a leak
    (`Unsafe`) is reported. -/
def checkExitCustody (s : CustodyState) : Verdict :=
  match s.owner, s.sourceBuf with
  | .released, .released => .safe
  | _, _ => .unsafe_

/-- Omitting release of `owner` after a declared replacing setter is a leak. -/
theorem unfreed_owner_after_replacing_setter_leaks
    (s : CustodyState) (hlive : s.owner = .live) (outcome : ReplaceOutcome) :
    checkExitCustody (replaceMember s outcome) = .unsafe_ := by
  cases outcome <;> simp [replaceMember, checkExitCustody, hlive]

/-- Omitting release of `sourceBuf` after a declared replacing setter is a leak. -/
theorem unfreed_buf_after_replacing_setter_leaks
    (s : CustodyState) (hlive : s.sourceBuf = .live) (outcome : ReplaceOutcome) :
    checkExitCustody (replaceMember s outcome) = .unsafe_ := by
  cases outcome <;> cases ho : s.owner <;> simp [replaceMember, checkExitCustody, ho, hlive]

/-- A trace-ID member alias binding produced by `ctr_id_get_buf(cid)`. -/
structure MemberAlias where
  capturedMemberId : Option Nat
  deriving DecidableEq, Repr

/-- Whether a captured member alias still refers to the currently live
    member allocation of `s`. -/
def MemberAlias.isValidIn (a : MemberAlias) (s : CustodyState) : Bool :=
  match s.owner, a.capturedMemberId, s.memberId with
  | .live, some cid, some mid => cid == mid
  | _, _, _ => false

/-- Caller-side check of calling a member-alias getter (`ctr_id_get_buf`). -/
def checkGetterCall (decl : CalleeDecl) (s : CustodyState) : Verdict :=
  match decl with
  | .undeclared => .unknown
  | .declared _ =>
      match s.owner with
      | .live => .safe
      | .released => .unsafe_

/-- An undeclared member-alias getter fails closed (`Unknown`, never `Safe`). -/
theorem undeclared_getter_fails_closed (s : CustodyState) :
    checkGetterCall .undeclared s = .unknown ∧
    checkGetterCall .undeclared s ≠ .safe := by
  simp [checkGetterCall]

/-- Calling a declared getter on a released owner is `Unsafe`. -/
theorem declared_getter_on_released_owner_is_unsafe (c : Contract) (s : CustodyState)
    (h : s.owner = .released) :
    checkGetterCall (.declared c) s = .unsafe_ := by
  simp [checkGetterCall, h]

/-- Attempt to release a pointer returned by a contract: only an `Owned`
    return carries release authority; releasing a `Derived` (borrowed) member
    alias is refused (`Unsafe`, never `Safe`). -/
def checkReleaseOfReturn : ResultMode → Verdict
  | .owned _ => .safe
  | .derived _ _ _ _ => .unsafe_
  | .absent => .unsafe_
  | .reallocated _ _ => .safe
  | .removed _ _ => .safe

theorem releasing_member_alias_is_refused :
    checkReleaseOfReturn memberAliasGetterContract.result = .unsafe_ ∧
    checkReleaseOfReturn memberAliasGetterContract.result ≠ .safe := by
  decide

/-- Replacing the member via `ctr_id_set` invalidates any prior non-null
    member alias captured from `ctr_id_get_buf`. -/
theorem replacing_setter_invalidates_prior_alias
    (s : CustodyState) (hwf : s.wellFormed) (oldId : Nat)
    (hold : s.memberId = some oldId) :
    MemberAlias.isValidIn ⟨some oldId⟩ (replaceMember s .succeeded) = false := by
  rcases hwf with ⟨hlt, _⟩
  have hltOld := hlt oldId hold
  cases ho : s.owner <;> simp [MemberAlias.isValidIn, replaceMember, ho]
  omega

/-- Releasing the owner invalidates every member alias. -/
theorem releasing_owner_invalidates_alias
    (s : CustodyState) (a : MemberAlias) :
    MemberAlias.isValidIn a { s with owner := .released, memberId := none } = false := by
  simp [MemberAlias.isValidIn]

/-! ### Body-level gateway gates (`legacy_sub_object_store.rs` and `legacy_member_effect.rs`) -/

/-- Classification of the RHS stored into a pointer member in
    `legacy_sub_object_store.rs`. -/
inductive StoreRhsKind where
  | nullOrLiteral
  | untrackedLocal
  | formalParameter
  | trackedOrOwnedLocal
  | unknownBinding
  | staticNoneCall
  | ownedOrUncontractedCall
  deriving DecidableEq, Repr

/-- Whether `legacy_sub_object_store.rs` admits storing `rhs` into a pointer
    member of a base whose tracked-target status is `baseTracked`. -/
def subObjectStoreAdmits (baseTracked : Bool) (rhs : StoreRhsKind) : Bool :=
  if baseTracked then
    false
  else
    match rhs with
    | .nullOrLiteral | .untrackedLocal | .staticNoneCall => true
    | .formalParameter | .trackedOrOwnedLocal | .unknownBinding | .ownedOrUncontractedCall =>
        false

/-- Storing a tracked/owned local, formal parameter, unknown binding, or
    owned/uncontracted call into a pointer member always fails closed. -/
theorem sub_object_store_refuses_owned_formal_and_unknown (baseTracked : Bool) :
    subObjectStoreAdmits baseTracked .trackedOrOwnedLocal = false ∧
    subObjectStoreAdmits baseTracked .formalParameter = false ∧
    subObjectStoreAdmits baseTracked .unknownBinding = false ∧
    subObjectStoreAdmits baseTracked .ownedOrUncontractedCall = false := by
  cases baseTracked <;> decide

/-- Storing any pointer into a tracked aggregate base always fails closed. -/
theorem sub_object_store_refuses_tracked_base (rhs : StoreRhsKind) :
    subObjectStoreAdmits true rhs = false := by
  cases rhs <;> rfl

/-- Post-release occurrence on `B->F` checked by P2 in
    `legacy_member_effect.rs` (`read_base`). -/
inductive PostReleaseUse where
  | none
  | nullStore
  | nonNullStore
  | otherUse
  deriving DecidableEq, Repr

/-- P2 predicate in `legacy_member_effect.rs`: after a release event on
    `B->F`, only no further use or a statement-level NULL store (`B->F = NULL;`)
    is admitted. -/
def memberEffectP2Admits : PostReleaseUse → Bool
  | .none | .nullStore => true
  | .nonNullStore | .otherUse => false

/-- An ownership-replacing setter that releases `B->F` and stores a non-null
    replacement fails P2 and publishes no member-release effect. -/
theorem replacing_setter_body_fails_member_effect_p2 :
    memberEffectP2Admits .nonNullStore = false := by
  rfl

/-- A pure member-releasing helper that clears `B->F = NULL` after release
    satisfies P2. -/
theorem pure_clearing_release_satisfies_member_effect_p2 :
    memberEffectP2Admits .nullStore = true := by
  rfl

end QCore.W46MetricTraceReachableOwnership
