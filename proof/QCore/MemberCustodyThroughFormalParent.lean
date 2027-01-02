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
# Fail-closed refusal of plain `Borrowed` summaries when mutating member custody on a kept formal parent
(card `MEMBER-CUSTODY-THROUGH-FORMAL-PARENT`)

Abstract boundary model of the W4 summary publication and caller-verdict gate
across `crates/qcore-c-gateway/src/legacy_summary.rs`,
`crates/qcore-c-gateway/src/legacy_member_effect.rs` (rule 38j),
`crates/qcore-c-gateway/src/legacy_member_custody_attribution.rs` (rule 38i),
`crates/qcore-c-gateway/src/legacy_member_release.rs` (rule 5k), and
`crates/qcore-c-gateway/src/member_store_retention.rs` (rule 70).

## The soundness boundary

When a local `static` helper receives a formal parent pointer `parent` and
**keeps** `parent` live (does not release `parent` itself):

* If the body mutates member custody through `parent` — releasing
  `parent->child`, releasing `&parent->child`, releasing an element `parent[i]`,
  storing a freshly owned pointer `q_alloc()` or a custody-carrying local
  pointer into `parent->child`, storing another formal pointer into
  `parent->child`, or cascading through a member-effect callee — summary
  inference **never publishes a plain `Borrowed` summary** into the ordinary
  function table (`environment.contracts`).
  * Pure owned/local stores, member-address releases, element releases, and
    mixed custody mutations publish **no summary at all** (`.none`).
  * Clean member releases route exclusively to the dedicated `member_effect`
    table (`.memberEffectOnly`), and clean formal-pointer retentions route
    exclusively to the dedicated `retaining` table (`.retainingOnly`); neither
    enters the ordinary function table.
  * A caller holding a local owned `parent` therefore remains `Unknown`
    (never `Safe`) across every custody-mutating helper shape.
* Conversely, a modeled helper that keeps `parent` and only reads scalar
  fields (`parent->count`) or performs null tests mutates no member custody,
  publishes a validated `.plainBorrowed` summary, and certifies a caller
  allocating and freeing `parent` as `Safe`.
* If a body releases `parent->child` and also releases `parent` afterwards on
  every path (rule 5k P4), it publishes `.plainReleased` (never
  `.plainBorrowed`).

## Scope and trust boundary

This module proves properties of the abstract decision functions
(`publishSummary`, `inPlainFunctionTable`, `publishesPlainBorrowed`,
`callerVerdict`). Correspondence between these definitions and the Rust
gateway is maintained by review (trust boundary 28).
-/

namespace QCore.MemberCustodyThroughFormalParent

/-- Whether the helper body keeps the formal parent live or releases it
unconditionally after any member release (rule 5k P4). -/
inductive ParentDisposition where
  | kept
  | releasedAfter
  deriving DecidableEq, Repr

/-- An operation performed through a formal parent pointer `parent` inside a
local helper body. -/
inductive MemberOp where
  /-- Pure scalar member read (`parent->count`). -/
  | scalarRead (field : Nat)
  /-- Null test on a member (`parent->child == NULL`). -/
  | nullTest (field : Nat)
  /-- Release of a pointer member (`q_free(parent->child)`). -/
  | releaseMember (field : Nat)
  /-- Release of an embedded member address (`q_free(&parent->child)`). -/
  | releaseMemberAddress (field : Nat)
  /-- Release of an element of a formal pointer array (`q_free(parent[i])`). -/
  | releaseElement (index : Nat)
  /-- Store of a freshly allocated owned pointer (`parent->child = q_alloc(...)`). -/
  | storeOwned (field : Nat)
  /-- Store of another formal pointer into a member (`parent->child = p`). -/
  | storeFormal (field : Nat) (otherParam : Nat)
  /-- Store of a custody-carrying local pointer into a member (`parent->child = tmp`). -/
  | storeLocalPointer (field : Nat)
  /-- Call to a callee whose member-effect summary releases a member of `parent`. -/
  | callMemberEffect (field : Nat)
  deriving DecidableEq, Repr

