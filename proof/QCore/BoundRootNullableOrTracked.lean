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

import QCore.BoundUntrackedStoreAndAddress

/-!
# Bound-root nullable, tracked, ineligible, and rooted-place boundary
(card CG10-BOUND-ROOT-NULLABLE-OR-TRACKED, gateway rules 10t / 11d / 118)

Formalizes the fail-closed refusal boundary implemented across
`crates/qcore-c-gateway/src/bound_untracked.rs`,
`crates/qcore-c-gateway/src/bound_untracked_store_address.rs`,
`crates/qcore-c-gateway/src/legacy_bound_untracked.rs`,
`crates/qcore-c-gateway/src/legacy_bound_untracked_store_address.rs`, and
`crates/qcore-c-gateway/src/indirect_chain_access.rs` (`chain_owner`).

A typed-place root on a bound variable refuses fail-closed (never `Safe`) in
all four refusal classes:

1. **Possibly-null borrowed alias**: e.g., `r = p->q` before a null test or a
   nullable derived result (`BindingClass.nullable` / `mayBeNull = true`).
2. **Tracked identity that is not a single live non-null identity**: freed /
   not-live tracked identity, nullable tracked identity, or multi-target
   ambiguous tracked identity (`BindingClass.tracked` with non-live, nullable,
   or multi-target binding).
3. **Ineligible root**: address-taken (`&r`), shadowed (`foreignReference = true`
   or `declaredOnce = false`), non-automatic (`formalOrAutomatic = false`), or
   non-pointer (`pointer = false`).
4. **Root with a bound place rooted at it**: `rooted = true` (e.g. a member
   place `r->in.p` carries a binding in the flow state).

Positive controls:
* A **non-null untracked borrowed root** (`eligible = true`, `absent` or
  `targetFree`, `rooted = false`, `refused = false`, `widened = false`) is
  admitted (`Safe`).
* A **single live non-null tracked root** (`targets = [site]`, `unknown = false`,
  `mayBeNull = false`, `derivation = .identity`, `exactlyLive site = true`) is
  admitted via the tracked reading (`Safe`).
-/

namespace QCore.BoundRootNullableOrTracked

open QCore.IndirectScalarAccess (Binding Derivation)
open QCore.IndirectChainAccess (Owner exactlyLive singleIdentity)
open QCore.BoundUntracked (BindingClass Premise Root State Obligation premise bindingClass eligible holds asks rootOwner)
open QCore.BoundUntrackedStoreAndAddress (StoreKind CallPosition AddressShape premiseHolds admitScalarStore admitBorrowedAddress)

/-! ## Verdict model -/

/-- Four-value-compatible gateway verdict for a root-access obligation. -/
inductive AccessVerdict where
  | safe
  | unknown
  | unsafe_
  deriving DecidableEq, Repr

/-- Status of a tracked root binding (one or more tracked targets). -/
inductive TrackedStatus where
  /-- Exactly one known, non-null, identity-derived, live target. -/
  | singleLiveNonNull
  /-- Tracked target is freed / released / not live. -/
  | freed
  /-- Tracked binding is possibly null (unguarded nullable allocation). -/
  | nullableTracked
  /-- Tracked binding has multiple targets (branch-joined ambiguous root). -/
  | multiTargetAmbiguous
  deriving DecidableEq, Repr

/-- The four refusal classes plus the two admitted root shapes. -/
inductive RootCase where
  /-- Class 1: possibly-null borrowed alias or nullable derived result. -/
  | possiblyNullBorrowedAlias
  /-- Class 2: tracked identity that is freed, nullable, or multi-target. -/
  | nonLiveOrAmbiguousTracked (status : TrackedStatus) (h : status ≠ .singleLiveNonNull)
  /-- Class 3: ineligible root (address-taken `&r`, shadowed, non-automatic, non-pointer). -/
  | ineligibleRoot (root : Root) (h : eligible root = false)
  /-- Class 4: root with a bound place rooted at it (`r->f`, `*r`, `r[i]`). -/
  | rootedPlaceBound
  /-- Positive control 1: eligible non-null untracked borrowed root. -/
  | nonNullUntrackedBorrowed (binding : BindingClass)
      (hb : binding = .absent ∨ binding = .targetFree)
  /-- Positive control 2: single live non-null tracked root. -/
  | liveNonNullTracked
  deriving DecidableEq

