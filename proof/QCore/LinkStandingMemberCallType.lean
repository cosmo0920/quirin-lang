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

import QCore.CrossUnitSummary

/-!
# Card `LINK-STANDING-MEMBER-CALL-TYPE`: typing member-delivered candidates by the member's function-pointer type

Formalizes rule 40's type-agreement requirement for member-delivered callback
candidates, paired with:

* `crates/qcore-c-gateway/src/link_call_type.rs` (`read_member`, `agree`),
* `crates/qcore-c-gateway/src/member_run_facts.rs` (`RunMemberFacts::members_delivering`),
* `crates/qcore-audit/src/cross_unit_links.rs` (`LinkStanding::admit`),
* `crates/qcore-c-gateway/tests/link_standing_member_call_type.rs`
  (LLP64-safe positive and negative controls).

## What this module proves

1. **Member function-pointer reading (`readMemberCallType`)**:
   - Only a prototyped function-pointer member (`MemberFieldType.fnPtr`) with
     a non-empty canonical signature yields `some CallSig`.
   - Missing/incomplete records or fields, non-function-pointer members
     (`void *`, scalar), unprototyped function pointers (`R (*cb)()`), and
     unrenderable signatures (untagged records/enums or unsupported Clang
     nodes) all yield `none` (`TYPE_UNAVAILABLE`), failing closed.
2. **Per-member agreement (`memberCallTypeAgrees`)**:
   - A delivering member agrees with the home definition iff `readMemberCallType`
     yields `some msig`, the home definition yields `some hsig`, their canonical
     signatures are equal (`QCore.CrossUnitSummary.typeAgrees`), and every
     tagged record named in the signature has agreeing canonical layouts across
     the caller and home units.
   - Any missing member type, non-function-pointer member, unprototyped member,
     missing home type, signature mismatch, or record-layout mismatch refuses
     fail-closed.
3. **All delivering members (`allDeliveringMembersAgree`)**:
   - When multiple members can deliver a candidate, every delivering member
     must agree with the home definition; any single mismatched or missing
     member refuses fail-closed.
4. **Combined caller admission (`candidateCallTypeAgrees`)**:
   - Models `LinkStanding::admit`: when `deliveringMembers` is non-empty, every
     delivering member must agree with `homeType` (and if the caller unit also
     mentions the home's name, the caller's declaration of the name must also
     agree with `homeType`).
   - Proves that a matching caller declaration of the function's name can
     **never** override a mismatched or missing delivering member's
     function-pointer type (`matching_caller_decl_cannot_override_mismatched_member`,
     `matching_caller_decl_cannot_override_missing_member`).
   - Proves that a member-only candidate (unmentioned by name in the caller)
     is admitted when all delivering members agree with the home definition
     (`member_only_candidate_admitted_without_name_decl`).
5. **Bridge to `QCore.CrossUnitSummary.standing` and `QCore.CrossUnitSummary.admitted`**:
   - Any mismatched or missing delivering member blocks derived rule 40
     admission (`mismatched_member_blocks_derived_admission`,
     `missing_member_blocks_derived_admission`).
-/

namespace QCore.LinkStandingMemberCallType

open QCore.CrossUnitSummary

/-- Canonical signature and named tagged records read from a translation unit
    (`link_call_type::CallType`). -/
structure CallSig where
  signature : String
  records : List String
  deriving DecidableEq, Repr

/-- Canonical record layout status in one translation unit. -/
inductive LayoutState where
  | complete (digest : String)
  | incomplete
  | unprovable
  deriving DecidableEq, Repr

/-- Layout agreement for one tagged record across caller and home units
    (`link_call_type::agree`). -/
def layoutAgrees (caller home : LayoutState) : Bool :=
  match caller, home with
  | .complete l, .complete r => decide (l = r)
  | .unprovable, _ => false
  | _, .unprovable => false
  | .incomplete, _ => true
  | _, .incomplete => true