/-- Abstract profile of a local helper body with respect to a formal parent. -/
structure BodyProfile where
  disposition : ParentDisposition
  ops : List MemberOp
  bodyModeled : Bool
  deriving DecidableEq, Repr

/-- Summary channel into which the gateway publishes a validated local helper. -/
inductive SummaryChannel where
  /-- No summary published (fail-closed refusal). -/
  | none
  /-- Ordinary W4 `Borrowed` summary in `environment.contracts`. -/
  | plainBorrowed
  /-- Ordinary W4 `Released` summary in `environment.contracts` (rule 5k P4). -/
  | plainReleased
  /-- Dedicated `environment.member_effect` table (rule 38j); withheld from
  `environment.contracts`. -/
  | memberEffectOnly
  /-- Dedicated `environment.retaining` table (rule 70); withheld from
  `environment.contracts`. -/
  | retainingOnly
  deriving DecidableEq, Repr

/-- What kind of actual the caller passes for `parent` at the call site. -/
inductive CallerActualKind where
  /-- A local heap-allocated parent (`struct box *parent = q_alloc(...)`). -/
  | localOwned
  /-- Caller's own formal parameter satisfying member-effect cascade premises. -/
  | formalWithMemberEffectPremise
  /-- Caller's own unrebound untracked formal parameter for retention. -/
  | formalUnreboundUntracked
  deriving DecidableEq, Repr

/-- Caller-side safety verdict at a call site of a local helper. -/
inductive CallerVerdict where
  | safe
  | unknown
  | unsafe_
  deriving DecidableEq, Repr

/-- Whether `op` mutates custody reachable through the formal parent. -/
def mutatesMemberCustody : MemberOp → Bool
  | .scalarRead _ => false
  | .nullTest _ => false
  | .releaseMember _ => true
  | .releaseMemberAddress _ => true
  | .releaseElement _ => true
  | .storeOwned _ => true
  | .storeFormal _ _ => true
  | .storeLocalPointer _ => true
  | .callMemberEffect _ => true

/-- Whether `op` is a member-release event eligible for rule 38j's dedicated
`member_effect` channel (or rule 5k P4 when the parent is released). -/
def isReleaseEvent : MemberOp → Bool
  | .releaseMember _ => true
  | .callMemberEffect _ => true
  | _ => false

/-- Whether `op` is a formal-pointer retention store eligible for rule 70's
dedicated `retaining` channel. -/
def isFormalStore : MemberOp → Bool
  | .storeFormal _ _ => true
  | _ => false

/-- Whether `ops` contains at least one custody-mutating operation. -/
def hasCustodyMutation (ops : List MemberOp) : Bool :=
  ops.any mutatesMemberCustody

/-- Whether `ops` is pure read-only (only scalar reads and null tests). -/
def isPureReadOnly (ops : List MemberOp) : Bool :=
  ops.all (fun op => !mutatesMemberCustody op)

/-- Whether `ops` is eligible for the dedicated `member_effect` channel:
contains at least one release event and no non-release custody mutations. -/
def isMemberEffectOnlyOps (ops : List MemberOp) : Bool :=
  ops.any isReleaseEvent && ops.all (fun op => !mutatesMemberCustody op || isReleaseEvent op)

/-- Whether `ops` is eligible for the dedicated `retaining` channel:
contains at least one formal-pointer store and no non-retention custody mutations. -/
def isRetainingOnlyOps (ops : List MemberOp) : Bool :=
  ops.any isFormalStore && ops.all (fun op => !mutatesMemberCustody op || isFormalStore op)