/-- Abstract decision for a typed-place root access under rules 10t / 11d / 118. -/
def decideRootCase : RootCase → AccessVerdict
  | .possiblyNullBorrowedAlias => .unknown
  | .nonLiveOrAmbiguousTracked .freed _ => .unsafe_
  | .nonLiveOrAmbiguousTracked .nullableTracked _ => .unknown
  | .nonLiveOrAmbiguousTracked .multiTargetAmbiguous _ => .unknown
  | .ineligibleRoot _ _ => .unknown
  | .rootedPlaceBound => .unknown
  | .nonNullUntrackedBorrowed _ _ => .safe
  | .liveNonNullTracked => .safe

/-! ## Class 1: Possibly-null borrowed alias -/

theorem possibly_null_borrowed_alias_refuses_premise (e r f : Bool) :
    premise e .nullable r f ≠ .holds := by
  cases e <;> simp [premise]

theorem possibly_null_borrowed_alias_refuses_store_and_address
    (k : StoreKind) (p : CallPosition) (s : AddressShape) (e r f w : Bool) :
    admitScalarStore k e .nullable r f w = false ∧
      admitBorrowedAddress p s e .nullable r f w = false := by
  exact QCore.BoundUntrackedStoreAndAddress.bound_binding_never_admitted
    k p s e r f w .nullable (Or.inr (Or.inl rfl))

theorem possibly_null_borrowed_alias_refuses_chain_root
    (s : State) (c : Obligation) (b : Binding)
    (hd : c.base.dereferencedRoot = true)
    (hb : s.chain.base.binding c.base.root = some b)
    (hnull : b.mayBeNull = true) :
    rootOwner s c = none := by
  unfold rootOwner
  split <;> simp [IndirectChainAccess.rootOwner, hd, hb, hnull]

theorem possibly_null_borrowed_alias_not_safe :
    decideRootCase .possiblyNullBorrowedAlias ≠ .safe := by
  decide

/-! ## Class 2: Non-live, nullable, or multi-target ambiguous tracked identity -/

theorem tracked_root_refuses_bound_untracked_premise (e r f : Bool) :
    premise e .tracked r f ≠ .holds := by
  cases e <;> simp [premise]

theorem tracked_root_refuses_store_and_address
    (k : StoreKind) (p : CallPosition) (s : AddressShape) (e r f w : Bool) :
    admitScalarStore k e .tracked r f w = false ∧
      admitBorrowedAddress p s e .tracked r f w = false := by
  exact QCore.BoundUntrackedStoreAndAddress.bound_binding_never_admitted
    k p s e r f w .tracked (Or.inl rfl)

theorem freed_tracked_root_refuses_chain_root
    (s : State) (c : Obligation) (b : Binding) (site : Nat)
    (hd : c.base.dereferencedRoot = true)
    (hb : s.chain.base.binding c.base.root = some b)
    (ht : b.targets = [site])
    (hdead : exactlyLive s.chain.base site = false) :
    rootOwner s c = none := by
  have hne : b.targets ≠ [] := by simp [ht]
  rw [QCore.BoundUntracked.a_tracked_root_keeps_the_tracked_reading s c b hb hne]
  unfold IndirectChainAccess.rootOwner
  simp only [hd, ↓reduceIte, hb]
  cases hnull : b.mayBeNull
  · simp only [Bool.false_eq_true, ↓reduceIte]
    unfold singleIdentity
    simp only [ht, hnull, Bool.not_false, Bool.and_true]
    by_cases hok : (!b.unknown && b.derivation == .identity) = true
    · simp [hok, hdead]
    · simp [hok]
  · simp

theorem nullable_tracked_root_refuses_chain_root
    (s : State) (c : Obligation) (b : Binding) (site : Nat)
    (hd : c.base.dereferencedRoot = true)
    (hb : s.chain.base.binding c.base.root = some b)
    (ht : b.targets = [site])
    (hnull : b.mayBeNull = true) :
    rootOwner s c = none := by
  have hne : b.targets ≠ [] := by simp [ht]
  rw [QCore.BoundUntracked.a_tracked_root_keeps_the_tracked_reading s c b hb hne]
  simp [IndirectChainAccess.rootOwner, hd, hb, hnull]

theorem multi_target_tracked_root_refuses_chain_root
    (s : State) (c : Obligation) (b : Binding) (s1 s2 : Nat) (rest : List Nat)
    (hd : c.base.dereferencedRoot = true)
    (hb : s.chain.base.binding c.base.root = some b)
    (ht : b.targets = s1 :: s2 :: rest) :
    rootOwner s c = none := by
  have hne : b.targets ≠ [] := by simp [ht]
  rw [QCore.BoundUntracked.a_tracked_root_keeps_the_tracked_reading s c b hb hne]
  unfold IndirectChainAccess.rootOwner
  simp only [hd, ↓reduceIte, hb]
  cases hnull : b.mayBeNull
  · simp [ht, singleIdentity]
  · simp

