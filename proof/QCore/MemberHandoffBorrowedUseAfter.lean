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

import QCore.MemberHandoff
import QCore.VerdictSemigroup

/-!
# Borrowed uses of a handed-off member after the store (card MEMBER-EFFECT-STORES-BORROWED-USE-AFTER)

Formalizes the relaxation of `mes_refuse_place_used` in
`crates/qcore-c-gateway/src/member_handoff.rs`
(`place_and_formal_with_post_store_borrows`, `indirect_after_excluding`) and
`crates/qcore-c-gateway/src/legacy_member_handoff.rs`.

## What is proved

* **Borrowed post-store uses admitted.** After a rule-38k hand-off store
  `P->F = V`, a post-store occurrence of `P->F` is admitted when it is:
  - a null test (`!P->F`, `P->F == NULL`),
  - a whole argument at a `Borrowed` position of a direct contracted
    all-`Borrowed` callee whose return mode is `None`,
  - a whole argument at a `Borrowed` position of a direct contracted
    all-`Borrowed` callee whose return mode is `Alias` (such as `memcpy` or
    `memset`) used as a standalone discarded statement, or
  - a single-hop direct field access `P->F->field` through the handed-off
    pointer.
* **Custody and non-danglingness preservation.** Starting from the post-store
  state where the formal `P` is live, the handed-off object `O` is live and
  held in `P->F`, and custody of `O` has been transferred to the caller, any
  sequence of admitted intervening statements and admitted post-store borrowed
  uses preserves all four invariants (`post_store_trace_preserves_custody_and_non_dangling`).
* **Fail-closed negative controls.** Any post-store release, consume, out-slot
  (`&P->F`), rebind/overwrite (`P->F = ...`), copy/alias escape (`x = P->F`),
  captured alias return (`x = memcpy(P->F, ...)`), uncontracted call,
  indirect call (`P->cb(P->F)`), subscript (`P->F[0]`), or deeper hop
  (`P->F->next->val`) refuses fail-closed (`mes_refuse_place_used` or
  `mes_refuse_borrowed_use_after`), as does any intervening release of `P`,
  rebind of `P->F`, aliasing indirect write, uncontracted call, or escaping
  mention of `P`, and any pre-store non-null-test use of `P->F`.
-/

namespace QCore.MemberHandoffBorrowedUseAfter

open QCore.MemberHandoff (Reason)
open QCore.VerdictSemigroup (V)

/-- Whether an occurrence of `P->F` is before or after the hand-off store. -/
inductive SiteOrder where
  | beforeStore
  | afterStore
  deriving DecidableEq, Repr

/-- Classification of a post-store (or pre-store) occurrence of the handed-off
member place `P->F`. -/
inductive PlaceUseKind where
  | nullTest
  | borrowedCallNoAlias
  | borrowedCallAliasDiscarded
  | borrowedCallAliasEscaped
  | borrowedFieldAccess
  | releasePlace
  | consumePlace
  | outSlot
  | rebindPlace
  | copyEscape
  | uncontractedCall
  | indirectCall
  | subscriptAccess
  | deepFieldHop
  deriving DecidableEq, Repr

/-- Classification of an intervening statement between the hand-off store and
a post-store borrowed use (or return). -/
inductive InterveningStmt where
  | siblingMemberAccess
  | pureLocalStmt
  | borrowedDirectCall
  | placeUse (u : PlaceUseKind)
  | releaseFormal
  | consumeFormal
  | aliasOrEscapeFormal
  | uncontractedCall
  | indirectMemberCall
  | aliasingIndirectWrite
  deriving DecidableEq, Repr

/-- Admission predicate for an occurrence of `P->F` at `order`
(`place_and_formal_with_post_store_borrows`). -/
def placeUseAdmitted (order : SiteOrder) (u : PlaceUseKind) : Bool :=
  match order, u with
  | _, .nullTest => true
  | .afterStore, .borrowedCallNoAlias => true
  | .afterStore, .borrowedCallAliasDiscarded => true
  | .afterStore, .borrowedFieldAccess => true
  | _, _ => false

