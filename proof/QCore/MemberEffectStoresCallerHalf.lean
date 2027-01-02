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
# Fail-closed caller-side handling of member-effect hand-off stores
(card `MEMBER-EFFECT-STORES-CALLER-HALF`, rule 38k / rule 10v)

Abstract soundness model and caller-half boundary proof for
`crates/qcore-c-gateway/src/member_handoff.rs` (`HANDOFF`, `has_handoff`,
`carry_premise`), `crates/qcore-c-gateway/src/legacy_summary.rs` (the W4
summary publication gate), `crates/qcore-c-gateway/src/member_store_retention.rs`
(`statement` rejecting `member_handoff::HANDOFF`), and
`crates/qcore-c-gateway/src/neutral_init_summary.rs` (`statement` admitting
only neutral constants).

## The soundness boundary

Under rule 38k (`MEMBER-EFFECT-STORES`, body half), a helper body that stores
an owned allocation into a member of an unrebound formal (`parent->slot = q_alloc(8)`
or `void *p = q_alloc(8); parent->slot = p;`) can certify `Safe` **for its own
body** under the stated premise `mes_caller_slot`:
`forall (#o: obj) { (#mes_holds(#mes_place,#o) => !#mes_owed(#o)) }`.

However, the **caller half** (`MEMBER-EFFECT-STORES-CALLER-HALF`) has two
load-bearing soundness obligations:

1. **Withheld summary (current fail-closed caller half):**
   A helper containing a rule-38k hand-off store lowers it to a
   `LegacyInstruction::PointerStore` with `store.value == "member-handoff"`.
   Rule 10v's `has_pointer_store` is `true`, `member_store_retention::summary_admits`
   explicitly rejects `HANDOFF`, and `neutral_init_summary::summary_admits`
   admits only neutral constants (`null`, `string-literal`, `function`).
   Therefore the helper publishes **no** W4 summary (`publishesPlainSummary = false`),
   and every caller passing a freshly allocated struct, a stack-local struct, or
   a formal parent stays fail-closed (`Unknown`, never `Safe`) — even when the
   helper body itself certified `Safe` under `mes_caller_slot`.
2. **Operational leak witness when the caller forgets `parent->slot`:**
   If a caller allocates `struct box *b = q_alloc(...)`, calls a helper that
   hands off a fresh owned allocation into `b->item`, and frees only `b`, the
   handed-off allocation in `b->item` is leaked (`isClean = false`). Similarly,
   if `b->item` already held a live owned allocation before the call, the
   helper overwrites and leaks the old allocation even if the caller later
   frees the new `b->item` and `b`.
3. **Prospective caller-half discharge soundness:**
   A future direct-call hand-off summary can discharge `mes_caller_slot` and
   certify a caller `Safe` **only** when:
   (a) the parent is a tracked caller object (formal parents cascade fail-closed),
   (b) the member's old value is established custody-free at the call site, and
   (c) the caller gains and discharges the owned field-link obligation on
       `parent->slot` as well as freeing the parent itself.
4. **Positive controls:**
   A caller that directly allocates and frees both `b` and `item`, or that
   allocates `b`, calls a pure scalar-init helper (which has no pointer stores
   and publishes a validated `Borrowed` summary), and frees `b`, finishes with
   zero live obligations (`isClean = true`) and certifies `Safe`.

## Scope and trust boundary

This module proves properties of the abstract summary-publication gate,
caller-side verdict model, and operational custody transitions. Correspondence
with the Rust CFG lowering and W4 summary gate is maintained by review and
integration tests (`crates/qcore-c-gateway/tests/member_effect_stores_caller_half.rs`,
trust boundary 28).
-/

namespace QCore.MemberEffectStoresCallerHalf

/-! ## Part 1: Summary publication gate (`legacy_summary.rs`, rules 10v/38k/70/116) -/

/-- Classification of pointer stores inside a helper CFG. -/
inductive StoreKind where
  | memberHandoff    -- rule 38k (`member_handoff::HANDOFF`)
  | retainedFormal   -- rule 70 (`member_store_retention::RETAINED`)
  | neutralConstant  -- rule 116 (`Null`, `StringLiteral`, `Function`)
  | ownedOut         -- rule 72 (`owned_out_member::OWNED_OUT`)
  | other            -- any other pointer store
  deriving DecidableEq, Repr