/-- Summary publication decision mirroring `legacy_summary.rs` + rule 38j +
rule 70 + rule 5k. -/
def publishSummary (b : BodyProfile) : SummaryChannel :=
  if !b.bodyModeled then
    .none
  else
    match b.disposition with
    | .kept =>
      if !hasCustodyMutation b.ops then
        .plainBorrowed
      else if isMemberEffectOnlyOps b.ops then
        .memberEffectOnly
      else if isRetainingOnlyOps b.ops then
        .retainingOnly
      else
        .none
    | .releasedAfter =>
      if b.ops.all (fun op => !mutatesMemberCustody op || isReleaseEvent op) then
        .plainReleased
      else
        .none

/-- Whether a published summary enters the ordinary function contract table
(`environment.contracts`). -/
def inPlainFunctionTable : SummaryChannel → Bool
  | .plainBorrowed => true
  | .plainReleased => true
  | .none => false
  | .memberEffectOnly => false
  | .retainingOnly => false

/-- Whether a published summary is a plain `Borrowed` summary. -/
def publishesPlainBorrowed : SummaryChannel → Bool
  | .plainBorrowed => true
  | _ => false

/-- Caller verdict when invoking a local helper with the given published
channel and caller actual kind. -/
def callerVerdict (channel : SummaryChannel) (actual : CallerActualKind) : CallerVerdict :=
  match channel with
  | .plainBorrowed => .safe
  | .plainReleased => .safe
  | .memberEffectOnly =>
    match actual with
    | .formalWithMemberEffectPremise => .safe
    | _ => .unknown
  | .retainingOnly =>
    match actual with
    | .formalUnreboundUntracked => .safe
    | _ => .unknown
  | .none => .unknown

-- ---------------------------------------------------------------------------
-- Helper lemmas
-- ---------------------------------------------------------------------------

private theorem hasCustodyMutation_of_mem {ops : List MemberOp} {op : MemberOp}
    (hmem : op ∈ ops) (hmut : mutatesMemberCustody op = true) :
    hasCustodyMutation ops = true := by
  unfold hasCustodyMutation
  exact List.any_eq_true.mpr ⟨op, hmem, hmut⟩

private theorem not_isMemberEffectOnlyOps_of_mem {ops : List MemberOp} {op : MemberOp}
    (hmem : op ∈ ops) (hmut : mutatesMemberCustody op = true) (hrel : isReleaseEvent op = false) :
    isMemberEffectOnlyOps ops = false := by
  unfold isMemberEffectOnlyOps
  cases h1 : ops.any isReleaseEvent
  · rfl
  · simp only [Bool.true_and]
    cases h2 : ops.all (fun o => !mutatesMemberCustody o || isReleaseEvent o)
    · rfl
    · exfalso
      have hprop := (List.all_eq_true.mp h2) op hmem
      simp [hmut, hrel] at hprop

private theorem not_isRetainingOnlyOps_of_mem {ops : List MemberOp} {op : MemberOp}
    (hmem : op ∈ ops) (hmut : mutatesMemberCustody op = true) (hfrm : isFormalStore op = false) :
    isRetainingOnlyOps ops = false := by
  unfold isRetainingOnlyOps
  cases h1 : ops.any isFormalStore
  · rfl
  · simp only [Bool.true_and]
    cases h2 : ops.all (fun o => !mutatesMemberCustody o || isFormalStore o)
    · rfl
    · exfalso
      have hprop := (List.all_eq_true.mp h2) op hmem
      simp [hmut, hfrm] at hprop

-- ---------------------------------------------------------------------------
-- Core fail-closed theorems
-- ---------------------------------------------------------------------------

/-- An unmodeled body publishes no summary and keeps every caller `Unknown`. -/
theorem unmodeled_body_never_publishes (b : BodyProfile) (actual : CallerActualKind)
    (hunm : b.bodyModeled = false) :
    publishSummary b = .none ∧ callerVerdict (publishSummary b) actual = .unknown := by
  simp [publishSummary, callerVerdict, hunm]