/-- Decision for a single occurrence of `P->F`. -/
def decidePlaceUse (order : SiteOrder) (u : PlaceUseKind) : Option Reason :=
  if placeUseAdmitted order u then none else some .placeUsed

/-- Whether a single post-store statement satisfies the soundness premises
between the hand-off store and return. -/
def postStoreStmtAdmitted : InterveningStmt → Bool
  | .siblingMemberAccess => true
  | .pureLocalStmt => true
  | .borrowedDirectCall => true
  | .placeUse u => placeUseAdmitted .afterStore u
  | .releaseFormal => false
  | .consumeFormal => false
  | .aliasOrEscapeFormal => false
  | .uncontractedCall => false
  | .indirectMemberCall => false
  | .aliasingIndirectWrite => false

/-- Named refusal reason for a post-store statement. -/
def decidePostStoreStmt : InterveningStmt → Option Reason
  | .siblingMemberAccess => none
  | .pureLocalStmt => none
  | .borrowedDirectCall => none
  | .placeUse u => decidePlaceUse .afterStore u
  | .releaseFormal => some .borrowedUseAfter
  | .consumeFormal => some .borrowedUseAfter
  | .aliasOrEscapeFormal => some .borrowedUseAfter
  | .uncontractedCall => some .borrowedUseAfter
  | .indirectMemberCall => some .borrowedUseAfter
  | .aliasingIndirectWrite => some .borrowedUseAfter

/-- Admission of a whole post-store trace of statements. -/
def postStoreTraceAdmitted : List InterveningStmt → Bool
  | [] => true
  | s :: rest => postStoreStmtAdmitted s && postStoreTraceAdmitted rest

/-- Decision for a whole post-store trace: `none` iff every statement is admitted. -/
def decidePostStoreTrace : List InterveningStmt → Option Reason
  | [] => none
  | s :: rest =>
      match decidePostStoreStmt s with
      | some r => some r
      | none => decidePostStoreTrace rest

theorem decidePostStoreStmt_none_iff (s : InterveningStmt) :
    decidePostStoreStmt s = none ↔ postStoreStmtAdmitted s = true := by
  cases s with
  | placeUse u => cases u <;> simp [decidePostStoreStmt, decidePlaceUse, postStoreStmtAdmitted, placeUseAdmitted]
  | _ => simp [decidePostStoreStmt, postStoreStmtAdmitted]

theorem decidePostStoreTrace_none_iff (trace : List InterveningStmt) :
    decidePostStoreTrace trace = none ↔ postStoreTraceAdmitted trace = true := by
  induction trace with
  | nil => simp [decidePostStoreTrace, postStoreTraceAdmitted]
  | cons s rest ih =>
    simp only [decidePostStoreTrace, postStoreTraceAdmitted, Bool.and_eq_true]
    cases h : decidePostStoreStmt s with
    | some r =>
      have hf : postStoreStmtAdmitted s = false := by
        cases h2 : postStoreStmtAdmitted s with
        | false => rfl
        | true =>
          have := (decidePostStoreStmt_none_iff s).mpr h2
          rw [h] at this
          contradiction
      simp [hf]
    | none =>
      have ht : postStoreStmtAdmitted s = true := (decidePostStoreStmt_none_iff s).mp h
      simp [ht, ih]

/-! ## Operational model: custody and non-danglingness after hand-off -/

/-- Abstract post-store custody and liveness state for the formal `P` and the
handed-off object `O` stored in `P->F`. -/
structure HandedOffState where
  /-- Formal `P` is still live and non-dangling. -/
  formalLive : Bool
  /-- Handed-off object `O` is still live (not freed/consumed again). -/
  objectLive : Bool
  /-- Slot `P->F` still holds `O` (not overwritten/rebound). -/
  slotHoldsObject : Bool
  /-- Custody of `O` remains exclusively with the caller (no local/alias escape). -/
  callerCustodyIntact : Bool
  deriving DecidableEq, Repr

