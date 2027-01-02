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

import QCore.PointerStore
import QCore.PointerStoreDerived
import QCore.BoundUntracked

/-!
# Unresolved-owner pointer-store boundary
(card CG11-UNRESOLVED-OWNER-POINTER-STORES, gateway rule 10v / 11d)

Formalizes the fail-closed refusal boundary implemented across
`crates/qcore-c-gateway/src/pointer_store.rs`,
`crates/qcore-c-gateway/src/pointer_store_derived.rs`,
`crates/qcore-c-gateway/src/legacy_pointer_store.rs`, and
`crates/qcore-c-gateway/src/indirect_chain_access.rs` (`chain_owner`).

Identity-free (neutral) pointer stores (`s->p = 0`, `s->name = "ok"`,
`s->name = s->name + 1`) are admitted only when the flow resolves the
destination's owner as an untracked non-null caller object
(`OwnerClass.untracked`). When the owner does not resolve to an untracked
object, the store refuses fail-closed (`Unknown`, never `Safe`):

1. **Tracked `q_alloc()` owner**: the owner is a live tracked identity
   (`OwnerClass.tracked`); overwriting its member may drop an owning field
   (`Decision.ownedField`).
2. **Freed owner**: the owner's tracked identity is no longer live
   (`exactlyLive = false`), so `rootOwner` fails and yields
   `OwnerClass.unresolved` (`Decision.unresolvedOwner`).
3. **Pointer loaded through `struct S **pp`**: `struct S *s = *pp` refuses the
   reaching path (`refused = true`), so the bound-untracked premise fails
   (`Premise.pathRefused`) and the owner is `OwnerClass.unresolved`.
4. **Branch-joined owner between formal and `q_alloc()`**: the joined binding
   carries a tracked target alongside `unknown = true`, failing
   `singleIdentity` and keeping the tracked reading (`rootOwner = none`,
   `OwnerClass.unresolved`).

Positive control:
* A **resolved untracked formal** (`struct S *s`, never bound in the body)
  resolves to `OwnerClass.untracked` and admits identity-free pointer stores
  (`null`, `string`, `sameObjectDerived`) with `Safe` verdict.
-/

namespace QCore.UnresolvedOwnerPointerStores

open QCore.IndirectScalarAccess (Binding Derivation)
open QCore.IndirectChainAccess (Owner exactlyLive singleIdentity)
open QCore.PointerStore (Value OwnerClass Decision decideStore ownerClass store overwrite oldValueFree Facts)
open QCore.BoundUntracked (BindingClass Premise premise rootOwner)

/-! ## Verdict model -/

/-- Four-value-compatible gateway verdict for a pointer-store obligation. -/
inductive StoreVerdict where
  | safe
  | unknown
  | unsafe_
  deriving DecidableEq, Repr

/-- The four non-untracked owner refusal classes plus the admitted untracked
formal owner. -/
inductive OwnerCase where
  /-- (a) Tracked `q_alloc()` owner (`OwnerClass.tracked`). -/
  | trackedAlloc
  /-- (b) Freed / released owner (`OwnerClass.unresolved`). -/
  | freedOwner
  /-- (c) Pointer loaded through `struct S **pp` (`OwnerClass.unresolved`). -/
  | doublePointerLoad
  /-- (d) Branch-joined owner between formal and `q_alloc()` (`OwnerClass.unresolved`). -/
  | branchJoinedAmbiguous
  /-- Positive control: resolved untracked non-null formal (`OwnerClass.untracked`). -/
  | resolvedUntrackedFormal
  deriving DecidableEq, Repr

/-- The `PointerStore.OwnerClass` corresponding to each `OwnerCase`. -/
def ownerClassOf : OwnerCase → OwnerClass
  | .trackedAlloc => .tracked
  | .freedOwner => .unresolved
  | .doublePointerLoad => .unresolved
  | .branchJoinedAmbiguous => .unresolved
  | .resolvedUntrackedFormal => .untracked

/-- Whether an `OwnerCase` is one of the four unresolved/non-untracked refusal
classes. -/
def isRefusalOwner : OwnerCase → Bool
  | .resolvedUntrackedFormal => false
  | _ => true

/-- Gateway verdict for an identity-free pointer store (`v.neutral = true`,
`carries = false`) into `oc`. -/
def decideStoreCase (v : Value) (oc : OwnerCase) : StoreVerdict :=
  if decideStore v false (ownerClassOf oc) == .admit then .safe else .unknown

/-! ## Case (a): Tracked `q_alloc()` owner -/

theorem tracked_alloc_owner_is_tracked
    (s : IndirectChainAccess.State) (c : IndirectChainAccess.Obligation) (site : Nat)
    (hl : c.links = [])
    (hroot : IndirectChainAccess.rootOwner s c = some (.tracked site)) :
    ownerClass s c = .tracked :=
  PointerStore.a_live_root_is_a_tracked_owner s c site hl hroot