/-- Whether every tagged record named in `records` has agreeing layouts. -/
def allLayoutsAgree (callerLayouts homeLayouts : String → LayoutState)
    (records : List String) : Bool :=
  records.all (fun r => layoutAgrees (callerLayouts r) (homeLayouts r))

theorem allLayoutsAgree_iff (callerLayouts homeLayouts : String → LayoutState)
    (records : List String) :
    allLayoutsAgree callerLayouts homeLayouts records = true ↔
      ∀ r ∈ records, layoutAgrees (callerLayouts r) (homeLayouts r) = true := by
  simp [allLayoutsAgree]

/-- Clang's reading of a record member `TAG.FIELD` in a caller unit
    (`link_call_type::read_member`). -/
inductive MemberFieldType where
  /-- Prototyped function-pointer member (after stripping typedef/paren and
      top-level member qualifiers such as `const`). -/
  | fnPtr (sig : CallSig)
  /-- Unprototyped function pointer `R (*cb)()`. -/
  | noProtoFnPtr
  /-- Non-function-pointer field (`void *`, scalar, struct, etc.). -/
  | nonFnPtr
  /-- Function pointer whose signature names an untagged record/enum or an
      unsupported Clang type node. -/
  | unrenderable
  /-- Missing/incomplete record, absent field, or invalid member key. -/
  | missing
  deriving DecidableEq, Repr

/-- Extract the canonical pointee `CallSig` of a member field
    (`link_call_type::read_member`). Only a prototyped function pointer with a
    non-empty signature succeeds; every other case fails closed (`none`). -/
def readMemberCallType : MemberFieldType → Option CallSig
  | .fnPtr sig => if sig.signature.isEmpty then none else some sig
  | .noProtoFnPtr => none
  | .nonFnPtr => none
  | .unrenderable => none
  | .missing => none

theorem missing_member_reads_none :
    readMemberCallType .missing = none := rfl

theorem non_fn_ptr_member_reads_none :
    readMemberCallType .nonFnPtr = none := rfl

theorem no_proto_member_reads_none :
    readMemberCallType .noProtoFnPtr = none := rfl

theorem unrenderable_member_reads_none :
    readMemberCallType .unrenderable = none := rfl

theorem readMemberCallType_some_iff (m : MemberFieldType) (sig : CallSig) :
    readMemberCallType m = some sig ↔
      m = .fnPtr sig ∧ sig.signature.isEmpty = false := by
  cases m with
  | fnPtr s =>
    cases hs : s.signature.isEmpty with
    | true =>
      constructor
      · intro h; simp [readMemberCallType, hs] at h
      · rintro ⟨hEq, hf⟩; cases hEq; rw [hs] at hf; cases hf
    | false =>
      constructor
      · intro h
        simp only [readMemberCallType, hs, Bool.false_eq_true, ↓reduceIte, Option.some.injEq] at h
        subst h
        exact ⟨rfl, hs⟩
      · rintro ⟨hEq, _⟩
        cases hEq
        simp [readMemberCallType, hs]
  | noProtoFnPtr => simp [readMemberCallType]
  | nonFnPtr => simp [readMemberCallType]
  | unrenderable => simp [readMemberCallType]
  | missing => simp [readMemberCallType]

/-- Agreement between two optional `CallSig`s and their named record layouts
    (`link_call_type::agree`). -/
def callSigAgrees (callerLayouts homeLayouts : String → LayoutState)
    (caller home : Option CallSig) : Bool :=
  match caller, home with
  | some c, some h =>
    typeAgrees (some c.signature) (some h.signature) &&
      allLayoutsAgree callerLayouts homeLayouts c.records
  | _, _ => false