theorem non_live_or_ambiguous_tracked_not_safe
    (st : TrackedStatus) (h : st ≠ .singleLiveNonNull) :
    decideRootCase (.nonLiveOrAmbiguousTracked st h) ≠ .safe := by
  cases st with
  | singleLiveNonNull => exact absurd rfl h
  | freed => simp [decideRootCase]
  | nullableTracked => simp [decideRootCase]
  | multiTargetAmbiguous => simp [decideRootCase]

/-! ## Class 3: Ineligible root (address-taken `&r`, shadowed, non-automatic, non-pointer) -/

theorem address_taken_root_refuses_all
    (k : StoreKind) (p : CallPosition) (s : AddressShape)
    (r : Root) (haddr : r.addressTaken = true)
    (b : BindingClass) (rooted refused widened : Bool) :
    eligible r = false ∧
      premise (eligible r) b rooted refused = .ineligible ∧
      admitScalarStore k (eligible r) b rooted refused widened = false ∧
      admitBorrowedAddress p s (eligible r) b rooted refused widened = false := by
  have helig : eligible r = false := by simp [eligible, haddr]
  refine ⟨helig, by simp [helig, premise], ?_⟩
  exact QCore.BoundUntrackedStoreAndAddress.widened_rooted_refused_or_ineligible_never_admitted
    k p s (eligible r) b rooted refused widened (Or.inl helig)

theorem shadowed_root_refuses_all
    (k : StoreKind) (p : CallPosition) (s : AddressShape)
    (r : Root) (hshad : r.foreignReference = true ∨ r.declaredOnce = false)
    (b : BindingClass) (rooted refused widened : Bool) :
    eligible r = false ∧
      premise (eligible r) b rooted refused = .ineligible ∧
      admitScalarStore k (eligible r) b rooted refused widened = false ∧
      admitBorrowedAddress p s (eligible r) b rooted refused widened = false := by
  have helig : eligible r = false := by
    rcases hshad with h | h <;> simp [eligible, h]
  refine ⟨helig, by simp [helig, premise], ?_⟩
  exact QCore.BoundUntrackedStoreAndAddress.widened_rooted_refused_or_ineligible_never_admitted
    k p s (eligible r) b rooted refused widened (Or.inl helig)

theorem ineligible_root_not_safe (r : Root) (h : eligible r = false) :
    decideRootCase (.ineligibleRoot r h) ≠ .safe := by
  simp [decideRootCase]

/-! ## Class 4: Root with a bound place rooted at it -/

theorem rooted_place_bound_refuses_all
    (k : StoreKind) (p : CallPosition) (s : AddressShape)
    (e : Bool) (b : BindingClass) (refused widened : Bool) :
    premise e b true refused ≠ .holds ∧
      admitScalarStore k e b true refused widened = false ∧
      admitBorrowedAddress p s e b true refused widened = false := by
  refine ⟨?_, ?_⟩
  · cases e <;> cases b <;> simp [premise]
  · exact QCore.BoundUntrackedStoreAndAddress.widened_rooted_refused_or_ineligible_never_admitted
      k p s e b true refused widened (Or.inr (Or.inl rfl))

theorem rooted_place_bound_not_safe :
    decideRootCase .rootedPlaceBound ≠ .safe := by
  decide

/-! ## Unified 4-class fail-closed refusal theorem -/

/-- Whether a `RootCase` belongs to one of the four refusal classes. -/
def isRefusalClass : RootCase → Bool
  | .possiblyNullBorrowedAlias => true
  | .nonLiveOrAmbiguousTracked _ _ => true
  | .ineligibleRoot _ _ => true
  | .rootedPlaceBound => true
  | .nonNullUntrackedBorrowed _ _ => false
  | .liveNonNullTracked => false

/-- Every one of the 4 refusal classes refuses fail-closed (never `Safe`). -/
theorem all_four_refusal_classes_never_safe (rc : RootCase)
    (h : isRefusalClass rc = true) :
    decideRootCase rc ≠ .safe := by
  cases rc with
  | possiblyNullBorrowedAlias => exact possibly_null_borrowed_alias_not_safe
  | nonLiveOrAmbiguousTracked st hst => exact non_live_or_ambiguous_tracked_not_safe st hst
  | ineligibleRoot r hr => exact ineligible_root_not_safe r hr
  | rootedPlaceBound => exact rooted_place_bound_not_safe
  | nonNullUntrackedBorrowed _ _ => simp [isRefusalClass] at h
  | liveNonNullTracked => simp [isRefusalClass] at h