/-- Any kept formal parent body containing a custody-mutating operation never
publishes a plain `Borrowed` summary and never enters the ordinary function
table (`environment.contracts`). -/
theorem kept_custody_mutation_never_plain_borrowed (b : BodyProfile) (op : MemberOp)
    (hkept : b.disposition = .kept)
    (hmem : op ∈ b.ops)
    (hmut : mutatesMemberCustody op = true) :
    publishesPlainBorrowed (publishSummary b) = false ∧
    inPlainFunctionTable (publishSummary b) = false := by
  have hhas : hasCustodyMutation b.ops = true := hasCustodyMutation_of_mem hmem hmut
  cases hm : b.bodyModeled
  · simp [publishSummary, publishesPlainBorrowed, inPlainFunctionTable, hm]
  · simp only [publishSummary, hm, Bool.not_true, Bool.false_eq_true, ↓reduceIte, hkept, hhas,
      Bool.not_true]
    split
    · simp [publishesPlainBorrowed, inPlainFunctionTable]
    · split
      · simp [publishesPlainBorrowed, inPlainFunctionTable]
      · simp [publishesPlainBorrowed, inPlainFunctionTable]

/-- Any kept formal parent body containing a custody-mutating operation keeps
a caller with a local owned parent at `Unknown` (never `Safe`). -/
theorem kept_custody_mutation_local_caller_never_safe (b : BodyProfile) (op : MemberOp)
    (hkept : b.disposition = .kept)
    (hmem : op ∈ b.ops)
    (hmut : mutatesMemberCustody op = true) :
    callerVerdict (publishSummary b) .localOwned = .unknown := by
  have hhas : hasCustodyMutation b.ops = true := hasCustodyMutation_of_mem hmem hmut
  cases hm : b.bodyModeled
  · simp [publishSummary, callerVerdict, hm]
  · simp only [publishSummary, hm, Bool.not_true, Bool.false_eq_true, ↓reduceIte, hkept, hhas,
      Bool.not_true]
    split
    · simp [callerVerdict]
    · split
      · simp [callerVerdict]
      · simp [callerVerdict]

/-- Releasing `parent->child` while keeping `parent` never publishes a plain
`Borrowed` summary and keeps a local-parent caller `Unknown`. -/
theorem kept_member_release_never_plain_borrowed (b : BodyProfile) (f : Nat)
    (hkept : b.disposition = .kept)
    (hmem : .releaseMember f ∈ b.ops) :
    publishesPlainBorrowed (publishSummary b) = false ∧
    inPlainFunctionTable (publishSummary b) = false ∧
    callerVerdict (publishSummary b) .localOwned = .unknown := by
  have h1 := kept_custody_mutation_never_plain_borrowed b (.releaseMember f) hkept hmem rfl
  have h2 := kept_custody_mutation_local_caller_never_safe b (.releaseMember f) hkept hmem rfl
  exact ⟨h1.1, h1.2, h2⟩

/-- Releasing `&parent->child` while keeping `parent` publishes no summary at
all (`.none`) and keeps every caller `Unknown`. -/
theorem kept_member_address_release_refused (b : BodyProfile) (f : Nat)
    (actual : CallerActualKind)
    (hkept : b.disposition = .kept)
    (hmem : .releaseMemberAddress f ∈ b.ops) :
    publishSummary b = .none ∧ callerVerdict (publishSummary b) actual = .unknown := by
  have hhas : hasCustodyMutation b.ops = true := hasCustodyMutation_of_mem hmem rfl
  have hme : isMemberEffectOnlyOps b.ops = false :=
    not_isMemberEffectOnlyOps_of_mem hmem rfl rfl
  have hret : isRetainingOnlyOps b.ops = false :=
    not_isRetainingOnlyOps_of_mem hmem rfl rfl
  cases hm : b.bodyModeled
  · simp [publishSummary, callerVerdict, hm]
  · simp [publishSummary, callerVerdict, hm, hkept, hhas, hme, hret]