/-- Abstract helper body facts inspected by the W4 summary gate. -/
structure HelperBody where
  stores : List StoreKind
  otherRefusal : Bool
  premiseCarried : Bool
  deriving DecidableEq, Repr

/-- Helper body status (`Safe` vs `Unknown`). -/
inductive BodyStatus where
  | safe
  | unknown
  deriving DecidableEq, Repr

/-- Whether `b` contains a rule-38k member hand-off store
(`member_handoff::has_handoff`). -/
def hasHandoff (b : HelperBody) : Bool :=
  b.stores.contains .memberHandoff

/-- Whether `b` contains any admitted pointer store
(`pointer_store::has_pointer_store`). -/
def hasPointerStore (b : HelperBody) : Bool :=
  !b.stores.isEmpty

/-- Whether rule 70 (`member_store_retention::summary_admits`) admits `b`:
never admits any body containing `.memberHandoff` or `.ownedOut`, and requires
at least one `.retainedFormal` store with no non-retention stores. -/
def memberStoreRetentionAdmits (b : HelperBody) : Bool :=
  !b.stores.isEmpty && b.stores.all (fun s => s == .retainedFormal)

/-- Whether rule 116 (`neutral_init_summary::summary_admits`) admits `b`:
requires at least one store and every store to be `.neutralConstant`. -/
def neutralInitAdmits (b : HelperBody) : Bool :=
  !b.stores.isEmpty && b.stores.all (fun s => s == .neutralConstant)

/-- W4 summary publication gate (`legacy_summary.rs:2594`):
a body with no other refusal publishes a plain summary iff it either has no
pointer stores, or is admitted by rule 70 (`memberStoreRetentionAdmits`) or
rule 116 (`neutralInitAdmits`). -/
def publishesPlainSummary (b : HelperBody) : Bool :=
  !b.otherRefusal &&
    (!hasPointerStore b || memberStoreRetentionAdmits b || neutralInitAdmits b)

/-- Helper body verdict: `Safe` only if there is no other refusal and any
rule-38k hand-off carries the stated `mes_caller_slot` premise. -/
def helperStatus (b : HelperBody) : BodyStatus :=
  if b.otherRefusal || (hasHandoff b && !b.premiseCarried) then .unknown else .safe

/-- A helper containing a rule-38k member hand-off is never admitted by
`member_store_retention::summary_admits` (`member_store_retention.rs:382`). -/
theorem handoff_helper_withholds_member_retention (b : HelperBody)
    (hh : hasHandoff b = true) :
    memberStoreRetentionAdmits b = false := by
  unfold hasHandoff at hh
  unfold memberStoreRetentionAdmits
  have hmem : StoreKind.memberHandoff ∈ b.stores := by simpa using hh
  have hall : b.stores.all (fun s => s == StoreKind.retainedFormal) = false := by
    cases h : b.stores.all (fun s => s == StoreKind.retainedFormal) with
    | false => rfl
    | true =>
      have := List.all_eq_true.mp h StoreKind.memberHandoff hmem
      simp at this
  simp [hall]

/-- A helper containing a rule-38k member hand-off is never admitted by
`neutral_init_summary::summary_admits` (`neutral_init_summary.rs:212`). -/
theorem handoff_helper_withholds_neutral_init (b : HelperBody)
    (hh : hasHandoff b = true) :
    neutralInitAdmits b = false := by
  unfold hasHandoff at hh
  unfold neutralInitAdmits
  have hmem : StoreKind.memberHandoff ∈ b.stores := by simpa using hh
  have hall : b.stores.all (fun s => s == StoreKind.neutralConstant) = false := by
    cases h : b.stores.all (fun s => s == StoreKind.neutralConstant) with
    | false => rfl
    | true =>
      have := List.all_eq_true.mp h StoreKind.memberHandoff hmem
      simp at this
  simp [hall]

/-- A helper containing a rule-38k member hand-off always has `hasPointerStore = true`. -/
theorem handoff_helper_has_pointer_store (b : HelperBody)
    (hh : hasHandoff b = true) :
    hasPointerStore b = true := by
  unfold hasHandoff at hh
  unfold hasPointerStore
  have hmem : StoreKind.memberHandoff ∈ b.stores := by simpa using hh
  cases hs : b.stores with
  | nil => rw [hs] at hmem; cases hmem
  | cons _ _ => rfl

