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

import QCore.BoundUntracked

/-!
# Bound-untracked roots for scalar member stores and borrowed member-address actuals
(Card R135-2, gateway rule 118)

The abstract decision implemented by
`crates/qcore-c-gateway/src/bound_untracked_store_address.rs`
(`premise_holds`, `admit_scalar_store`, `admit_borrowed_address`,
`STORE_VECTORS`, `ADDRESS_VECTORS`) and the flow adapter
`crates/qcore-c-gateway/src/legacy_bound_untracked_store_address.rs`.

Rule 11d (`QCore.BoundUntracked`) established the per-path bound-untracked root
premise (`premise eligible binding rooted refused = .holds`). Rule 118 extends
that premise (with explicit `!widened`) to two strictly custody-neutral
positions:

1. **Scalar member stores (`p->field = scalar`)** — both direct
   `LegacyInstruction::ScalarMemberStore` and multi-hop scalar chains
   (`chain_statement` / `scalar_chains`). Pointer-valued member stores
   (`p->ptr = x`) are never admitted.
2. **Single-hop borrowed member-address actuals (`&p->field`)** at declared
   `Borrowed` formals — both `ContractCall::aggregate_addresses` and the Clang
   `typed_access_positions::argument` path (with `root_untracked_only = true`).
   Custody positions (`Released`, `Consumed`, `Owned`, `Out`, etc.), tracked
   roots on the deferred path, and multi-hop `&p->a->b` are never admitted.
-/

namespace QCore.BoundUntrackedStoreAndAddress

open QCore.BoundUntracked (BindingClass Premise premise)
open QCore.IndirectChainAccess (Owner)

inductive StoreKind where
  | scalar
  | pointer
  deriving DecidableEq, Repr

inductive CallPosition where
  | borrowed
  | custody
  deriving DecidableEq, Repr

inductive AddressShape where
  | singleHopArrow
  | other
  deriving DecidableEq, Repr

/-- `bound_untracked_store_address::premise_holds`. -/
def premiseHolds (eligible : Bool) (binding : BindingClass)
    (rooted refused widened : Bool) : Bool :=
  !widened && (premise eligible binding rooted refused == .holds)

/-- `bound_untracked_store_address::admit_scalar_store`. -/
def admitScalarStore (kind : StoreKind) (eligible : Bool) (binding : BindingClass)
    (rooted refused widened : Bool) : Bool :=
  (kind == .scalar) && premiseHolds eligible binding rooted refused widened

/-- `bound_untracked_store_address::admit_borrowed_address`. -/
def admitBorrowedAddress (pos : CallPosition) (shape : AddressShape)
    (eligible : Bool) (binding : BindingClass)
    (rooted refused widened : Bool) : Bool :=
  (pos == .borrowed) && (shape == .singleHopArrow) &&
    premiseHolds eligible binding rooted refused widened

/-- `chain_owner` on a deferred `root_untracked_only` `&p->field` actual:
only an untracked (`absent` or `targetFree`) eligible root in a non-widened,
non-rooted, unrefused state resolves to `Owner.untracked`; every tracked,
nullable, or unresolved root is refused (`none`). -/
def deferredAddressOwner (eligible : Bool) (binding : BindingClass)
    (rooted refused widened : Bool) : Option Owner :=
  if premiseHolds eligible binding rooted refused widened then some .untracked
  else none

/-- Abstract custody state for frame preservation: a map from tracked sites to
liveness. A scalar member store through a bound-untracked root alters no site. -/
structure CustodyMap where
  live : Nat → Bool

/-- Transfer of an admitted scalar member store on tracked custody sites:
the identity function. -/
def transferScalarStore (kind : StoreKind) (eligible : Bool) (binding : BindingClass)
    (rooted refused widened : Bool) (c : CustodyMap) : CustodyMap :=
  if admitScalarStore kind eligible binding rooted refused widened then c else c

/-! ## Shared decision vectors -/

/-- Shared with `bound_untracked_store_address::STORE_VECTORS`. -/
def storeVectors : List (StoreKind × Bool × BindingClass × Bool × Bool × Bool × Bool) :=
  [ (.scalar, true, .absent, false, false, false, true)
  , (.scalar, true, .targetFree, false, false, false, true)
  , (.pointer, true, .absent, false, false, false, false)
  , (.scalar, false, .absent, false, false, false, false)
  , (.scalar, true, .nullable, false, false, false, false)
  , (.scalar, true, .tracked, false, false, false, false)
  , (.scalar, true, .unresolved, false, false, false, false)
  , (.scalar, true, .absent, true, false, false, false)
  , (.scalar, true, .absent, false, true, false, false)
  , (.scalar, true, .absent, false, false, true, false) ]

/-- Shared with `bound_untracked_store_address::ADDRESS_VECTORS`. -/
def addressVectors :
    List (CallPosition × AddressShape × Bool × BindingClass × Bool × Bool × Bool × Bool) :=
  [ (.borrowed, .singleHopArrow, true, .absent, false, false, false, true)
  , (.borrowed, .singleHopArrow, true, .targetFree, false, false, false, true)
  , (.custody, .singleHopArrow, true, .absent, false, false, false, false)
  , (.borrowed, .other, true, .absent, false, false, false, false)
  , (.borrowed, .singleHopArrow, false, .absent, false, false, false, false)
  , (.borrowed, .singleHopArrow, true, .tracked, false, false, false, false)
  , (.borrowed, .singleHopArrow, true, .nullable, false, false, false, false)
  , (.borrowed, .singleHopArrow, true, .unresolved, false, false, false, false)
  , (.borrowed, .singleHopArrow, true, .absent, true, false, false, false)
  , (.borrowed, .singleHopArrow, true, .absent, false, true, false, false)
  , (.borrowed, .singleHopArrow, true, .absent, false, false, true, false) ]