/-- Releasing an element `parent[i]` of a kept formal array publishes no
summary at all (`.none`) and keeps every caller `Unknown`. -/
theorem kept_element_release_refused (b : BodyProfile) (i : Nat)
    (actual : CallerActualKind)
    (hkept : b.disposition = .kept)
    (hmem : .releaseElement i ∈ b.ops) :
    publishSummary b = .none ∧ callerVerdict (publishSummary b) actual = .unknown := by
  have hhas : hasCustodyMutation b.ops = true := hasCustodyMutation_of_mem hmem rfl
  have hme : isMemberEffectOnlyOps b.ops = false :=
    not_isMemberEffectOnlyOps_of_mem hmem rfl rfl
  have hret : isRetainingOnlyOps b.ops = false :=
    not_isRetainingOnlyOps_of_mem hmem rfl rfl
  cases hm : b.bodyModeled
  · simp [publishSummary, callerVerdict, hm]
  · simp [publishSummary, callerVerdict, hm, hkept, hhas, hme, hret]

/-- Storing a freshly allocated owned pointer `q_alloc()` into `parent->child`
while keeping `parent` publishes no summary at all (`.none`) and keeps every
caller `Unknown`. -/
theorem kept_owned_store_refused (b : BodyProfile) (f : Nat)
    (actual : CallerActualKind)
    (hkept : b.disposition = .kept)
    (hmem : .storeOwned f ∈ b.ops) :
    publishSummary b = .none ∧ callerVerdict (publishSummary b) actual = .unknown := by
  have hhas : hasCustodyMutation b.ops = true := hasCustodyMutation_of_mem hmem rfl
  have hme : isMemberEffectOnlyOps b.ops = false :=
    not_isMemberEffectOnlyOps_of_mem hmem rfl rfl
  have hret : isRetainingOnlyOps b.ops = false :=
    not_isRetainingOnlyOps_of_mem hmem rfl rfl
  cases hm : b.bodyModeled
  · simp [publishSummary, callerVerdict, hm]
  · simp [publishSummary, callerVerdict, hm, hkept, hhas, hme, hret]

/-- Storing a custody-carrying local pointer into `parent->child` while
keeping `parent` publishes no summary at all (`.none`) and keeps every caller
`Unknown`. -/
theorem kept_local_pointer_store_refused (b : BodyProfile) (f : Nat)
    (actual : CallerActualKind)
    (hkept : b.disposition = .kept)
    (hmem : .storeLocalPointer f ∈ b.ops) :
    publishSummary b = .none ∧ callerVerdict (publishSummary b) actual = .unknown := by
  have hhas : hasCustodyMutation b.ops = true := hasCustodyMutation_of_mem hmem rfl
  have hme : isMemberEffectOnlyOps b.ops = false :=
    not_isMemberEffectOnlyOps_of_mem hmem rfl rfl
  have hret : isRetainingOnlyOps b.ops = false :=
    not_isRetainingOnlyOps_of_mem hmem rfl rfl
  cases hm : b.bodyModeled
  · simp [publishSummary, callerVerdict, hm]
  · simp [publishSummary, callerVerdict, hm, hkept, hhas, hme, hret]

/-- Storing another formal pointer into `parent->child` while keeping `parent`
never publishes a plain `Borrowed` summary and keeps a local-parent caller
`Unknown`. -/
theorem kept_formal_store_never_plain_borrowed (b : BodyProfile) (f p : Nat)
    (hkept : b.disposition = .kept)
    (hmem : .storeFormal f p ∈ b.ops) :
    publishesPlainBorrowed (publishSummary b) = false ∧
    inPlainFunctionTable (publishSummary b) = false ∧
    callerVerdict (publishSummary b) .localOwned = .unknown := by
  have h1 := kept_custody_mutation_never_plain_borrowed b (.storeFormal f p) hkept hmem rfl
  have h2 := kept_custody_mutation_local_caller_never_safe b (.storeFormal f p) hkept hmem rfl
  exact ⟨h1.1, h1.2, h2⟩