theorem callSigAgrees_iff (callerLayouts homeLayouts : String → LayoutState)
    (caller home : Option CallSig) :
    callSigAgrees callerLayouts homeLayouts caller home = true ↔
      ∃ c h, caller = some c ∧ home = some h ∧
        c.signature = h.signature ∧
        ∀ r ∈ c.records, layoutAgrees (callerLayouts r) (homeLayouts r) = true := by
  cases caller <;> cases home <;> simp [callSigAgrees, typeAgrees, allLayoutsAgree]

/-- Rule 40 agreement for one delivering member against the home definition
    (`read_member` + `agree`). -/
def memberCallTypeAgrees (callerLayouts homeLayouts : String → LayoutState)
    (memberField : MemberFieldType) (home : Option CallSig) : Bool :=
  callSigAgrees callerLayouts homeLayouts (readMemberCallType memberField) home

theorem member_missing_refuses (callerLayouts homeLayouts : String → LayoutState)
    (home : Option CallSig) :
    memberCallTypeAgrees callerLayouts homeLayouts .missing home = false := by
  simp [memberCallTypeAgrees, readMemberCallType, callSigAgrees]

theorem member_non_fn_ptr_refuses (callerLayouts homeLayouts : String → LayoutState)
    (home : Option CallSig) :
    memberCallTypeAgrees callerLayouts homeLayouts .nonFnPtr home = false := by
  simp [memberCallTypeAgrees, readMemberCallType, callSigAgrees]

theorem member_no_proto_refuses (callerLayouts homeLayouts : String → LayoutState)
    (home : Option CallSig) :
    memberCallTypeAgrees callerLayouts homeLayouts .noProtoFnPtr home = false := by
  simp [memberCallTypeAgrees, readMemberCallType, callSigAgrees]

theorem member_unrenderable_refuses (callerLayouts homeLayouts : String → LayoutState)
    (home : Option CallSig) :
    memberCallTypeAgrees callerLayouts homeLayouts .unrenderable home = false := by
  simp [memberCallTypeAgrees, readMemberCallType, callSigAgrees]

theorem member_home_missing_refuses (callerLayouts homeLayouts : String → LayoutState)
    (memberField : MemberFieldType) :
    memberCallTypeAgrees callerLayouts homeLayouts memberField none = false := by
  unfold memberCallTypeAgrees callSigAgrees
  cases readMemberCallType memberField <;> rfl

theorem member_signature_mismatch_refuses (callerLayouts homeLayouts : String → LayoutState)
    (msig hsig : CallSig) (hdiff : msig.signature ≠ hsig.signature) :
    memberCallTypeAgrees callerLayouts homeLayouts (.fnPtr msig) (some hsig) = false := by
  unfold memberCallTypeAgrees readMemberCallType
  by_cases hempty : msig.signature.isEmpty
  · simp [hempty, callSigAgrees]
  · simp [hempty, callSigAgrees, typeAgrees, hdiff]

theorem member_layout_mismatch_refuses (callerLayouts homeLayouts : String → LayoutState)
    (msig hsig : CallSig) (r : String) (hr : r ∈ msig.records)
    (hbad : layoutAgrees (callerLayouts r) (homeLayouts r) = false) :
    memberCallTypeAgrees callerLayouts homeLayouts (.fnPtr msig) (some hsig) = false := by
  unfold memberCallTypeAgrees readMemberCallType
  dsimp only
  cases hempty : msig.signature.isEmpty with
  | true => simp [callSigAgrees]
  | false =>
    simp only [Bool.false_eq_true, ↓reduceIte, callSigAgrees, Bool.and_eq_false_iff]
    right
    rw [allLayoutsAgree, List.all_eq_false]
    exact ⟨r, hr, by simp [hbad]⟩