/-- The invariant established immediately after an admitted rule-38k hand-off
store `P->F = V`. -/
def HandedOffState.sound (σ : HandedOffState) : Prop :=
  σ.formalLive = true ∧
  σ.objectLive = true ∧
  σ.slotHoldsObject = true ∧
  σ.callerCustodyIntact = true

/-- The initial state right after `P->F = V` completes. -/
def afterStoreState : HandedOffState :=
  { formalLive := true
    objectLive := true
    slotHoldsObject := true
    callerCustodyIntact := true }

/-- Operational effect of a post-store statement on `HandedOffState`. -/
def stepPlaceUse (u : PlaceUseKind) (σ : HandedOffState) : HandedOffState :=
  match u with
  | .nullTest => σ
  | .borrowedCallNoAlias => σ
  | .borrowedCallAliasDiscarded => σ
  | .borrowedFieldAccess => σ
  | .borrowedCallAliasEscaped => { σ with callerCustodyIntact := false }
  | .releasePlace => { σ with objectLive := false }
  | .consumePlace => { σ with objectLive := false, callerCustodyIntact := false }
  | .outSlot => { σ with slotHoldsObject := false, callerCustodyIntact := false }
  | .rebindPlace => { σ with slotHoldsObject := false, callerCustodyIntact := false }
  | .copyEscape => { σ with callerCustodyIntact := false }
  | .uncontractedCall => { σ with objectLive := false, callerCustodyIntact := false }
  | .indirectCall => { σ with objectLive := false, callerCustodyIntact := false }
  | .subscriptAccess => { σ with callerCustodyIntact := false }
  | .deepFieldHop => { σ with callerCustodyIntact := false }

def stepStmt (s : InterveningStmt) (σ : HandedOffState) : HandedOffState :=
  match s with
  | .siblingMemberAccess => σ
  | .pureLocalStmt => σ
  | .borrowedDirectCall => σ
  | .placeUse u => stepPlaceUse u σ
  | .releaseFormal => { σ with formalLive := false, objectLive := false }
  | .consumeFormal => { σ with formalLive := false, callerCustodyIntact := false }
  | .aliasOrEscapeFormal => { σ with callerCustodyIntact := false }
  | .uncontractedCall => { σ with objectLive := false, callerCustodyIntact := false }
  | .indirectMemberCall => { σ with objectLive := false, callerCustodyIntact := false }
  | .aliasingIndirectWrite => { σ with slotHoldsObject := false }

def runTrace : List InterveningStmt → HandedOffState → HandedOffState
  | [], σ => σ
  | s :: rest, σ => runTrace rest (stepStmt s σ)

/-- Every admitted post-store statement preserves the custody and non-danglingness
invariant. -/
theorem admitted_stmt_preserves_sound (s : InterveningStmt) (σ : HandedOffState)
    (hAdm : postStoreStmtAdmitted s = true) (hSound : σ.sound) :
    (stepStmt s σ).sound := by
  cases s with
  | placeUse u =>
    cases u <;> simp [postStoreStmtAdmitted, placeUseAdmitted] at hAdm <;>
      simpa [stepStmt, stepPlaceUse] using hSound
  | siblingMemberAccess | pureLocalStmt | borrowedDirectCall =>
    simpa [stepStmt] using hSound
  | releaseFormal | consumeFormal | aliasOrEscapeFormal | uncontractedCall
  | indirectMemberCall | aliasingIndirectWrite =>
    simp [postStoreStmtAdmitted] at hAdm

