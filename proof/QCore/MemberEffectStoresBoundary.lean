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

/-!
# Soundness boundary for member-effect hand-off stores
(card `MEMBER-EFFECT-STORES`, gateway rule 38k)

Complements `QCore.MemberHandoff` by formalizing the fail-closed soundness
boundary between invalid member-effect stores and sound single-hop hand-off
stores under the stated premise `mes_caller_slot`:

* **Fail-closed refusal for invalid stores (`invalid_store_refused_and_never_safe`).**
  Storing a borrowed pointer (`value = .other`), overwriting or double-storing a
  member slot (`placeOnlyAtStore = false` or `oldValueUnbound = false`), storing
  a released/stale pointer (`valueLiveOwed = false` or `localKept = false`), or
  storing into a non-formal / multi-hop / rebound / tracked root
  (`formalRoot = false`, `placeShape = false`, `formalKept = false`,
  `untrackedOwner = false`) all fail `MemberHandoff.decide`, leave any owed
  custody obligation undischarged, and keep the body verdict `Verdict.unknown`
  (never `Verdict.safe`).
* **Sound single-hop hand-off under `mes_caller_slot`
  (`single_hop_handoff_certifies_safe_with_premise`).** A clean single-hop store
  of a live owned call result (`s->slot = q_alloc(8)`) or single-write local
  acquisition (`p = q_alloc(8); s->slot = p`) into an unrebound formal's
  ordinary member discharges the body's obligation for the stored value and
  certifies `Verdict.safe` **iff** `mes_caller_slot` is carried on the row.
  Dropping `mes_caller_slot` keeps the row `Verdict.unknown`.
* **W4 summary withholding (`handoff_callee_summary_withheld_from_callers`).**
  Every body holding a hand-off store publishes no W4 summary, so callers stay
  `Verdict.unknown` (never `Verdict.safe`).
* **Concrete slot-overwrite counterexample (`overwrite_live_slot_leaks_without_premise`).**
  Demonstrates on a concrete heap/slot model why overwriting a slot that already
  holds a caller-owned object leaks that object unless `mes_caller_slot` holds,
  whereas an empty slot hands off custody without leaking.
-/

namespace QCore.MemberEffectStoresBoundary

open QCore.MemberHandoff

/-! ## 1. Four-valued verdicts and row/caller evaluation -/

/-- Four-valued analysis verdict (§L21.2). -/
inductive Verdict where
  | safe
  | pending
  | unknown
  | unsafe_
  deriving DecidableEq, Repr

/-- Lift `MemberHandoff.Status` to `Verdict`. -/
def statusToVerdict : Status → Verdict
  | .safe => .safe
  | .unknown => .unknown

/-- Body-level verdict for a row evaluated under rule 38k. -/
def bodyVerdict (r : Row) : Verdict :=
  statusToVerdict (status r)

/-- Caller-level verdict when calling a callee whose row is `r`: a withheld
summary always produces the fail-closed uncontracted-call refusal (`.unknown`). -/
def callerVerdict (r : Row) (callerSafeAfter : Bool) : Verdict :=
  match callerDecision (publishes r) with
  | .refused => .unknown
  | .lowered => if callerSafeAfter then .safe else .unsafe_

/-- Construct a single-store body row with optional `mes_caller_slot` premise. -/
def singleStoreRow (f : Facts) (carryPremise : Bool) : Row :=
  let base : Row := { handoffs := [f], assumptions := [], otherRefusal := false }
  if carryPremise then carry base else base

/-! ## 2. Fail-closed refusal theorems for invalid member-effect stores -/

/-- Any single-store row whose `Facts` are refused by `decide` fails closed to
`Verdict.unknown` (never `Verdict.safe`), even if `mes_caller_slot` is listed,
and leaves the stored value's custody obligation undischarged. -/
theorem refused_store_never_discharges_or_certifies_safe
    (f : Facts) (carryPremise : Bool) (h : decide f ≠ none) :
    obligationAfter f true = true ∧
    bodyVerdict (singleStoreRow f carryPremise) = .unknown ∧
    bodyVerdict (singleStoreRow f carryPremise) ≠ .safe := by
  have hob : obligationAfter f true = true := by
    unfold obligationAfter
    cases hd : decide f with
    | none => exact absurd hd h
    | some _ => rfl
  have hne : (decide f != none) = true := by
    cases hd : decide f with
    | none => exact absurd hd h
    | some _ => rfl
  have hst : status (singleStoreRow f carryPremise) = .unknown := by
    unfold singleStoreRow status carry
    cases carryPremise <;> simp [hne]
  refine ⟨hob, ?_, ?_⟩
  · simp [bodyVerdict, statusToVerdict, hst]
  · simp [bodyVerdict, statusToVerdict, hst]

