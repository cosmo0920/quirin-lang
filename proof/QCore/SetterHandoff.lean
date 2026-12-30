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
# Reading a rule-70 setter call as rule 38k's hand-off (card CUSTODY-BREAKAGE-SETTER-HANDOFF)

The abstract rule implemented by `crates/qcore-c-gateway/src/setter_handoff.rs`
(`decide`, `DECISION_VECTORS`) and `legacy_setter_handoff.rs` (the parser's
adapter, lowering an admitted setter call to rule 38k's `PointerStore` with
value class `member-handoff` and the original rule-12t retaining call as its
fallback).

Since CB-4 (`QCore.RetentionPathExitLeak`), a call `set(ctx, p)` to a
same-unit setter whose derived summary is rule 70's path retention, handed a
tracked identity `p` at a path holder below the caller's unrebound formal, was
refused at the exit (`retention-undecided`) with the leak withheld (`Unknown`).
When:

1. the callee's summary is a same-unit derived rule-70 path-retention summary
   (`derivedRule70`),
2. every formal of the setter is `Borrowed` with a `None` result
   (`allBorrowed`),
3. the setter's body consists solely of its unconditional retained stores
   (`bodyOnlyRetainedStores`), and
4. every rule-38k hand-off condition (`QCore.MemberHandoff.decide`, including
   H1–H3 and `mes_caller_slot`) holds for the effective store,

the setter call is read as the hand-off store it performs, inheriting rule 38k's
discharge, stated premise `mes_caller_slot`, and summary withholding. Any
failing condition keeps the call on rule 12t's fail-closed fallback (never
`Safe`).

Theorems:

* `admitted_exactly_when`: `decide f = none ↔ admits f = true`;
* `admitted_implies_member_handoff`: every admitted setter call satisfies
  `MemberHandoff.decide f.handoff = none`;
* `not_derived_rule70_is_refused`, `non_borrowed_formal_is_refused`,
  `extra_body_effects_is_refused`: each setter-side guard is fail-closed;
* `a_handoff_refusal_keeps_the_call_refused`, `h1_place_used_is_refused`,
  `h2_local_used_is_refused`, `h3_stale_value_is_refused`,
  `non_formal_holder_is_refused`: every rule-38k guard is fail-closed;
* `admitted_setter_requires_premise` and `no_summary_with_a_setter_handoff`:
  premise carriage (`mes_caller_slot`) and summary withholding are preserved;
* `refused_setter_never_yields_safe`: a refused setter call stays on the
  retaining fallback and is never `Safe` for a live tracked identity;
* `decision_vectors_hold`: the 16 vectors shared with `setter_handoff.rs`.
-/

namespace QCore.SetterHandoff

open QCore.MemberHandoff

/-- Why a candidate setter call is not read as rule 38k's hand-off
(`setter_handoff::Reason`). -/
inductive Reason where
  | notDerivedRule70
  | nonBorrowedFormal
  | extraBodyEffects
  | handoff (r : QCore.MemberHandoff.Reason)
  deriving DecidableEq, Repr

/-- The facts the decision reads (`setter_handoff::Facts`, field for field). -/
structure Facts where
  derivedRule70 : Bool
  allBorrowed : Bool
  bodyOnlyRetainedStores : Bool
  handoff : QCore.MemberHandoff.Facts
  deriving DecidableEq, Repr

/-- The decision (`setter_handoff::decide`): `none` admits the setter call as
rule 38k's hand-off; `some r` refuses and keeps the rule-12t fallback. -/
def decide (f : Facts) : Option Reason :=
  if !f.derivedRule70 then some .notDerivedRule70
  else if !f.allBorrowed then some .nonBorrowedFormal
  else if !f.bodyOnlyRetainedStores then some .extraBodyEffects
  else (QCore.MemberHandoff.decide f.handoff).map Reason.handoff

/-- Every condition holds. -/
def admits (f : Facts) : Bool :=
  f.derivedRule70 && f.allBorrowed && f.bodyOnlyRetainedStores &&
    QCore.MemberHandoff.admits f.handoff