/-- Main soundness theorem: any admitted post-store trace starting from
`afterStoreState` preserves formal liveness, handed-off object non-danglingness,
slot stability, and caller custody. -/
theorem post_store_trace_preserves_custody_and_non_dangling
    (trace : List InterveningStmt)
    (hAdm : decidePostStoreTrace trace = none) :
    (runTrace trace afterStoreState).sound := by
  have hBool : postStoreTraceAdmitted trace = true :=
    (decidePostStoreTrace_none_iff trace).mp hAdm
  suffices ∀ (t : List InterveningStmt) (σ : HandedOffState),
      postStoreTraceAdmitted t = true → σ.sound → (runTrace t σ).sound from
    this trace afterStoreState hBool ⟨rfl, rfl, rfl, rfl⟩
  intro t
  induction t with
  | nil => intro σ _ hσ; exact hσ
  | cons s rest ih =>
    intro σ hT hσ
    simp only [postStoreTraceAdmitted, Bool.and_eq_true] at hT
    exact ih (stepStmt s σ) hT.2 (admitted_stmt_preserves_sound s σ hT.1 hσ)

/-! ## Positive admission theorems -/

theorem borrowed_call_no_alias_admitted :
    decidePlaceUse .afterStore .borrowedCallNoAlias = none := rfl

theorem borrowed_call_alias_discarded_admitted :
    decidePlaceUse .afterStore .borrowedCallAliasDiscarded = none := rfl

theorem borrowed_field_access_admitted :
    decidePlaceUse .afterStore .borrowedFieldAccess = none := rfl

theorem null_test_admitted (order : SiteOrder) :
    decidePlaceUse order .nullTest = none := by
  cases order <;> rfl

/-! ## Fail-closed refusal theorems (negative controls) -/

theorem release_place_refused :
    decidePlaceUse .afterStore .releasePlace = some .placeUsed := rfl

theorem consume_place_refused :
    decidePlaceUse .afterStore .consumePlace = some .placeUsed := rfl

theorem out_slot_refused :
    decidePlaceUse .afterStore .outSlot = some .placeUsed := rfl

theorem rebind_place_refused :
    decidePlaceUse .afterStore .rebindPlace = some .placeUsed := rfl

theorem copy_escape_refused :
    decidePlaceUse .afterStore .copyEscape = some .placeUsed := rfl

theorem alias_return_escaped_refused :
    decidePlaceUse .afterStore .borrowedCallAliasEscaped = some .placeUsed := rfl

theorem uncontracted_call_refused :
    decidePlaceUse .afterStore .uncontractedCall = some .placeUsed := rfl

theorem indirect_call_refused :
    decidePlaceUse .afterStore .indirectCall = some .placeUsed := rfl

theorem subscript_access_refused :
    decidePlaceUse .afterStore .subscriptAccess = some .placeUsed := rfl

theorem deep_field_hop_refused :
    decidePlaceUse .afterStore .deepFieldHop = some .placeUsed := rfl

theorem intervening_release_formal_refused :
    decidePostStoreStmt .releaseFormal = some .borrowedUseAfter := rfl

theorem intervening_consume_formal_refused :
    decidePostStoreStmt .consumeFormal = some .borrowedUseAfter := rfl

theorem intervening_alias_formal_refused :
    decidePostStoreStmt .aliasOrEscapeFormal = some .borrowedUseAfter := rfl

theorem intervening_uncontracted_call_refused :
    decidePostStoreStmt .uncontractedCall = some .borrowedUseAfter := rfl

theorem intervening_indirect_member_call_refused :
    decidePostStoreStmt .indirectMemberCall = some .borrowedUseAfter := rfl

theorem intervening_aliasing_write_refused :
    decidePostStoreStmt .aliasingIndirectWrite = some .borrowedUseAfter := rfl

/-- Pre-store non-null-test uses of `P->F` (including pre-store `free(P->F)`)
remain refused by `mes_refuse_place_used`. -/
theorem pre_store_non_null_use_still_refused (u : PlaceUseKind) (h : u ≠ .nullTest) :
    decidePlaceUse .beforeStore u = some .placeUsed := by
  cases u <;> simp [decidePlaceUse, placeUseAdmitted] at *