/-- Core publication-gate theorem: any helper with a rule-38k member hand-off
withholds its W4 plain summary (`publishesPlainSummary b = false`). -/
theorem handoff_helper_publishes_no_summary (b : HelperBody)
    (hh : hasHandoff b = true) :
    publishesPlainSummary b = false := by
  unfold publishesPlainSummary
  rw [handoff_helper_has_pointer_store b hh,
      handoff_helper_withholds_member_retention b hh,
      handoff_helper_withholds_neutral_init b hh]
  simp

/-- Even when the hand-off helper body itself certifies `Safe` under the stated
`mes_caller_slot` premise (`helperStatus b = .safe`), its summary stays
withheld (`publishesPlainSummary b = false`). -/
theorem safe_handoff_helper_still_withholds_summary (b : HelperBody)
    (hh : hasHandoff b = true) (_hs : helperStatus b = .safe) :
    publishesPlainSummary b = false :=
  handoff_helper_publishes_no_summary b hh

/-- Positive control: a pure scalar-init helper (no pointer stores, no other
refusal) publishes its plain `Borrowed` summary. -/
theorem pure_scalar_helper_publishes_summary (b : HelperBody)
    (hs : b.stores = []) (hr : b.otherRefusal = false) :
    publishesPlainSummary b = true := by
  simp [publishesPlainSummary, hasPointerStore, hs, hr]

/-- Positive control: a neutral-init helper writing `NULL` into a formal member
publishes its neutral-init summary. -/
theorem neutral_init_helper_publishes_summary (b : HelperBody)
    (hs : b.stores = [.neutralConstant]) (hr : b.otherRefusal = false) :
    publishesPlainSummary b = true := by
  simp [publishesPlainSummary, neutralInitAdmits, hs, hr]

/-! ## Part 2: Caller-side verdict under the current fail-closed gate -/

/-- Caller's verdict when calling `helper` under the current W4 gate. -/
def callerVerdict (helper : HelperBody) (callerOtherRefusal : Bool) : BodyStatus :=
  if callerOtherRefusal || !publishesPlainSummary helper then .unknown else .safe

/-- Any caller invoking a helper that performs a rule-38k member hand-off
stays fail-closed (`Unknown`, never `Safe`), regardless of whether the caller
passes a freshly allocated struct, a stack-local struct, or a formal parent. -/
theorem caller_of_handoff_helper_always_unknown (helper : HelperBody)
    (hh : hasHandoff helper = true) (callerOtherRefusal : Bool) :
    callerVerdict helper callerOtherRefusal = .unknown := by
  unfold callerVerdict
  rw [handoff_helper_publishes_no_summary helper hh]
  simp

/-- Positive control: a caller with no other refusal invoking a pure scalar-init
helper certifies `Safe`. -/
theorem caller_of_pure_scalar_helper_safe (helper : HelperBody)
    (hs : helper.stores = []) (hr : helper.otherRefusal = false) :
    callerVerdict helper false = .safe := by
  unfold callerVerdict
  rw [pure_scalar_helper_publishes_summary helper hs hr]
  rfl

/-! ## Part 3: Operational custody model for caller-side member hand-off -/

/-- Abstract caller heap state tracking the outer struct `parent`, any
pre-existing owned allocation in `parent->slot` (`slotOldLive`), the newly
handed-off allocation in `parent->slot` (`slotNewLive`), and leak/double-free
faults. -/
structure CallerHeap where
  parentLive : Bool
  slotOldLive : Bool
  slotNewLive : Bool
  overwrittenOldLeaked : Bool
  doubleFree : Bool
  deriving DecidableEq, Repr

/-- Clean exit predicate: zero live allocations and zero faults. -/
def isClean (h : CallerHeap) : Bool :=
  !h.parentLive && !h.slotOldLive && !h.slotNewLive &&
    !h.overwrittenOldLeaked && !h.doubleFree

/-- Initial heap after caller allocates `struct box *b = q_alloc(...)` with a
custody-free slot (`b->item` holds no live owned allocation). -/
def freshBoxCustodyFreeSlot : CallerHeap :=
  { parentLive := true
    slotOldLive := false
    slotNewLive := false
    overwrittenOldLeaked := false
    doubleFree := false }

/-- Initial heap after caller allocates `struct box *b = q_alloc(...)` whose
slot `b->item` ALREADY holds a live owned allocation. -/
def freshBoxLiveOldSlot : CallerHeap :=
  { parentLive := true
    slotOldLive := true
    slotNewLive := false
    overwrittenOldLeaked := false
    doubleFree := false }