theorem member_agrees_sound (callerLayouts homeLayouts : String → LayoutState)
    (memberField : MemberFieldType) (home : Option CallSig)
    (h : memberCallTypeAgrees callerLayouts homeLayouts memberField home = true) :
    ∃ msig hsig,
      memberField = .fnPtr msig ∧
      msig.signature.isEmpty = false ∧
      home = some hsig ∧
      msig.signature = hsig.signature ∧
      ∀ r ∈ msig.records, layoutAgrees (callerLayouts r) (homeLayouts r) = true := by
  rw [memberCallTypeAgrees, callSigAgrees_iff] at h
  rcases h with ⟨msig, hsig, hread, hhome, hsigEq, hlay⟩
  rw [readMemberCallType_some_iff] at hread
  exact ⟨msig, hsig, hread.1, hread.2, hhome, hsigEq, hlay⟩

/-- Every delivering member in `deliveringMembers` agrees with `home`. -/
def allDeliveringMembersAgree (callerLayouts homeLayouts : String → LayoutState)
    (deliveringMembers : List MemberFieldType) (home : Option CallSig) : Bool :=
  deliveringMembers.all (fun m => memberCallTypeAgrees callerLayouts homeLayouts m home)

theorem all_delivering_members_agree_iff (callerLayouts homeLayouts : String → LayoutState)
    (deliveringMembers : List MemberFieldType) (home : Option CallSig) :
    allDeliveringMembersAgree callerLayouts homeLayouts deliveringMembers home = true ↔
      ∀ m ∈ deliveringMembers, memberCallTypeAgrees callerLayouts homeLayouts m home = true := by
  simp [allDeliveringMembersAgree]

theorem any_mismatched_delivering_member_refuses
    (callerLayouts homeLayouts : String → LayoutState)
    (deliveringMembers : List MemberFieldType) (msig hsig : CallSig)
    (hmem : .fnPtr msig ∈ deliveringMembers) (hdiff : msig.signature ≠ hsig.signature) :
    allDeliveringMembersAgree callerLayouts homeLayouts deliveringMembers (some hsig) = false := by
  rw [allDeliveringMembersAgree, List.all_eq_false]
  exact ⟨.fnPtr msig, hmem, by simp [member_signature_mismatch_refuses callerLayouts homeLayouts msig hsig hdiff]⟩

theorem any_missing_delivering_member_refuses
    (callerLayouts homeLayouts : String → LayoutState)
    (deliveringMembers : List MemberFieldType) (home : Option CallSig)
    (hmem : .missing ∈ deliveringMembers) :
    allDeliveringMembersAgree callerLayouts homeLayouts deliveringMembers home = false := by
  rw [allDeliveringMembersAgree, List.all_eq_false]
  exact ⟨.missing, hmem, by simp [member_missing_refuses]⟩

/-- Combined rule 40 type-agreement check in `LinkStanding::admit`:
    - When `deliveringMembers` is empty, the caller's declaration of the
      callee's name (`callerDecl`) must agree with `home`.
    - When `deliveringMembers` is non-empty, every delivering member's
      function-pointer pointee type must agree with `home`; and if the caller
      unit also mentions the callee's name (`hasCallerToken = true`), the
      caller's declaration of that name must also agree with `home`. -/
def candidateCallTypeAgrees (callerLayouts homeLayouts : String → LayoutState)
    (hasCallerToken : Bool) (callerDecl : Option CallSig)
    (deliveringMembers : List MemberFieldType) (home : Option CallSig) : Bool :=
  if deliveringMembers.isEmpty then
    callSigAgrees callerLayouts homeLayouts callerDecl home
  else
    let directOk :=
      if hasCallerToken then
        callSigAgrees callerLayouts homeLayouts callerDecl home
      else
        true
    directOk && allDeliveringMembersAgree callerLayouts homeLayouts deliveringMembers home

/-- Soundness: whenever `candidateCallTypeAgrees` admits a candidate, every
    delivering member's function-pointer pointee type agrees with the home
    definition's canonical signature and named record layouts. -/