theorem store_vectors_hold :
    storeVectors.all (fun (k, e, b, r, f, w, exp) =>
      admitScalarStore k e b r f w == exp) = true := by
  decide

theorem address_vectors_hold :
    addressVectors.all (fun (p, s, e, b, r, f, w, exp) =>
      admitBorrowedAddress p s e b r f w == exp) = true := by
  decide

/-! ## Soundness theorems -/

theorem premiseHolds_iff (e : Bool) (b : BindingClass) (r f w : Bool) :
    premiseHolds e b r f w = true ↔
      e = true ∧ (b = .absent ∨ b = .targetFree) ∧ r = false ∧ f = false ∧ w = false := by
  cases e <;> cases b <;> cases r <;> cases f <;> cases w <;>
    simp [premiseHolds, premise]

theorem admitScalarStore_iff (k : StoreKind) (e : Bool) (b : BindingClass) (r f w : Bool) :
    admitScalarStore k e b r f w = true ↔
      k = .scalar ∧ e = true ∧ (b = .absent ∨ b = .targetFree) ∧
        r = false ∧ f = false ∧ w = false := by
  cases k <;> cases e <;> cases b <;> cases r <;> cases f <;> cases w <;>
    simp [admitScalarStore, premiseHolds, premise]

theorem pointer_store_never_admitted (e : Bool) (b : BindingClass) (r f w : Bool) :
    admitScalarStore .pointer e b r f w = false := by
  simp [admitScalarStore]

theorem admitBorrowedAddress_iff (p : CallPosition) (s : AddressShape)
    (e : Bool) (b : BindingClass) (r f w : Bool) :
    admitBorrowedAddress p s e b r f w = true ↔
      p = .borrowed ∧ s = .singleHopArrow ∧ e = true ∧
        (b = .absent ∨ b = .targetFree) ∧ r = false ∧ f = false ∧ w = false := by
  cases p <;> cases s <;> cases e <;> cases b <;> cases r <;> cases f <;> cases w <;>
    simp [admitBorrowedAddress, premiseHolds, premise]

theorem custody_position_never_admitted (s : AddressShape) (e : Bool) (b : BindingClass)
    (r f w : Bool) :
    admitBorrowedAddress .custody s e b r f w = false := by
  simp [admitBorrowedAddress]

theorem multi_hop_address_never_admitted (p : CallPosition) (e : Bool) (b : BindingClass)
    (r f w : Bool) :
    admitBorrowedAddress p .other e b r f w = false := by
  cases p <;> simp [admitBorrowedAddress]

theorem bound_binding_never_admitted (k : StoreKind) (p : CallPosition) (s : AddressShape)
    (e r f w : Bool) (b : BindingClass)
    (hb : b = .tracked ∨ b = .nullable ∨ b = .unresolved) :
    admitScalarStore k e b r f w = false ∧ admitBorrowedAddress p s e b r f w = false := by
  rcases hb with rfl | rfl | rfl <;>
    cases k <;> cases p <;> cases s <;> cases e <;> cases r <;> cases f <;> cases w <;>
    simp [admitScalarStore, admitBorrowedAddress, premiseHolds, premise]

theorem widened_rooted_refused_or_ineligible_never_admitted
    (k : StoreKind) (p : CallPosition) (s : AddressShape)
    (e : Bool) (b : BindingClass) (r f w : Bool)
    (h : e = false ∨ r = true ∨ f = true ∨ w = true) :
    admitScalarStore k e b r f w = false ∧ admitBorrowedAddress p s e b r f w = false := by
  cases k <;> cases p <;> cases s <;> cases e <;> cases b <;> cases r <;> cases f <;> cases w <;>
    simp_all [admitScalarStore, admitBorrowedAddress, premiseHolds, premise]

theorem deferred_address_refuses_tracked_root (e r f w : Bool) :
    deferredAddressOwner e .tracked r f w = none := by
  cases e <;> cases r <;> cases f <;> cases w <;>
    simp [deferredAddressOwner, premiseHolds, premise]

theorem deferred_address_resolves_only_untracked (e : Bool) (b : BindingClass)
    (r f w : Bool) (o : Owner) :
    deferredAddressOwner e b r f w = some o →
      o = .untracked ∧ e = true ∧ (b = .absent ∨ b = .targetFree) ∧
        r = false ∧ f = false ∧ w = false := by
  intro h
  cases e <;> cases b <;> cases r <;> cases f <;> cases w <;>
    simp [deferredAddressOwner, premiseHolds, premise] at h <;>
    subst h <;> simp

theorem scalar_store_preserves_tracked_custody (k : StoreKind) (e : Bool)
    (b : BindingClass) (r f w : Bool) (c : CustodyMap) (site : Nat) :
    (transferScalarStore k e b r f w c).live site = c.live site := by
  simp [transferScalarStore]

end QCore.BoundUntrackedStoreAndAddress