theorem admitted_exactly_when (f : Facts) : decide f = none ↔ admits f = true := by
  cases h1 : f.derivedRule70 <;> cases h2 : f.allBorrowed <;> cases h3 : f.bodyOnlyRetainedStores
  · simp [decide, admits, h1]
  · simp [decide, admits, h1]
  · simp [decide, admits, h1]
  · simp [decide, admits, h1]
  · simp [decide, admits, h1, h2]
  · simp [decide, admits, h1, h2]
  · simp [decide, admits, h1, h2, h3]
  · simp [decide, admits, h1, h2, h3, QCore.MemberHandoff.admitted_exactly_when]

/-- An admitted setter call satisfies rule 38k's hand-off decision. -/
theorem admitted_implies_member_handoff (f : Facts) (h : decide f = none) :
    QCore.MemberHandoff.decide f.handoff = none := by
  have ha := (admitted_exactly_when f).mp h
  simp only [admits, Bool.and_eq_true] at ha
  exact (QCore.MemberHandoff.admitted_exactly_when f.handoff).mpr ha.2

theorem not_derived_rule70_is_refused (f : Facts) (h : f.derivedRule70 = false) :
    decide f = some .notDerivedRule70 := by
  simp [decide, h]

theorem non_borrowed_formal_is_refused (f : Facts) (h1 : f.derivedRule70 = true)
    (h2 : f.allBorrowed = false) : decide f = some .nonBorrowedFormal := by
  simp [decide, h1, h2]

theorem extra_body_effects_is_refused (f : Facts) (h1 : f.derivedRule70 = true)
    (h2 : f.allBorrowed = true) (h3 : f.bodyOnlyRetainedStores = false) :
    decide f = some .extraBodyEffects := by
  simp [decide, h1, h2, h3]

theorem a_handoff_refusal_keeps_the_call_refused (f : Facts)
    (r : QCore.MemberHandoff.Reason) (h : QCore.MemberHandoff.decide f.handoff = some r) :
    decide f ≠ none := by
  intro hadmit
  have hm := admitted_implies_member_handoff f hadmit
  rw [h] at hm
  cases hm

theorem h1_place_used_is_refused (f : Facts) (h : f.handoff.placeOnlyAtStore = false) :
    decide f ≠ none := by
  intro hadmit
  have ha := (admitted_exactly_when f).mp hadmit
  simp [admits, QCore.MemberHandoff.admits, h] at ha

theorem h2_local_used_is_refused (f : Facts) (h : f.handoff.localKept = false) :
    decide f ≠ none := by
  intro hadmit
  have ha := (admitted_exactly_when f).mp hadmit
  simp [admits, QCore.MemberHandoff.admits, h] at ha

theorem h3_stale_value_is_refused (f : Facts) (h : f.handoff.valueLiveOwed = false) :
    decide f ≠ none := by
  intro hadmit
  have ha := (admitted_exactly_when f).mp hadmit
  simp [admits, QCore.MemberHandoff.admits, h] at ha

theorem non_formal_holder_is_refused (f : Facts) (h : f.handoff.formalRoot = false) :
    decide f ≠ none := by
  intro hadmit
  have ha := (admitted_exactly_when f).mp hadmit
  simp [admits, QCore.MemberHandoff.admits, h] at ha

/-- An admitted setter hand-off carries rule 38k's `mes_caller_slot` premise:
a row holding it without the premise is refused. -/
theorem admitted_setter_requires_premise (row : QCore.MemberHandoff.Row)
    (hh : row.handoffs ≠ []) (hp : QCore.MemberHandoff.premise ∉ row.assumptions) :
    QCore.MemberHandoff.status row = .unknown :=
  QCore.MemberHandoff.a_row_lacking_the_premise_is_refused row hh hp

/-- A body containing an admitted setter hand-off (lowered to a rule-38k
`PointerStore`) publishes no summary. -/
theorem no_summary_with_a_setter_handoff (row : QCore.MemberHandoff.Row)
    (h : row.handoffs ≠ []) :
    QCore.MemberHandoff.publishes row = false :=
  QCore.MemberHandoff.no_summary_with_a_handoff row h