theorem candidate_admitted_implies_every_delivering_member_agrees
    (callerLayouts homeLayouts : String → LayoutState)
    (hasCallerToken : Bool) (callerDecl : Option CallSig)
    (deliveringMembers : List MemberFieldType) (home : Option CallSig)
    (hadmit : candidateCallTypeAgrees callerLayouts homeLayouts hasCallerToken
      callerDecl deliveringMembers home = true) :
    ∀ m ∈ deliveringMembers,
      ∃ msig hsig,
        m = .fnPtr msig ∧
        msig.signature.isEmpty = false ∧
        home = some hsig ∧
        msig.signature = hsig.signature ∧
        ∀ r ∈ msig.records, layoutAgrees (callerLayouts r) (homeLayouts r) = true := by
  intro m hm
  cases deliveringMembers with
  | nil => cases hm
  | cons hd tl =>
    simp only [candidateCallTypeAgrees, List.isEmpty_cons, Bool.false_eq_true, ↓reduceIte,
      Bool.and_eq_true] at hadmit
    have hall := (all_delivering_members_agree_iff callerLayouts homeLayouts (hd :: tl) home).1
      hadmit.2 m hm
    exact member_agrees_sound callerLayouts homeLayouts m home hall

/-- Soundness: whenever `candidateCallTypeAgrees` admits a candidate and the
    caller unit mentions its name, the caller's name declaration also agrees
    with the home definition. -/
theorem candidate_admitted_implies_direct_decl_agrees_when_present
    (callerLayouts homeLayouts : String → LayoutState)
    (callerDecl : Option CallSig) (deliveringMembers : List MemberFieldType)
    (home : Option CallSig)
    (hadmit : candidateCallTypeAgrees callerLayouts homeLayouts true
      callerDecl deliveringMembers home = true) :
    callSigAgrees callerLayouts homeLayouts callerDecl home = true := by
  cases deliveringMembers with
  | nil =>
    simpa [candidateCallTypeAgrees] using hadmit
  | cons hd tl =>
    simp only [candidateCallTypeAgrees, List.isEmpty_cons, Bool.false_eq_true, ↓reduceIte,
      Bool.and_eq_true] at hadmit
    exact hadmit.1

/-- Core soundness fix: even when the caller's declaration of the function name
    agrees with the home definition, a mismatched delivering member refuses
    fail-closed. -/
theorem matching_caller_decl_cannot_override_mismatched_member
    (callerLayouts homeLayouts : String → LayoutState)
    (hasCallerToken : Bool) (callerDecl : Option CallSig)
    (deliveringMembers : List MemberFieldType) (msig hsig : CallSig)
    (hmem : .fnPtr msig ∈ deliveringMembers) (hdiff : msig.signature ≠ hsig.signature) :
    candidateCallTypeAgrees callerLayouts homeLayouts hasCallerToken callerDecl
      deliveringMembers (some hsig) = false := by
  cases deliveringMembers with
  | nil => cases hmem
  | cons hd tl =>
    simp only [candidateCallTypeAgrees, List.isEmpty_cons, Bool.false_eq_true, ↓reduceIte,
      Bool.and_eq_false_iff]
    right
    exact any_mismatched_delivering_member_refuses callerLayouts homeLayouts (hd :: tl)
      msig hsig hmem hdiff

/-- Core soundness fix: even when the caller's declaration of the function name
    agrees with the home definition, a missing delivering member type refuses
    fail-closed. -/
theorem matching_caller_decl_cannot_override_missing_member
    (callerLayouts homeLayouts : String → LayoutState)
    (hasCallerToken : Bool) (callerDecl : Option CallSig)
    (deliveringMembers : List MemberFieldType) (home : Option CallSig)
    (hmem : .missing ∈ deliveringMembers) :
    candidateCallTypeAgrees callerLayouts homeLayouts hasCallerToken callerDecl
      deliveringMembers home = false := by
  cases deliveringMembers with
  | nil => cases hmem
  | cons hd tl =>
    simp only [candidateCallTypeAgrees, List.isEmpty_cons, Bool.false_eq_true, ↓reduceIte,
      Bool.and_eq_false_iff]
    right
    exact any_missing_delivering_member_refuses callerLayouts homeLayouts (hd :: tl) home hmem