theorem tracked_alloc_owner_refuses_identity_free_store
    (v : Value) (hv : v.neutral = true) (f : Facts) :
    decideStore v false .tracked = .ownedField ∧
      store f v false .tracked = none ∧
      decideStoreCase v .trackedAlloc = .unknown := by
  have hdec : decideStore v false .tracked = .ownedField := by
    cases v <;> simp_all [decideStore, Value.neutral]
  refine ⟨hdec, ?_, ?_⟩
  · exact PointerStore.an_owning_field_overwrite_refuses f v false
  · simp [decideStoreCase, ownerClassOf, hdec]

/-! ## Case (b): Freed owner -/

theorem freed_owner_fails_root_resolution
    (s : BoundUntracked.State) (c : BoundUntracked.Obligation) (b : Binding) (site : Nat)
    (hd : c.base.dereferencedRoot = true)
    (hb : s.chain.base.binding c.base.root = some b)
    (ht : b.targets = [site])
    (hdead : exactlyLive s.chain.base site = false) :
    rootOwner s c = none := by
  have hne : b.targets ≠ [] := by simp [ht]
  rw [BoundUntracked.a_tracked_root_keeps_the_tracked_reading s c b hb hne]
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

theorem freed_owner_refuses_identity_free_store
    (v : Value) (hv : v.neutral = true) (f : Facts) :
    decideStore v false .unresolved = .unresolvedOwner ∧
      store f v false .unresolved = none ∧
      decideStoreCase v .freedOwner = .unknown := by
  have hdec : decideStore v false .unresolved = .unresolvedOwner := by
    cases v <;> simp_all [decideStore, Value.neutral]
  refine ⟨hdec, ?_, ?_⟩
  · simp [store, hdec]
  · simp [decideStoreCase, ownerClassOf, hdec]

/-! ## Case (c): Pointer loaded through `struct S **pp` (`struct S *s = *pp;`) -/

theorem double_pointer_load_refuses_bound_untracked_premise
    (e : Bool) (b : BindingClass) (rooted : Bool) :
    premise e b rooted true ≠ .holds := by
  cases e <;> cases b <;> cases rooted <;> simp [premise]

theorem double_pointer_load_fails_root_resolution
    (s : BoundUntracked.State) (c : BoundUntracked.Obligation)
    (hd : c.base.dereferencedRoot = true)
    (hnb : c.base.rootNeverBound = false)
    (href : s.facts.refused = true)
    (habs : s.chain.base.binding c.base.root = none) :
    rootOwner s c = none := by
  have hholds : BoundUntracked.holds s c.base.root = false := by
    unfold BoundUntracked.holds
    have hneq := double_pointer_load_refuses_bound_untracked_premise
      true (BoundUntracked.bindingClass s.facts.widened (s.chain.base.binding c.base.root))
      (s.facts.rooted c.base.root)
    simp [href, hneq]
  have hasks : BoundUntracked.asks s c = false := by
    simp [BoundUntracked.asks, hholds]
  simp [rootOwner, hasks, IndirectChainAccess.rootOwner, hd, habs, hnb]

theorem double_pointer_load_refuses_identity_free_store
    (v : Value) (hv : v.neutral = true) (f : Facts) :
    decideStore v false .unresolved = .unresolvedOwner ∧
      store f v false .unresolved = none ∧
      decideStoreCase v .doublePointerLoad = .unknown := by
  have hdec : decideStore v false .unresolved = .unresolvedOwner := by
    cases v <;> simp_all [decideStore, Value.neutral]
  refine ⟨hdec, ?_, ?_⟩
  · simp [store, hdec]
  · simp [decideStoreCase, ownerClassOf, hdec]

/-! ## Case (d): Branch-joined owner between formal and `q_alloc()` -/

theorem branch_joined_formal_and_alloc_fails_root_resolution
    (s : BoundUntracked.State) (c : BoundUntracked.Obligation) (b : Binding) (site : Nat)
    (hd : c.base.dereferencedRoot = true)
    (hb : s.chain.base.binding c.base.root = some b)
    (ht : b.targets = [site])
    (hunk : b.unknown = true) :
    rootOwner s c = none := by
  have hne : b.targets ≠ [] := by simp [ht]
  rw [BoundUntracked.a_tracked_root_keeps_the_tracked_reading s c b hb hne]
  unfold IndirectChainAccess.rootOwner
  simp only [hd, ↓reduceIte, hb]
  cases hnull : b.mayBeNull
  · simp [singleIdentity, ht, hunk]
  · simp

theorem branch_joined_owner_refuses_identity_free_store
    (v : Value) (hv : v.neutral = true) (f : Facts) :
    decideStore v false .unresolved = .unresolvedOwner ∧
      store f v false .unresolved = none ∧
      decideStoreCase v .branchJoinedAmbiguous = .unknown := by
  have hdec : decideStore v false .unresolved = .unresolvedOwner := by
    cases v <;> simp_all [decideStore, Value.neutral]
  refine ⟨hdec, ?_, ?_⟩
  · simp [store, hdec]
  · simp [decideStoreCase, ownerClassOf, hdec]

/-! ## Same-object derived stores (`s->name = s->name + 1`) stay refused on non-untracked owners -/