/-- Outcome of a setter call on a live tracked identity: either admitted as
rule 38k's hand-off (requiring `mes_caller_slot`), or kept on rule 12t's
fail-closed fallback (`Unknown` when refused at exit, `Unsafe` when leaking). -/
inductive CallOutcome where
  | handoffSafeWithPremise
  | fallbackUnknown
  | fallbackUnsafe
  deriving DecidableEq, Repr

def callOutcome (f : Facts) (premiseCarried : Bool) (leaksOnOtherPath : Bool) : CallOutcome :=
  match decide f with
  | none =>
    if leaksOnOtherPath then .fallbackUnsafe
    else if premiseCarried then .handoffSafeWithPremise
    else .fallbackUnknown
  | some _ =>
    if leaksOnOtherPath then .fallbackUnsafe else .fallbackUnknown

/-- A refused setter call never yields `handoffSafeWithPremise`. -/
theorem refused_setter_never_yields_safe (f : Facts) (premiseCarried leaksOnOtherPath : Bool)
    (h : decide f ≠ none) :
    callOutcome f premiseCarried leaksOnOtherPath ≠ .handoffSafeWithPremise := by
  unfold callOutcome
  cases hd : decide f with
  | none => exact absurd hd h
  | some _ =>
    cases leaksOnOtherPath <;> simp

/-! ## Shared decision vectors (`setter_handoff::DECISION_VECTORS`) -/

def admitting (v : ValueKind) : Facts :=
  { derivedRule70 := true
    allBorrowed := true
    bodyOnlyRetainedStores := true
    handoff := QCore.MemberHandoff.admitting v }

def decisionVectors : List (Facts × Option Reason) := [
  (admitting .localAcquisition, none),
  (admitting .ownedResult, none),
  ({ admitting .ownedResult with derivedRule70 := false }, some .notDerivedRule70),
  ({ admitting .ownedResult with allBorrowed := false }, some .nonBorrowedFormal),
  ({ admitting .ownedResult with bodyOnlyRetainedStores := false }, some .extraBodyEffects),
  ({ admitting .other with }, some (.handoff .valueShape)),
  ({ admitting .ownedResult with handoff := { QCore.MemberHandoff.admitting .ownedResult with formalRoot := false } },
    some (.handoff .localAliasOfFormal)),
  ({ admitting .ownedResult with handoff := { QCore.MemberHandoff.admitting .ownedResult with placeShape := false } },
    some (.handoff .placeShape)),
  ({ admitting .ownedResult with handoff := { QCore.MemberHandoff.admitting .ownedResult with formalKept := false } },
    some (.handoff .reboundFormal)),
  ({ admitting .ownedResult with handoff := { QCore.MemberHandoff.admitting .ownedResult with notInLoop := false } },
    some (.handoff .loop)),
  ({ admitting .ownedResult with handoff := { QCore.MemberHandoff.admitting .ownedResult with placeOnlyAtStore := false } },
    some (.handoff .placeUsed)),
  ({ admitting .ownedResult with handoff := { QCore.MemberHandoff.admitting .ownedResult with localKept := false } },
    some (.handoff .localUsed)),
  ({ admitting .ownedResult with handoff := { QCore.MemberHandoff.admitting .ownedResult with nothingReleasedAfter := false } },
    some (.handoff .borrowedUseAfter)),
  ({ admitting .ownedResult with handoff := { QCore.MemberHandoff.admitting .ownedResult with untrackedOwner := false } },
    some (.handoff .owner)),
  ({ admitting .ownedResult with handoff := { QCore.MemberHandoff.admitting .ownedResult with oldValueUnbound := false } },
    some (.handoff .ownedOldValue)),
  ({ admitting .ownedResult with handoff := { QCore.MemberHandoff.admitting .ownedResult with valueLiveOwed := false } },
    some (.handoff .staleValue))
]

theorem decision_vectors_hold :
    decisionVectors.all (fun (f, expected) => decide f == expected) = true := by
  decide

theorem decision_vectors_count : decisionVectors.length = 16 := by
  decide

end QCore.SetterHandoff