/-- Calling a member-effect callee on a kept formal parent never publishes a
plain `Borrowed` summary and keeps a local-parent caller `Unknown`. -/
theorem kept_member_effect_call_never_plain_borrowed (b : BodyProfile) (f : Nat)
    (hkept : b.disposition = .kept)
    (hmem : .callMemberEffect f ∈ b.ops) :
    publishesPlainBorrowed (publishSummary b) = false ∧
    inPlainFunctionTable (publishSummary b) = false ∧
    callerVerdict (publishSummary b) .localOwned = .unknown := by
  have h1 := kept_custody_mutation_never_plain_borrowed b (.callMemberEffect f) hkept hmem rfl
  have h2 := kept_custody_mutation_local_caller_never_safe b (.callMemberEffect f) hkept hmem rfl
  exact ⟨h1.1, h1.2, h2⟩

-- ---------------------------------------------------------------------------
-- Soundness converse and positive controls
-- ---------------------------------------------------------------------------

/-- Soundness converse: whenever `publishSummary b = .plainBorrowed`, the body
is modeled, keeps `parent`, and contains zero custody-mutating operations. -/
theorem plain_borrowed_implies_no_custody_mutation (b : BodyProfile)
    (hpub : publishSummary b = .plainBorrowed) :
    b.bodyModeled = true ∧
    b.disposition = .kept ∧
    ∀ op ∈ b.ops, mutatesMemberCustody op = false := by
  cases hm : b.bodyModeled
  · simp [publishSummary, hm] at hpub
  · cases hd : b.disposition
    · simp only [publishSummary, hm, Bool.not_true, Bool.false_eq_true, ↓reduceIte, hd] at hpub
      cases hhas : hasCustodyMutation b.ops
      · refine ⟨rfl, rfl, ?_⟩
        intro op hmem
        cases hmut : mutatesMemberCustody op
        · rfl
        · exfalso
          have := hasCustodyMutation_of_mem hmem hmut
          rw [this] at hhas
          exact Bool.noConfusion hhas
      · exfalso
        simp only [hhas, Bool.not_true, Bool.false_eq_true, ↓reduceIte] at hpub
        split at hpub
        · exact SummaryChannel.noConfusion hpub
        · split at hpub
          · exact SummaryChannel.noConfusion hpub
          · exact SummaryChannel.noConfusion hpub
    · exfalso
      simp only [publishSummary, hm, Bool.not_true, Bool.false_eq_true, ↓reduceIte, hd] at hpub
      split at hpub
      · exact SummaryChannel.noConfusion hpub
      · exact SummaryChannel.noConfusion hpub

/-- Positive control: a modeled kept helper whose operations are all pure
scalar reads or null tests publishes `.plainBorrowed` and certifies a local
caller `Safe`. -/
theorem pure_scalar_reader_publishes_plain_borrowed (b : BodyProfile)
    (hmod : b.bodyModeled = true)
    (hkept : b.disposition = .kept)
    (hpure : isPureReadOnly b.ops = true) :
    publishSummary b = .plainBorrowed ∧
    callerVerdict (publishSummary b) .localOwned = .safe := by
  have hno : hasCustodyMutation b.ops = false := by
    unfold hasCustodyMutation
    cases h : b.ops.any mutatesMemberCustody
    · rfl
    · exfalso
      obtain ⟨op, hmem, hmut⟩ := List.any_eq_true.mp h
      have hprop := (List.all_eq_true.mp hpure) op hmem
      simp [hmut] at hprop
  simp [publishSummary, callerVerdict, hmod, hkept, hno]

/-- Positive boundary (rule 5k P4): a modeled destructor that releases
`parent->child` and then releases `parent` itself publishes `.plainReleased`
(never `.plainBorrowed`). -/
theorem member_release_with_parent_release_publishes_plain_released (f : Nat) :
    let b : BodyProfile := {
      disposition := .releasedAfter
      ops := [.nullTest f, .releaseMember f]
      bodyModeled := true
    }
    publishSummary b = .plainReleased ∧
    publishesPlainBorrowed (publishSummary b) = false := by
  simp [publishSummary, publishesPlainBorrowed, mutatesMemberCustody, isReleaseEvent]

end QCore.MemberCustodyThroughFormalParent