theorem derived_store_refuses_non_untracked_owner
    (r : PointerStoreDerived.Reading) (o : OwnerClass) (ho : o ≠ .untracked) :
    decideStore (PointerStoreDerived.valueOf r) false o ≠ .admit := by
  cases r <;> cases o <;> simp_all [PointerStoreDerived.valueOf, decideStore, Value.neutral]

/-! ## Unified 4-class fail-closed refusal theorem -/

theorem all_four_unresolved_owner_classes_never_safe
    (v : Value) (oc : OwnerCase) (href : isRefusalOwner oc = true) :
    decideStore v false (ownerClassOf oc) ≠ .admit ∧
      decideStoreCase v oc ≠ .safe := by
  have hneq : decideStore v false (ownerClassOf oc) ≠ .admit := by
    cases oc with
    | trackedAlloc => exact PointerStore.an_owned_field_is_never_overwritten v false
    | freedOwner => exact PointerStore.an_unresolved_owner_refuses v false
    | doublePointerLoad => exact PointerStore.an_unresolved_owner_refuses v false
    | branchJoinedAmbiguous => exact PointerStore.an_unresolved_owner_refuses v false
    | resolvedUntrackedFormal => simp [isRefusalOwner] at href
  refine ⟨hneq, ?_⟩
  simp [decideStoreCase, hneq]

/-! ## Positive control: resolved untracked formal admits identity-free stores -/

theorem resolved_untracked_formal_admits_identity_free_stores
    (s : IndirectChainAccess.State) (c : IndirectChainAccess.Obligation) (f : Facts)
    (v : Value) (hv : v = .null ∨ v = .string ∨ v = .sameObjectDerived)
    (hroot : IndirectChainAccess.rootOwner s c = some .untracked)
    (hold : oldValueFree f = true) :
    ownerClass s c = .untracked ∧
      decideStore v false .untracked = .admit ∧
      store f v false .untracked = some (overwrite f) ∧
      decideStoreCase v .resolvedUntrackedFormal = .safe := by
  have ho : ownerClass s c = .untracked :=
    PointerStore.a_never_bound_root_owns_untracked s c hroot
  rcases hv with rfl | rfl | rfl <;>
    simp [ho, decideStore, Value.neutral, store, hold, decideStoreCase, ownerClassOf]

/-! ## Function-level verdict composition (sticky fail-closed join) -/

/-- Join of two verdicts: `safe < unknown < unsafe_`. -/
def joinVerdict : StoreVerdict → StoreVerdict → StoreVerdict
  | .safe, v => v
  | .unknown, .unsafe_ => .unsafe_
  | .unknown, _ => .unknown
  | .unsafe_, _ => .unsafe_

/-- Function verdict across a list of `(Value, OwnerCase)` pointer stores. -/
def functionVerdict (stores : List (Value × OwnerCase)) : StoreVerdict :=
  stores.foldl (fun acc (v, oc) => joinVerdict acc (decideStoreCase v oc)) .safe

theorem joinVerdict_non_safe_left (a b : StoreVerdict) (h : a ≠ .safe) :
    joinVerdict a b ≠ .safe := by
  cases a <;> cases b <;> simp_all [joinVerdict]

theorem joinVerdict_non_safe_right (a b : StoreVerdict) (h : b ≠ .safe) :
    joinVerdict a b ≠ .safe := by
  cases a <;> cases b <;> simp_all [joinVerdict]

theorem foldl_joinVerdict_non_safe (acc : StoreVerdict) (xs : List (Value × OwnerCase))
    (h : acc ≠ .safe) :
    xs.foldl (fun a (v, oc) => joinVerdict a (decideStoreCase v oc)) acc ≠ .safe := by
  induction xs generalizing acc with
  | nil => exact h
  | cons x rest ih =>
      simp only [List.foldl_cons]
      exact ih (joinVerdict acc (decideStoreCase x.1 x.2)) (joinVerdict_non_safe_left acc _ h)

/-- If any pointer store in a function targets an unresolved or tracked owner,
the function verdict is never `Safe`. -/
theorem functionVerdict_refuses_on_any_unresolved_owner
    (xs : List (Value × OwnerCase)) (v : Value) (oc : OwnerCase)
    (hmem : (v, oc) ∈ xs) (href : isRefusalOwner oc = true) :
    functionVerdict xs ≠ .safe := by
  unfold functionVerdict
  suffices ∀ acc,
      xs.foldl (fun a (val, owner) => joinVerdict a (decideStoreCase val owner)) acc ≠ .safe from
    this .safe
  induction xs with
  | nil => cases hmem
  | cons x rest ih =>
      intro acc
      simp only [List.foldl_cons]
      rcases List.mem_cons.mp hmem with rfl | hrest
      · exact foldl_joinVerdict_non_safe _ rest
          (joinVerdict_non_safe_right acc (decideStoreCase v oc)
            (all_four_unresolved_owner_classes_never_safe v oc href).2)
      · exact ih hrest (joinVerdict acc (decideStoreCase x.1 x.2))

end QCore.UnresolvedOwnerPointerStores