/-- Storing a borrowed pointer (`value = .other`) fails closed: it is refused,
discharges no obligation, and never certifies `Verdict.safe`. -/
theorem borrowed_pointer_store_refused (f : Facts) (carryPremise : Bool)
    (h : f.value = .other) :
    decide f = some .valueShape ∧
    bodyVerdict (singleStoreRow f carryPremise) = .unknown ∧
    bodyVerdict (singleStoreRow f carryPremise) ≠ .safe := by
  have hd : MemberHandoff.decide f = some .valueShape := by simp [MemberHandoff.decide, h]
  have hne : decide f ≠ none := by rw [hd]; intro hc; cases hc
  have hres := refused_store_never_discharges_or_certifies_safe f carryPremise hne
  exact ⟨hd, hres.2.1, hres.2.2⟩

/-- Double-storing / overwriting a member slot in the same body
(`placeOnlyAtStore = false`) fails closed and never certifies `Verdict.safe`. -/
theorem double_store_slot_refused (f : Facts) (carryPremise : Bool)
    (h : f.placeOnlyAtStore = false) :
    decide f ≠ none ∧
    bodyVerdict (singleStoreRow f carryPremise) = .unknown ∧
    bodyVerdict (singleStoreRow f carryPremise) ≠ .safe := by
  have hne := a_second_store_keeps_the_refusal f h
  have hres := refused_store_never_discharges_or_certifies_safe f carryPremise hne
  exact ⟨hne, hres.2.1, hres.2.2⟩

/-- Overwriting a member slot whose old value is already bound/live in the
projection (`oldValueUnbound = false`) fails closed and never certifies
`Verdict.safe`. -/
theorem overwrite_bound_old_slot_refused (f : Facts) (carryPremise : Bool)
    (h : f.oldValueUnbound = false) :
    decide f ≠ none ∧
    bodyVerdict (singleStoreRow f carryPremise) = .unknown ∧
    bodyVerdict (singleStoreRow f carryPremise) ≠ .safe := by
  have hne : decide f ≠ none := by
    intro hd
    have ha := (admitted_exactly_when f).mp hd
    simp [admits, h] at ha
  have hres := refused_store_never_discharges_or_certifies_safe f carryPremise hne
  exact ⟨hne, hres.2.1, hres.2.2⟩

/-- Storing a released or stale pointer (`valueLiveOwed = false`) fails closed
and never certifies `Verdict.safe`. -/
theorem released_or_stale_pointer_store_refused (f : Facts) (carryPremise : Bool)
    (h : f.valueLiveOwed = false) :
    decide f ≠ none ∧
    bodyVerdict (singleStoreRow f carryPremise) = .unknown ∧
    bodyVerdict (singleStoreRow f carryPremise) ≠ .safe := by
  have hne := a_released_local_keeps_the_refusal f h
  have hres := refused_store_never_discharges_or_certifies_safe f carryPremise hne
  exact ⟨hne, hres.2.1, hres.2.2⟩

/-- Storing into a non-formal root (`formalRoot = false`), a tracked owner
(`untrackedOwner = false`), a multi-hop/non-ordinary place (`placeShape = false`),
or a rebound formal (`formalKept = false`) fails closed and never certifies
`Verdict.safe`. -/
theorem non_formal_or_invalid_root_store_refused (f : Facts) (carryPremise : Bool)
    (h : f.formalRoot = false ∨ f.untrackedOwner = false ∨
         f.placeShape = false ∨ f.formalKept = false) :
    decide f ≠ none ∧
    bodyVerdict (singleStoreRow f carryPremise) = .unknown ∧
    bodyVerdict (singleStoreRow f carryPremise) ≠ .safe := by
  have hne : decide f ≠ none := by
    intro hd
    have ha := (admitted_exactly_when f).mp hd
    rcases h with h | h | h | h <;> simp [admits, h] at ha
  have hres := refused_store_never_discharges_or_certifies_safe f carryPremise hne
  exact ⟨hne, hres.2.1, hres.2.2⟩

/-! ## 3. Sound single-hop hand-off under `mes_caller_slot` -/

/-- A clean single-hop owned hand-off (`s->slot = q_alloc(8)`) or single-write
local hand-off (`p = q_alloc(8); s->slot = p`) discharges the body's obligation
for the stored value and certifies `Verdict.safe` when `mes_caller_slot` is
carried, while staying `Verdict.unknown` when `mes_caller_slot` is omitted. -/
theorem single_hop_handoff_certifies_safe_with_premise
    (v : ValueKind) (hv : v = .ownedResult ∨ v = .localAcquisition) :
    decide (admitting v) = none ∧
    obligationAfter (admitting v) true = false ∧
    premise ∈ (singleStoreRow (admitting v) true).assumptions ∧
    bodyVerdict (singleStoreRow (admitting v) true) = .safe ∧
    bodyVerdict (singleStoreRow (admitting v) false) = .unknown := by
  rcases hv with rfl | rfl <;> decide