/-- Initial heap for a stack-local `struct box b;` (`parentLive = false`) with
a custody-free slot. -/
def localStructCustodyFreeSlot : CallerHeap :=
  { parentLive := false
    slotOldLive := false
    slotNewLive := false
    overwrittenOldLeaked := false
    doubleFree := false }

/-- Operational effect of a rule-38k hand-off helper (`b->item = q_alloc(8)`):
allocates a fresh owned block into `b->item`. If `b->item` previously held a
live owned block (`slotOldLive = true`), overwriting it leaks that old block. -/
def runHandoffHelper (h : CallerHeap) : CallerHeap :=
  { h with
    slotOldLive := false
    slotNewLive := true
    overwrittenOldLeaked := h.overwrittenOldLeaked || h.slotOldLive }

/-- Operational effect of a pure scalar-init helper (`b->count = 1`):
preserves all ownership obligations. -/
def runPureScalarHelper (h : CallerHeap) : CallerHeap := h

/-- Caller frees only the outer struct `b` (`q_free(b)`), forgetting `b->item`. -/
def freeParentOnly (h : CallerHeap) : CallerHeap :=
  { h with
    parentLive := false
    doubleFree := h.doubleFree || !h.parentLive }

/-- Caller frees the handed-off slot `b->item` (`q_free(b->item)`). -/
def freeNewSlot (h : CallerHeap) : CallerHeap :=
  { h with
    slotNewLive := false
    doubleFree := h.doubleFree || !h.slotNewLive }

/-- Caller frees both `b->item` and `b` in order. -/
def freeSlotAndParent (h : CallerHeap) : CallerHeap :=
  freeParentOnly (freeNewSlot h)

/-- Negative operational witness 1: caller allocates `struct box *b = q_alloc(...)`,
calls a hand-off helper storing `b->item = q_alloc(8)`, and frees only `b`.
The handed-off `b->item` remains live at exit (memory leak: `isClean = false`). -/
theorem fresh_box_free_parent_only_after_handoff_leaks :
    let hEnd := freeParentOnly (runHandoffHelper freshBoxCustodyFreeSlot)
    hEnd.slotNewLive = true ∧ isClean hEnd = false := by
  decide

/-- Negative operational witness 2: stack-local `struct box b;` passed to a
hand-off helper without freeing `b.item` leaks `b.item` (`isClean = false`). -/
theorem local_struct_unfreed_slot_after_handoff_leaks :
    let hEnd := runHandoffHelper localStructCustodyFreeSlot
    hEnd.slotNewLive = true ∧ isClean hEnd = false := by
  decide

/-- Negative operational witness 3: if `b->item` already held a live owned
allocation before calling the hand-off helper, the overwrite leaks the old
allocation even if the caller frees both the new `b->item` and `b` afterwards.
This proves why `mes_caller_slot` must be discharged at the call site. -/
theorem overwrite_live_old_slot_leaks_even_when_caller_frees_new_slot :
    let hEnd := freeSlotAndParent (runHandoffHelper freshBoxLiveOldSlot)
    hEnd.overwrittenOldLeaked = true ∧ isClean hEnd = false := by
  decide

/-- Positive operational control 1: when `b->item` is custody-free before the
call and the caller frees both `b->item` and `b`, the exit is clean. -/
theorem balanced_handoff_with_custody_free_slot_is_clean :
    isClean (freeSlotAndParent (runHandoffHelper freshBoxCustodyFreeSlot)) = true := by
  decide

/-- Positive operational control 2: caller allocates `b`, calls a pure
scalar-init helper, and frees `b` — exit is clean. -/
theorem pure_scalar_helper_caller_is_clean :
    isClean (freeParentOnly (runPureScalarHelper freshBoxCustodyFreeSlot)) = true := by
  decide

/-! ## Part 4: Prospective caller-half gate soundness -/

/-- Caller parent classification for a prospective direct-call hand-off summary. -/
inductive ParentKind where
  | trackedFreshBox   -- freshly allocated tracked struct in caller
  | trackedLocalBox   -- stack-local tracked struct in caller
  | formalParent      -- caller's own formal parameter (cascades fail-closed)
  deriving DecidableEq, Repr

