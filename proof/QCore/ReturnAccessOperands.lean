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
# Access-only return operands: pointer-declarator qualifiers and bound-untracked roots
(Card W43-RETURN-ACCESS-OPERANDS)

Models the two operand-side premises that blocked access-only `return` leaves
(`return p->x;`, `return p->next->x;`):

1. **Top-level pointer-declarator qualifiers** (`typed_field_access.rs`:
   `ADMITTED_POINTER_QUALIFIERS`, `read_declarator_prefix`, `split_declarator`,
   `read_declarator`): qualifiers `const`, `restrict`, `__restrict`, and
   `__restrict__` following `*` (e.g. `const struct item * const p`,
   `struct item * restrict p`) do not change the pointed-to record class or
   introduce side effects, whereas `volatile` and `_Atomic` stay rejected
   fail-closed.
2. **Bound-untracked roots in access-only returns** (`legacy_typed_positions.rs`,
   `legacy_return_family.rs`, `legacy_bound_untracked_store_address.rs`): an
   access-only scalar return (`return r->x;`, `return r->b->x;`) through a
   bound-untracked root discharges when rule 11d's per-path bound-untracked
   premise holds (`eligible`, `absent` or `targetFree`, not `rooted`, not
   `pathRefused`, not `widened`). A pointer-valued return still requires a
   never-bound root, so a tracked or bound pointer can never escape.
-/

namespace QCore.ReturnAccessOperands

open QCore.BoundUntracked (BindingClass Premise premise)

/-- Qualifier appearing after `*` in a C pointer declarator. -/
inductive PointerQualifier where
  | qualConst
  | qualRestrict
  | qualUnderRestrict
  | qualDoubleUnderRestrict
  | qualVolatile
  | qualAtomic
  | qualOther
  deriving DecidableEq, Repr

/-- Mirrors `typed_field_access::is_admitted_pointer_qualifier`. -/
def admittedPointerQualifier : PointerQualifier → Bool
  | .qualConst => true
  | .qualRestrict => true
  | .qualUnderRestrict => true
  | .qualDoubleUnderRestrict => true
  | .qualVolatile => false
  | .qualAtomic => false
  | .qualOther => false

/-- Whether a single-star record-pointer declarator with the given pointee
rejection flag, star count, array flag, and post-`*` qualifiers commits to a
`RecordPointer` type. -/
def admitRecordPointerDeclarator
    (pointeeRejected : Bool) (stars : Nat) (isArray : Bool)
    (postStarQuals : List PointerQualifier) : Bool :=
  !pointeeRejected && (stars == 1) && !isArray &&
    postStarQuals.all admittedPointerQualifier

/-- Kind of value returned by an access-only return expression. -/
inductive ReturnValueKind where
  | scalar
  | pointer
  deriving DecidableEq, Repr

/-- Root binding discipline for an access-only return expression:
- `neverBound`: the body never binds the root (untracked formal/local).
- `boundUntracked`: the body binds the root, and flow checks rule 11d's
  per-path bound-untracked premise plus `!widened`. -/
def boundUntrackedPremise (eligible : Bool) (binding : BindingClass)
    (rooted pathRefused widened : Bool) : Bool :=
  !widened && (premise eligible binding rooted pathRefused == .holds)

/-- Decision for admitting an access-only return expression (`return p->x;` or
`return p->b->x;`) as custody-neutral (`NoOp` exit with root obligations):
- The base declarator must commit to a non-volatile, non-atomic record pointer.
- For a scalar return: either `neverBound` holds (with non-null binding
  `absent` or `targetFree`), or `boundUntrackedPremise` holds.
- For a pointer return: `neverBound` must hold (with non-null binding) and the
  path must not cross a union; bound roots are never admitted for pointer
  returns so owned/tracked pointers cannot escape. -/
def admitAccessOnlyReturn
    (declaratorAdmitted : Bool)
    (valueKind : ReturnValueKind)
    (neverBound : Bool)
    (sawUnion : Bool)
    (eligible : Bool)
    (binding : BindingClass)
    (rooted pathRefused widened : Bool) : Bool :=
  if !declaratorAdmitted then
    false
  else
    let nonNullUntracked := (binding == .absent) || (binding == .targetFree)
    match valueKind with
    | .scalar =>
        (neverBound && nonNullUntracked && !pathRefused) ||
          boundUntrackedPremise eligible binding rooted pathRefused widened
    | .pointer =>
        neverBound && !sawUnion && nonNullUntracked && !pathRefused

/-- Abstract custody map over tracked allocation sites. -/
structure CustodyMap where
  live : Nat → Bool

/-- An admitted access-only return performs no custody transfer and preserves
every tracked site's liveness. -/
def transferAccessOnlyReturn
    (declaratorAdmitted : Bool)
    (valueKind : ReturnValueKind)
    (neverBound sawUnion eligible : Bool)
    (binding : BindingClass)
    (rooted pathRefused widened : Bool)
    (c : CustodyMap) : Option CustodyMap :=
  if admitAccessOnlyReturn declaratorAdmitted valueKind neverBound sawUnion
      eligible binding rooted pathRefused widened
  then some c
  else none

/-! ## Decision vectors -/

def qualifierVectors : List (PointerQualifier × Bool) :=
  [ (.qualConst, true)
  , (.qualRestrict, true)
  , (.qualUnderRestrict, true)
  , (.qualDoubleUnderRestrict, true)
  , (.qualVolatile, false)
  , (.qualAtomic, false)
  , (.qualOther, false) ]

