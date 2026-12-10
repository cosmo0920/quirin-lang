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

import QCore.NullDeref
import QCore.CustodyFreeCopy

/-!
# Target-free `Derived(Borrowed)` null-deref premise and read-only literal fallback (card R135-4, gateway rule 120)

The abstract rules implemented by `crates/qcore-c-gateway/src/derived_null_premise_literal.rs`
and wired into `legacy_null_premise.rs`, `custody_free_copy.rs`, and `legacy_transfer.rs`.

## Part 1: Target-free `Derived(Borrowed)` null-deref premise (rule 120a)

Rule 14n (`QCore.NullDeref`) reads a target-free, `unknown`, possibly-null,
unwidened `Identity` binding non-null at a scalar dereference under a recorded
`null-deref:<fn>:<line>:<var>` premise, leaving `state.pointers` untouched so
custody rules still see it as possibly null. Rule 120a extends the derivation
guard to `Derived(Borrowed)` while keeping every other condition unchanged
(including rule 83's `nullOnPath` refusal). Tracked, `Derived(Exact)`,
`Derived(Interior)`, `Mixed`, known, widened, and null-joined bindings are
never premised.

## Part 2: Read-only string-literal formal fallback (rule 120b)

Rule 62 (`QCore.CustodyFreeCopy`) admits `D = "__qcore_literal__"` only when
`D` is an automatic local. Rule 120b admits `F = "__qcore_literal__"` for a
single-level object-pointer formal `F` whose every reference in the function
is read-only (`nullTest`, `dereference`, or `literalRebind`)
and only when `F` is unbound on the incoming state (`st.bindings F = none`).
Any bound destination (a tracked allocation or a W4-bound formal) keeps the
existing alias transfer and its obligation/leak checks.
-/

namespace QCore.DerivedNullPremiseAndLiteralFallback

/-! ## Part 1: Extended rule 14n premise -/

inductive DerivationClass where
  | identity
  | derivedBorrowed
  | derivedExact
  | derivedInterior
  | mixed
  deriving DecidableEq, Repr

def DerivationClass.isAdmitted : DerivationClass → Bool
  | .identity => true
  | .derivedBorrowed => true
  | .derivedExact => false
  | .derivedInterior => false
  | .mixed => false

structure PremiseBinding where
  targetsEmpty : Bool
  unknown : Bool
  mayBeNull : Bool
  derivation : DerivationClass
  widened : Bool
  nullOnPath : Bool
  deriving DecidableEq, Repr

/-- `derived_null_premise_literal::premised_shape`. -/
def premised (b : PremiseBinding) : Bool :=
  b.targetsEmpty && b.unknown && b.mayBeNull && b.derivation.isAdmitted && !b.widened && !b.nullOnPath

/-- The dereference obligation under rule 120a: `some premises` when met,
`none` when refused. -/
def admit (resolves : Bool) (b : PremiseBinding) : Option (List Unit) :=
  if resolves then some [] else if premised b then some [()] else none

/-- Every relied-on rule 120a reading is recorded as a non-empty premise list. -/
theorem relied_on_derived_borrowed_premise_is_listed (resolves : Bool) (b : PremiseBinding)
    (ps : List Unit) (h : admit resolves b = some ps) (hr : resolves = false) : ps ≠ [] := by
  simp [admit, hr] at h
  obtain ⟨_, rfl⟩ := h
  simp

/-- A tracked binding is never premised. -/
theorem tracked_binding_is_never_premised (b : PremiseBinding) (h : b.targetsEmpty = false) :
    premised b = false := by
  simp [premised, h]

/-- `Derived(Exact)`, `Derived(Interior)`, and `Mixed` bindings are never premised. -/
theorem non_borrowed_derived_or_mixed_is_never_premised (b : PremiseBinding)
    (h : b.derivation = .derivedExact ∨ b.derivation = .derivedInterior ∨ b.derivation = .mixed) :
    premised b = false := by
  rcases h with h | h | h <;> simp [premised, DerivationClass.isAdmitted, h]

/-- Known, widened, non-nullable, or rule-83 null-joined bindings are never premised. -/
theorem widened_known_or_null_joined_is_never_premised (b : PremiseBinding)
    (h : b.unknown = false ∨ b.mayBeNull = false ∨ b.widened = true ∨ b.nullOnPath = true) :
    premised b = false := by
  rcases h with h | h | h | h <;> simp [premised, h]

/-- On `Identity` bindings with `nullOnPath = false`, rule 120a agrees with rule 14n. -/
theorem identity_agrees_with_rule_14n (t u m w : Bool) :
    premised ⟨t, u, m, .identity, w, false⟩ = QCore.NullDeref.premised ⟨t, u, m, true, w⟩ := by
  cases t <;> cases u <;> cases m <;> cases w <;> rfl

/-- Shared vector table bound to `derived_null_premise_literal::tests::PREMISED_VECTORS`. -/
def premisedVectors : List (Bool × Bool × Bool × DerivationClass × Bool × Bool × Bool) := [
  (true, true, true, .identity, false, false, true),
  (true, true, true, .derivedBorrowed, false, false, true),
  (true, true, true, .derivedExact, false, false, false),
  (true, true, true, .derivedInterior, false, false, false),
  (true, true, true, .mixed, false, false, false),
  (false, true, true, .derivedBorrowed, false, false, false),
  (true, false, true, .derivedBorrowed, false, false, false),
  (true, true, false, .derivedBorrowed, false, false, false),
  (true, true, true, .derivedBorrowed, true, false, false),
  (true, true, true, .derivedBorrowed, false, true, false)
]

theorem premised_vectors_hold :
    premisedVectors.all (fun (t, u, m, d, w, n, p) => premised ⟨t, u, m, d, w, n⟩ == p) = true := by
  decide

/-! ## Part 2: Read-only string-literal formal fallback -/

inductive FallbackUse where
  | literalRebind
  | nonLiteralRebind
  | nullTest
  | dereference
  | callArgument
  | copyToLocal
  | initLocal
  | «return»
  | write
  | address
  | other
  deriving DecidableEq, Repr

inductive Decision where
  | admit
  | withhold
  deriving DecidableEq, Repr

/-- `derived_null_premise_literal::decide_literal_fallback`. -/
def decideFallbackUse : FallbackUse → Decision
  | .literalRebind => .admit
  | .nullTest => .admit
  | .dereference => .admit
  | .callArgument => .withhold
  | .nonLiteralRebind => .withhold
  | .copyToLocal => .withhold
  | .initLocal => .withhold
  | .«return» => .withhold
  | .write => .withhold
  | .address => .withhold
  | .other => .withhold

/-- Static admission of a formal parameter as a read-only string-literal fallback. -/
def admitsFormal (literals : Bool) (refs : List FallbackUse) : Bool :=
  literals && refs.any (· == .literalRebind) && refs.all (fun u => decideFallbackUse u == .admit)

/-- Any non-read-only use withholds the formal from rule 120b. -/
theorem non_readonly_use_withholds_fallback (literals : Bool) (refs : List FallbackUse)
    (u : FallbackUse)
    (hu : u = .nonLiteralRebind ∨ u = .callArgument ∨ u = .copyToLocal ∨ u = .initLocal ∨
          u = .«return» ∨ u = .write ∨ u = .address ∨ u = .other)
    (hin : u ∈ refs) : admitsFormal literals refs = false := by
  unfold admitsFormal
  cases literals
  · rfl
  · cases h_any : refs.any (· == .literalRebind)
    · rfl
    · simp only [Bool.true_and]
      rw [List.all_eq_false]
      refine ⟨u, hin, ?_⟩
      rcases hu with rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl <;> decide

/-- Ambiguous `__qcore_literal__` withholds every formal. -/
theorem ambiguous_literal_withholds_fallback (refs : List FallbackUse) :
    admitsFormal false refs = false := rfl

/-- Without at least one string-literal rebind, the formal is not admitted. -/
theorem literal_fallback_requires_literal_rebind (literals : Bool) (refs : List FallbackUse)
    (h : .literalRebind ∉ refs) : admitsFormal literals refs = false := by
  unfold admitsFormal
  cases literals
  · rfl
  · have h_any : refs.any (· == .literalRebind) = false := by
      rw [List.any_eq_false]
      intro x hx
      intro heq
      have : x = .literalRebind := by simpa using heq
      exact h (this ▸ hx)
    simp [h_any]

/-- Rule 120b's transfer for `d = src`: fires only when statically admitted
and both `src` and `d` are unbound on the incoming state. Otherwise falls back
to `QCore.CustodyFreeCopy.oldAlias`. -/
def literalFallbackTransfer (staticAdmitted : Bool) (st : QCore.CustodyFreeCopy.State)
    (d src : Nat) : QCore.CustodyFreeCopy.State × Bool :=
  if staticAdmitted && (st.bindings src).isNone && (st.bindings d).isNone then
    (QCore.CustodyFreeCopy.unbind st d, false)
  else
    QCore.CustodyFreeCopy.oldAlias st d src

/-- Rule 120b never creates or discharges any obligation. -/
theorem literal_fallback_changes_no_obligation (admitted : Bool)
    (st : QCore.CustodyFreeCopy.State) (d src : Nat) :
    (literalFallbackTransfer admitted st d src).1.obligations = st.obligations := by
  unfold literalFallbackTransfer QCore.CustodyFreeCopy.oldAlias QCore.CustodyFreeCopy.unbind
  split
  · rfl
  · cases st.bindings src <;> rfl

/-- A bound destination (such as a live tracked pointer or W4-bound formal)
never fires rule 120b and keeps `oldAlias`. -/
theorem bound_destination_keeps_old_transfer (admitted : Bool)
    (st : QCore.CustodyFreeCopy.State) (d src : Nat) (b : QCore.CustodyFreeCopy.Binding)
    (h : st.bindings d = some b) :
    literalFallbackTransfer admitted st d src = QCore.CustodyFreeCopy.oldAlias st d src := by
  simp [literalFallbackTransfer, h]

/-- When statically admitted and both `src` and `d` are unbound, `d` remains
unbound and no unresolved-identity diagnostic is emitted. -/
theorem unbound_admitted_fallback_leaves_unbound_and_silent
    (st : QCore.CustodyFreeCopy.State) (d src : Nat)
    (hs : st.bindings src = none) (hd : st.bindings d = none) :
    (literalFallbackTransfer true st d src).1.bindings d = none ∧
    (literalFallbackTransfer true st d src).2 = false := by
  simp [literalFallbackTransfer, QCore.CustodyFreeCopy.unbind, hs, hd]

/-- Shared vector table bound to `derived_null_premise_literal::tests::FALLBACK_USE_VECTORS`. -/
def fallbackUseVectors : List (FallbackUse × Decision) := [
  (.literalRebind, .admit),
  (.nonLiteralRebind, .withhold),
  (.nullTest, .admit),
  (.dereference, .admit),
  (.callArgument, .withhold),
  (.copyToLocal, .withhold),
  (.initLocal, .withhold),
  (.return, .withhold),
  (.write, .withhold),
  (.address, .withhold),
  (.other, .withhold)
]

theorem fallback_use_vectors_hold :
    fallbackUseVectors.all (fun (u, d) => decideFallbackUse u == d) = true := by
  decide

end QCore.DerivedNullPremiseAndLiteralFallback