/-- Verdict mapping: a refused post-store trace is never `Safe`. -/
def verdictOfTrace (trace : List InterveningStmt) : V :=
  match decidePostStoreTrace trace with
  | none => .safe
  | some _ => .unknown

theorem refused_post_store_trace_never_safe (trace : List InterveningStmt) (r : Reason)
    (h : decidePostStoreTrace trace = some r) :
    verdictOfTrace trace ≠ .safe := by
  simp [verdictOfTrace, h]

/-! ## A stored value that may be null

The admission above is about custody. A borrowed use also reads the place as a
non-null pointer, so a value that may be null on some path is admitted only
when every such use stands under a null test of the place
(`member_handoff::unguarded_value_use`, `null_guarded`; the nullness is the
flow's, `value_may_be_null`). -/

/-- Whether the use reads the stored pointer as non-null. Only a null test
does not. -/
def readsNonNull : PlaceUseKind → Bool
  | .nullTest => false
  | _ => true

/-- One post-store use and whether a null test of the place covers it. -/
structure GuardedUse where
  kind : PlaceUseKind
  guarded : Bool
  deriving DecidableEq, Repr

/-- The decision for one post-store use when the stored value may be null. -/
def decideValueUse (mayBeNull : Bool) (u : GuardedUse) : Option Reason :=
  match decidePlaceUse .afterStore u.kind with
  | some r => some r
  | none =>
      if mayBeNull && readsNonNull u.kind && !u.guarded then some .placeUsed else none

/-- The decision for every post-store use. -/
def decideValueUses (mayBeNull : Bool) : List GuardedUse → Option Reason
  | [] => none
  | u :: rest =>
      match decideValueUse mayBeNull u with
      | some r => some r
      | none => decideValueUses mayBeNull rest

/-- On a run where the value is `isNull`, an uncovered non-null read of it is a
null dereference; a covered one does not run. -/
def nullDereference (isNull : Bool) (u : GuardedUse) : Bool :=
  isNull && readsNonNull u.kind && !u.guarded

theorem possibly_null_unguarded_use_refused (k : PlaceUseKind) (h : k ≠ .nullTest) :
    decideValueUse true ⟨k, false⟩ = some .placeUsed := by
  cases k <;> simp_all [decideValueUse, decidePlaceUse, placeUseAdmitted, readsNonNull]

theorem null_check_only_refuses_more (mayBeNull : Bool) (u : GuardedUse)
    (h : decideValueUse mayBeNull u = none) :
    decidePlaceUse .afterStore u.kind = none := by
  unfold decideValueUse at h
  split at h
  · cases h
  · assumption

theorem non_null_value_keeps_the_decision (u : GuardedUse) :
    decideValueUse false u = decidePlaceUse .afterStore u.kind := by
  unfold decideValueUse
  split <;> simp_all

/-- No admitted use dereferences null, whenever the flow's answer covers the
run (`isNull → mayBeNull`). -/
theorem admitted_uses_never_dereference_null (mayBeNull isNull : Bool)
    (uses : List GuardedUse) (hFlow : isNull = true → mayBeNull = true)
    (hAdm : decideValueUses mayBeNull uses = none) :
    ∀ u ∈ uses, nullDereference isNull u = false := by
  induction uses with
  | nil => intro u hu; cases hu
  | cons head rest ih =>
    unfold decideValueUses at hAdm
    split at hAdm
    · cases hAdm
    · rename_i hHead
      intro u hu
      rcases List.mem_cons.mp hu with rfl | hRest
      · rcases u with ⟨k, g⟩
        cases isNull with
        | false => rfl
        | true =>
          have hm := hFlow rfl
          subst hm
          cases k <;> cases g <;>
            simp_all [decideValueUse, decidePlaceUse, placeUseAdmitted, readsNonNull,
              nullDereference]
      · exact ih hAdm u hRest

end QCore.MemberHandoffBorrowedUseAfter