theorem qualifier_vectors_hold :
    qualifierVectors.all (fun (q, exp) => admittedPointerQualifier q == exp) = true := by
  decide

def declaratorVectors : List (Bool × Nat × Bool × List PointerQualifier × Bool) :=
  [ (false, 1, false, [.qualConst], true)
  , (false, 1, false, [.qualRestrict], true)
  , (false, 1, false, [.qualConst, .qualRestrict], true)
  , (false, 1, false, [.qualUnderRestrict], true)
  , (false, 1, false, [.qualDoubleUnderRestrict], true)
  , (false, 1, false, [.qualVolatile], false)
  , (false, 1, false, [.qualAtomic], false)
  , (false, 1, false, [.qualConst, .qualVolatile], false)
  , (true, 1, false, [.qualConst], false)
  , (false, 2, false, [.qualConst], false)
  , (false, 1, true, [.qualConst], false) ]

theorem declarator_vectors_hold :
    declaratorVectors.all (fun (pr, st, arr, qs, exp) =>
      admitRecordPointerDeclarator pr st arr qs == exp) = true := by
  decide

def returnVectors :
    List (Bool × ReturnValueKind × Bool × Bool × Bool × BindingClass × Bool × Bool × Bool × Bool) :=
  [ (true, .scalar, true, false, false, .absent, false, false, false, true)
  , (true, .scalar, false, false, true, .targetFree, false, false, false, true)
  , (true, .scalar, false, false, true, .absent, false, false, false, true)
  , (false, .scalar, true, false, true, .absent, false, false, false, false)
  , (true, .scalar, false, false, true, .nullable, false, false, false, false)
  , (true, .scalar, false, false, true, .tracked, false, false, false, false)
  , (true, .scalar, false, false, true, .unresolved, false, false, false, false)
  , (true, .scalar, false, false, false, .absent, false, false, false, false)
  , (true, .scalar, false, false, true, .absent, true, false, false, false)
  , (true, .scalar, false, false, true, .absent, false, true, false, false)
  , (true, .scalar, false, false, true, .absent, false, false, true, false)
  , (true, .pointer, true, false, false, .absent, false, false, false, true)
  , (true, .pointer, false, false, true, .absent, false, false, false, false)
  , (true, .pointer, true, true, false, .absent, false, false, false, false) ]

theorem return_vectors_hold :
    returnVectors.all (fun (d, k, nb, u, e, b, r, f, w, exp) =>
      admitAccessOnlyReturn d k nb u e b r f w == exp) = true := by
  decide

/-! ## Soundness theorems -/

theorem volatile_pointer_qualifier_rejected
    (pointeeRejected isArray : Bool) (stars : Nat) (qs : List PointerQualifier)
    (h : .qualVolatile ∈ qs) :
    admitRecordPointerDeclarator pointeeRejected stars isArray qs = false := by
  have hall : qs.all admittedPointerQualifier = false := by
    rw [List.all_eq_false]
    exact ⟨.qualVolatile, h, by decide⟩
  simp [admitRecordPointerDeclarator, hall]

theorem atomic_pointer_qualifier_rejected
    (pointeeRejected isArray : Bool) (stars : Nat) (qs : List PointerQualifier)
    (h : .qualAtomic ∈ qs) :
    admitRecordPointerDeclarator pointeeRejected stars isArray qs = false := by
  have hall : qs.all admittedPointerQualifier = false := by
    rw [List.all_eq_false]
    exact ⟨.qualAtomic, h, by decide⟩
  simp [admitRecordPointerDeclarator, hall]

theorem rejected_declarator_never_admits_return
    (k : ReturnValueKind) (nb u e : Bool) (b : BindingClass) (r f w : Bool) :
    admitAccessOnlyReturn false k nb u e b r f w = false := by
  simp [admitAccessOnlyReturn]

theorem pointer_return_through_bound_root_refused
    (d u e : Bool) (b : BindingClass) (r f w : Bool) :
    admitAccessOnlyReturn d .pointer false u e b r f w = false := by
  cases d <;> simp [admitAccessOnlyReturn]

theorem tracked_nullable_or_unresolved_binding_refused
    (d : Bool) (k : ReturnValueKind) (nb u e r f w : Bool) (b : BindingClass)
    (hb : b = .tracked ∨ b = .nullable ∨ b = .unresolved) :
    admitAccessOnlyReturn d k nb u e b r f w = false := by
  rcases hb with rfl | rfl | rfl <;>
    cases d <;> cases k <;> cases nb <;> cases u <;> cases e <;>
    cases r <;> cases f <;> cases w <;>
    simp [admitAccessOnlyReturn, boundUntrackedPremise, premise]

theorem widened_rooted_refused_or_ineligible_bound_scalar_refused
    (d u e : Bool) (b : BindingClass) (r f w : Bool)
    (h : e = false ∨ r = true ∨ f = true ∨ w = true) :
    admitAccessOnlyReturn d .scalar false u e b r f w = false := by
  cases d <;> cases u <;> cases e <;> cases b <;> cases r <;> cases f <;> cases w <;>
    simp_all [admitAccessOnlyReturn, boundUntrackedPremise, premise]

theorem admitted_return_preserves_custody
    (d : Bool) (k : ReturnValueKind) (nb u e : Bool) (b : BindingClass)
    (r f w : Bool) (c post : CustodyMap) (site : Nat)
    (h : transferAccessOnlyReturn d k nb u e b r f w c = some post) :
    post.live site = c.live site := by
  unfold transferAccessOnlyReturn at h
  split at h
  · cases h
    rfl
  · cases h

end QCore.ReturnAccessOperands