/-! ## Positive controls -/

/-- Positive control 1: an eligible, non-null untracked borrowed root (`absent`
or `targetFree`) with no rooted place, no path refusal, and no widening is
admitted for chain access, scalar member store, and single-hop borrowed member
address. -/
theorem non_null_untracked_borrowed_root_admitted
    (b : BindingClass) (hb : b = .absent ∨ b = .targetFree) :
    premise true b false false = .holds ∧
      admitScalarStore .scalar true b false false false = true ∧
      admitBorrowedAddress .borrowed .singleHopArrow true b false false false = true ∧
      decideRootCase (.nonNullUntrackedBorrowed b hb) = .safe := by
  rcases hb with rfl | rfl <;>
    simp [premise, admitScalarStore, admitBorrowedAddress, premiseHolds, decideRootCase]

/-- Positive control 2: a single live, non-null, identity-derived, non-unknown
tracked root resolves via `rootOwner` to `some (.tracked site)` and certifies
`Safe`. -/
theorem live_non_null_tracked_root_admitted
    (s : State) (c : Obligation) (b : Binding) (site : Nat)
    (hd : c.base.dereferencedRoot = true)
    (hb : s.chain.base.binding c.base.root = some b)
    (ht : b.targets = [site])
    (hunk : b.unknown = false)
    (hnull : b.mayBeNull = false)
    (hder : b.derivation = .identity)
    (hlive : exactlyLive s.chain.base site = true) :
    rootOwner s c = some (.tracked site) ∧
      decideRootCase .liveNonNullTracked = .safe := by
  have hne : b.targets ≠ [] := by simp [ht]
  rw [QCore.BoundUntracked.a_tracked_root_keeps_the_tracked_reading s c b hb hne]
  refine ⟨?_, rfl⟩
  simp [IndirectChainAccess.rootOwner, hd, hb, ht, hunk, hnull, hder, singleIdentity, hlive]

/-! ## Function-level verdict composition (sticky fail-closed join) -/

/-- Join of two verdicts: `safe < unknown < unsafe_`. -/
def joinVerdict : AccessVerdict → AccessVerdict → AccessVerdict
  | .safe, v => v
  | .unknown, .unsafe_ => .unsafe_
  | .unknown, _ => .unknown
  | .unsafe_, _ => .unsafe_

/-- Function verdict across a list of root-access cases. -/
def functionVerdict (cases : List RootCase) : AccessVerdict :=
  cases.foldl (fun acc rc => joinVerdict acc (decideRootCase rc)) .safe

theorem joinVerdict_non_safe_left (a b : AccessVerdict) (h : a ≠ .safe) :
    joinVerdict a b ≠ .safe := by
  cases a <;> cases b <;> simp_all [joinVerdict]

theorem joinVerdict_non_safe_right (a b : AccessVerdict) (h : b ≠ .safe) :
    joinVerdict a b ≠ .safe := by
  cases a <;> cases b <;> simp_all [joinVerdict]

theorem foldl_joinVerdict_non_safe (acc : AccessVerdict) (xs : List RootCase)
    (h : acc ≠ .safe) :
    xs.foldl (fun a rc => joinVerdict a (decideRootCase rc)) acc ≠ .safe := by
  induction xs generalizing acc with
  | nil => exact h
  | cons x rest ih =>
      simp only [List.foldl_cons]
      exact ih (joinVerdict acc (decideRootCase x)) (joinVerdict_non_safe_left acc _ h)

/-- If any root access in a function belongs to one of the four refusal classes,
the function verdict is never `Safe`. -/
theorem functionVerdict_refuses_on_any_refusal (xs : List RootCase) (rc : RootCase)
    (hmem : rc ∈ xs) (href : isRefusalClass rc = true) :
    functionVerdict xs ≠ .safe := by
  unfold functionVerdict
  suffices ∀ acc, xs.foldl (fun a r => joinVerdict a (decideRootCase r)) acc ≠ .safe from this .safe
  induction xs with
  | nil => cases hmem
  | cons x rest ih =>
      intro acc
      simp only [List.foldl_cons]
      rcases List.mem_cons.mp hmem with rfl | hrest
      · exact foldl_joinVerdict_non_safe _ rest
          (joinVerdict_non_safe_right acc (decideRootCase rc)
            (all_four_refusal_classes_never_safe rc href))
      · exact ih hrest (joinVerdict acc (decideRootCase x))

end QCore.BoundRootNullableOrTracked