/-- Any body holding a member-effect hand-off store withholds its W4 summary,
so every caller stays `Verdict.unknown` (never `Verdict.safe`). -/
theorem handoff_callee_summary_withheld_from_callers
    (r : Row) (callerSafeAfter : Bool) (h : r.handoffs ≠ []) :
    publishes r = false ∧
    callerVerdict r callerSafeAfter = .unknown ∧
    callerVerdict r callerSafeAfter ≠ .safe := by
  have hp := no_summary_with_a_handoff r h
  refine ⟨hp, ?_, ?_⟩
  · simp [callerVerdict, callerDecision, hp]
  · simp [callerVerdict, callerDecision, hp]

/-! ## 4. Concrete heap-slot model: why `mes_caller_slot` is load-bearing -/

/-- Concrete state of the heap and a formal parameter's pointer slot `s->slot`. -/
structure SlotHeapState where
  /-- Live (allocated, not yet freed) heap object IDs. -/
  live : List Nat
  /-- Object ID currently stored in `s->slot`, if any. -/
  slot : Option Nat
  deriving DecidableEq, Repr

/-- `mes_caller_slot` on the concrete state: `s->slot` holds no live owed
object prior to the hand-off store. -/
def callerSlotPremiseHolds (st : SlotHeapState) : Bool :=
  match st.slot with
  | none => true
  | some id => !st.live.contains id

/-- Concrete semantics of `s->slot = alloc(newId)`: allocates `newId` and
overwrites `s->slot` with `some newId` without freeing any previous target. -/
def execHandoffStore (newId : Nat) (st : SlotHeapState) : SlotHeapState :=
  { live := newId :: st.live, slot := some newId }

/-- Whether any live object is unreachable from `s->slot` (leaked). -/
def hasUnreachableLeak (st : SlotHeapState) : Bool :=
  st.live.any (fun id => st.slot != some id)

/-- **Counterexample & positive control on the concrete slot model**:
1. If `s->slot` already holds a live object `1` (`callerSlotPremiseHolds = false`),
   then `s->slot = alloc(2)` leaks object `1` (`hasUnreachableLeak = true`).
2. If `s->slot` is empty (`callerSlotPremiseHolds = true`), then
   `s->slot = alloc(2)` transfers custody of object `2` with no unreachable leak
   (`hasUnreachableLeak = false`). -/
theorem overwrite_live_slot_leaks_without_premise :
    let occupied : SlotHeapState := { live := [1], slot := some 1 }
    let empty : SlotHeapState := { live := [], slot := none }
    callerSlotPremiseHolds occupied = false ∧
    hasUnreachableLeak (execHandoffStore 2 occupied) = true ∧
    callerSlotPremiseHolds empty = true ∧
    hasUnreachableLeak (execHandoffStore 2 empty) = false := by
  decide

/-! ## 5. Combined boundary soundness theorem -/

/-- Master boundary theorem for card `MEMBER-EFFECT-STORES`:
Whenever a row containing at least one member-effect hand-off store certifies
`Verdict.safe`:
1. Every hand-off store in the row satisfies all rule-38k preconditions
   (`admits f = true`);
2. The stated premise `mes_caller_slot` is carried in the row's assumptions;
3. The callee's W4 summary is withheld, so no caller certifies `Verdict.safe`
   through it. -/
theorem member_effect_stores_boundary_soundness
    (r : Row) (callerSafeAfter : Bool)
    (hne : r.handoffs ≠ []) (hsafe : bodyVerdict r = .safe) :
    (∀ f ∈ r.handoffs, admits f = true) ∧
    premise ∈ r.assumptions ∧
    publishes r = false ∧
    callerVerdict r callerSafeAfter = .unknown := by
  have hst : status r = .safe := by
    unfold bodyVerdict statusToVerdict at hsafe
    cases hs : status r with
    | safe => rfl
    | unknown => rw [hs] at hsafe; cases hsafe
  have hprem : premise ∈ r.assumptions := by
    apply Classical.byContradiction
    intro hn
    have hu := a_row_lacking_the_premise_is_refused r hne hn
    rw [hst] at hu
    cases hu
  have hall : ∀ f ∈ r.handoffs, admits f = true := by
    intro f hf
    have hd : decide f = none := by
      apply Classical.byContradiction
      intro hnd
      have hany : r.handoffs.any (fun g => decide g != none) = true := by
        rw [List.any_eq_true]
        exact ⟨f, hf, by simpa using hnd⟩
      unfold status at hst
      rw [hany] at hst
      simp at hst
    exact (admitted_exactly_when f).mp hd
  have hcall := handoff_callee_summary_withheld_from_callers r callerSafeAfter hne
  exact ⟨hall, hprem, hcall.1, hcall.2.1⟩

end QCore.MemberEffectStoresBoundary