/-- Positive control: a member-only candidate (`hasCallerToken = false`,
    `callerDecl = none`) is admitted when `deliveringMembers` is non-empty and
    every delivering member agrees with the home definition. -/
theorem member_only_candidate_admitted_without_name_decl
    (callerLayouts homeLayouts : String → LayoutState)
    (hd : MemberFieldType) (tl : List MemberFieldType) (home : Option CallSig)
    (hall : ∀ m ∈ (hd :: tl), memberCallTypeAgrees callerLayouts homeLayouts m home = true) :
    candidateCallTypeAgrees callerLayouts homeLayouts false none (hd :: tl) home = true := by
  simp only [candidateCallTypeAgrees, List.isEmpty_cons, Bool.false_eq_true, ↓reduceIte,
    Bool.true_and]
  exact (all_delivering_members_agree_iff callerLayouts homeLayouts (hd :: tl) home).2 hall

/-! ## Bridge to `QCore.CrossUnitSummary.standing` and `admitted` -/

/-- A mismatched delivering member fails rule 40's `typeEqual` condition and
    blocks derived admission in `QCore.CrossUnitSummary`. -/
theorem mismatched_member_blocks_derived_admission {σ : Type}
    (definitions : List (CrossUnitSummary.Unit × Name)) (artifactDigest : String)
    (facts : Name → CrossUnitSummary.Unit → DerivedFacts) (declared : Name → Option σ)
    (home : Home σ) (source environment : String) (valid : Home σ → Prop)
    (callerLayouts homeLayouts : String → LayoutState)
    (hasCallerToken : Bool) (callerDecl : Option CallSig)
    (deliveringMembers : List MemberFieldType) (msig hsig : CallSig)
    (hmem : .fnPtr msig ∈ deliveringMembers) (hdiff : msig.signature ≠ hsig.signature)
    (hbound : (facts home.function home.unit).typeEqual =
      candidateCallTypeAgrees callerLayouts homeLayouts hasCallerToken callerDecl
        deliveringMembers (some hsig)) :
    ¬ admitted definitions (derivedPremise artifactDigest facts) declared home
      source environment valid := by
  apply derived_refusal_is_not_admitted
  apply unequal_type_refuses
  rw [hbound]
  exact matching_caller_decl_cannot_override_mismatched_member callerLayouts homeLayouts
    hasCallerToken callerDecl deliveringMembers msig hsig hmem hdiff

/-- A missing delivering member type fails rule 40's `typeAvailable` condition
    and blocks derived admission in `QCore.CrossUnitSummary`. -/
theorem missing_member_blocks_derived_admission {σ : Type}
    (definitions : List (CrossUnitSummary.Unit × Name)) (artifactDigest : String)
    (facts : Name → CrossUnitSummary.Unit → DerivedFacts) (declared : Name → Option σ)
    (home : Home σ) (source environment : String) (valid : Home σ → Prop)
    (callerLayouts homeLayouts : String → LayoutState)
    (hasCallerToken : Bool) (callerDecl : Option CallSig)
    (deliveringMembers : List MemberFieldType) (homeSig : Option CallSig)
    (hmem : .missing ∈ deliveringMembers)
    (hbound : (facts home.function home.unit).typeAvailable =
      candidateCallTypeAgrees callerLayouts homeLayouts hasCallerToken callerDecl
        deliveringMembers homeSig) :
    ¬ admitted definitions (derivedPremise artifactDigest facts) declared home
      source environment valid := by
  apply derived_refusal_is_not_admitted
  apply unavailable_type_refuses
  rw [hbound]
  exact matching_caller_decl_cannot_override_missing_member callerLayouts homeLayouts
    hasCallerToken callerDecl deliveringMembers homeSig hmem

end QCore.LinkStandingMemberCallType