/-- Prospective caller-half admission gate (`MEMBER-EFFECT-STORES-CALLER-HALF`
discharge conditions): admits a direct hand-off call only when
1. the parent is a tracked caller object (not a formal parent),
2. the member's old value is established custody-free (`oldSlotCustodyFree = true`),
3. the caller discharges the newly acquired slot obligation (`callerFreesNewSlot = true`),
4. if the parent is heap-allocated (`trackedFreshBox`), the caller also frees
   the parent (`callerFreesParent = true`). -/
def prospectiveCallerGate
    (parent : ParentKind)
    (oldSlotCustodyFree : Bool)
    (callerFreesNewSlot : Bool)
    (callerFreesParent : Bool) : Bool :=
  match parent with
  | .formalParent => false
  | .trackedFreshBox => oldSlotCustodyFree && callerFreesNewSlot && callerFreesParent
  | .trackedLocalBox => oldSlotCustodyFree && callerFreesNewSlot

/-- Operational outcome for a caller calling a hand-off helper on `parent`
given initial old-slot custody state and caller cleanup actions. -/
def runCallerScenario
    (parent : ParentKind)
    (oldSlotCustodyFree : Bool)
    (callerFreesNewSlot : Bool)
    (callerFreesParent : Bool) : CallerHeap :=
  let h0 : CallerHeap :=
    { parentLive := match parent with | .trackedFreshBox => true | _ => false
      slotOldLive := !oldSlotCustodyFree
      slotNewLive := false
      overwrittenOldLeaked := false
      doubleFree := false }
  let h1 := runHandoffHelper h0
  let h2 := if callerFreesNewSlot then freeNewSlot h1 else h1
  if callerFreesParent then freeParentOnly h2 else h2

/-- Soundness of the prospective caller-half gate: for every tracked parent
(fresh heap box or stack-local box), whenever `prospectiveCallerGate` admits,
the operational execution is clean (`isClean = true`, zero leaks and zero
double-frees) provided stack-local parents are not spuriously freed. -/
theorem prospective_caller_gate_sound
    (parent : ParentKind)
    (oldFree freesSlot freesParent : Bool)
    (hLocalNoFree : parent = .trackedLocalBox → freesParent = false)
    (hAdmit : prospectiveCallerGate parent oldFree freesSlot freesParent = true) :
    isClean (runCallerScenario parent oldFree freesSlot freesParent) = true := by
  cases parent <;> cases oldFree <;> cases freesSlot <;> cases freesParent <;>
    simp_all [prospectiveCallerGate, runCallerScenario, runHandoffHelper,
      freeNewSlot, freeParentOnly, isClean]

/-- Formal parent cascade: passing a formal parent to a hand-off helper is
never discharged by the caller-half gate (cascades fail-closed). -/
theorem formal_parent_always_cascades_fail_closed
    (oldFree freesSlot freesParent : Bool) :
    prospectiveCallerGate .formalParent oldFree freesSlot freesParent = false := rfl

/-- Unfreed slot refusal: if the caller does not free the handed-off slot,
the prospective caller-half gate never admits. -/
theorem unfreed_slot_never_admitted
    (parent : ParentKind) (oldFree freesParent : Bool) :
    prospectiveCallerGate parent oldFree false freesParent = false := by
  cases parent <;> simp [prospectiveCallerGate]

/-- Unproven old-slot refusal: if the old slot value is not established
custody-free, the prospective caller-half gate never admits. -/
theorem unproven_old_slot_never_admitted
    (parent : ParentKind) (freesSlot freesParent : Bool) :
    prospectiveCallerGate parent false freesSlot freesParent = false := by
  cases parent <;> simp [prospectiveCallerGate]

/-- Combined fail-closed theorem: under the current W4 gate, a caller that
allocates a box, calls a hand-off helper, and frees only the box BOTH leaks
operationally (`isClean = false`) AND is held `Unknown` (never `Safe`). -/
theorem leaky_caller_held_unknown_under_current_gate (helper : HelperBody)
    (hh : hasHandoff helper = true) (callerOtherRefusal : Bool) :
    isClean (freeParentOnly (runHandoffHelper freshBoxCustodyFreeSlot)) = false ∧
      callerVerdict helper callerOtherRefusal = .unknown :=
  ⟨fresh_box_free_parent_only_after_handoff_leaks.2,
   caller_of_handoff_helper_always_unknown helper hh callerOtherRefusal⟩

end QCore.MemberEffectStoresCallerHalf
