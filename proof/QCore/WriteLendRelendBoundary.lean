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

import QCore.WriteLend

/-!
# Write-lend re-lend refusal boundary (`WRITE-LEND-RELEND`)

Lean 4 parity for the non-transitive write-lend boundary in
`crates/qcore-core/src/ownership.rs` (`OwnershipState::lend_range`,
`write_range`, `read_range`, `release`) and
`crates/qcore-core/src/std_buffer.rs` (`BufferEvent::Lend`,
`BufferEvent::Release`).

This module establishes that:

1. Transitive write-lends (`lend(LOAN, ...)`, i.e., lending from any borrowed
   binding — `.shared`, `.mutable`, or `.mutableRange`) are **always refused**
   fail-closed with `.refusedLendOfBorrow`, even for a narrowed sub-range or
   an empty range, and `openWriteLend` returns `none`.
2. Concurrent overlapping lends from an already-lent owner are refused
   fail-closed with `.refusedOverlappingLend`; non-empty lends under a live
   whole-resource borrow are refused with `.refusedWholeBorrowConflict`;
   shadowing an existing binding is refused with `.refusedShadowing`; and
   lending from moved, dropped, aggregate, or unbound names is refused with
   `.refusedNotOwned`.
3. While a write lend is live, owner reads and writes overlapping the lent
   range are refused, owner drop is refused, borrower drop is refused, and
   borrower writes outside the lent range are refused.
4. Positive controls: a direct non-transitive `owner -> borrower` write lend
   is admitted, borrower writes inside the lent range succeed, closing the
   lend cleanly returns full access and drop authority to the owner, and two
   disjoint direct lends from the owner are both admitted (while re-lending
   from either borrower remains refused).
-/

namespace QCore.WriteLendRelendBoundary

open QCore.SlicePermissions
open QCore.WriteLend

/-- Binding states mirroring `qcore_core::ownership::Binding`. -/
inductive BindingKind where
  | owned (resource : Nat)
  | borrowed (resource : Nat) (kind : LoanKind)
  | moved
  | dropped
  | aggregate
  deriving DecidableEq, Repr

/-- Association-list environment mapping binding identifiers to their custody
    state (head shadows nothing because fresh-binding admission refuses
    duplicates). -/
abbrev Env := List (Nat × BindingKind)

/-- Lookup a binding by identifier. -/
def lookup : Env → Nat → Option BindingKind
  | [], _ => none
  | (k, v) :: rest, name => if k == name then some v else lookup rest name

/-- Extract every live loan from the environment. -/
def activeLoans : Env → List WriteLend.Loan
  | [] => []
  | (_, .borrowed resource kind) :: rest =>
      { resource := resource, kind := kind } :: activeLoans rest
  | _ :: rest => activeLoans rest

/-- Whether any live whole-resource borrow holds `resource`. -/
def hasWholeBorrow (loans : List WriteLend.Loan) (resource : Nat) : Bool :=
  loans.any fun loan =>
    loan.resource == resource &&
      match loan.kind with
      | .shared | .mutable => true
      | .mutableRange _ => false

/-- Decision for `OwnershipOp::LendRange` (`lend_range` in `ownership.rs`). -/
inductive LendDecision where
  | admitted
  | refusedShadowing
  | refusedLendOfBorrow
  | refusedWholeBorrowConflict
  | refusedOverlappingLend
  | refusedNotOwned
  deriving DecidableEq, Repr

/-- Decide whether `lend(owner, borrower, r)` is admitted in `env`. -/
def decideLend (env : Env) (owner borrower : Nat) (r : Range) : LendDecision :=
  if (lookup env borrower).isSome then
    .refusedShadowing
  else
    match lookup env owner with
    | some (.owned resource) =>
        let loans := activeLoans env
        if hasWholeBorrow loans resource && decide (r.low < r.high) then
          .refusedWholeBorrowConflict
        else if admitsLend loans resource r then
          .admitted
        else
          .refusedOverlappingLend
    | some (.borrowed _ _) => .refusedLendOfBorrow
    | some .moved | some .dropped | some .aggregate | none => .refusedNotOwned

/-- Open a write lend, returning `some env'` only when `decideLend` admits. -/
def openWriteLend (env : Env) (owner borrower : Nat) (r : Range) : Option Env :=
  match decideLend env owner borrower r, lookup env owner with
  | .admitted, some (.owned resource) =>
      some ((borrower, .borrowed resource (.mutableRange r)) :: env)
  | _, _ => none

/-- Close a write lend at the end of its lexical window (`LendRange` body
    return). -/
def closeWriteLend (env : Env) (borrower : Nat) : Env :=
  env.filter fun entry => entry.1 != borrower

/-- Whether `owner` may read (`write = false`) or write (`write = true`)
    footprint `a` in `env`. -/
def canOwnerAccess (env : Env) (owner : Nat) (write : Bool) (a : Range) : Bool :=
  match lookup env owner with
  | some (.owned resource) => !ownerBlocked (activeLoans env) resource write a
  | _ => false

/-- Whether `borrower` may write footprint `a` through its range lend. -/
def canBorrowerWrite (env : Env) (borrower : Nat) (a : Range) : Bool :=
  match lookup env borrower with
  | some (.borrowed _ (.mutableRange held)) =>
      decide (held.low ≤ a.low) && decide (a.high ≤ held.high)
  | _ => false

/-- Whether `place` may be dropped in `env`. -/
def canDrop (env : Env) (place : Nat) : Bool :=
  match lookup env place with
  | some (.owned resource) => !hasLoan (activeLoans env) resource
  | _ => false

/-! ## 1. Transitive re-lend refusal (`WRITE-LEND-RELEND`) -/

/-- Lending from any borrowed binding (`.shared`, `.mutable`, or
    `.mutableRange`) is always refused with `.refusedLendOfBorrow`, and
    `openWriteLend` returns `none`. -/
theorem transitive_relend_of_any_borrow_refused
    (env : Env) (loanName subBorrower resource : Nat) (kind : LoanKind) (r : Range)
    (fresh : lookup env subBorrower = none)
    (isBorrow : lookup env loanName = some (.borrowed resource kind)) :
    decideLend env loanName subBorrower r = .refusedLendOfBorrow ∧
    openWriteLend env loanName subBorrower r = none := by
  simp [decideLend, openWriteLend, fresh, isBorrow]

/-- Specialization to a range write loan: re-lending from a `.mutableRange`
    loan refuses even when `sub` is a narrowed sub-range of `held` or empty. -/
theorem transitive_relend_of_range_loan_refused
    (env : Env) (loanName subBorrower resource : Nat) (held sub : Range)
    (fresh : lookup env subBorrower = none)
    (isRangeLoan : lookup env loanName = some (.borrowed resource (.mutableRange held))) :
    decideLend env loanName subBorrower sub = .refusedLendOfBorrow ∧
    openWriteLend env loanName subBorrower sub = none :=
  transitive_relend_of_any_borrow_refused env loanName subBorrower resource
    (.mutableRange held) sub fresh isRangeLoan

/-- After opening a direct write lend `owner -> borrower`, attempting to
    re-lend from `borrower` to any fresh `subBorrower` is always refused. -/
theorem relend_after_openWriteLend_always_refused
    (owner borrower subBorrower resource : Nat) (r1 r2 : Range)
    (hbo : borrower ≠ owner) (hsb : subBorrower ≠ borrower) (hso : subBorrower ≠ owner) :
    let env0 : Env := [(owner, .owned resource)]
    let env1 : Env := (borrower, .borrowed resource (.mutableRange r1)) :: env0
    openWriteLend env0 owner borrower r1 = some env1 ∧
    decideLend env1 borrower subBorrower r2 = .refusedLendOfBorrow ∧
    openWriteLend env1 borrower subBorrower r2 = none := by
  have hbo' : (owner == borrower) = false := beq_false_of_ne (Ne.symm hbo)
  have hsb' : (borrower == subBorrower) = false := beq_false_of_ne (Ne.symm hsb)
  have hso' : (owner == subBorrower) = false := beq_false_of_ne (Ne.symm hso)
  simp [decideLend, openWriteLend, lookup, activeLoans, hasWholeBorrow, admitsLend,
    hbo', hsb', hso']

/-! ## 2. Concurrent overlap, whole-borrow, shadowing, and non-owned refusals -/

/-- Attempting to lend an overlapping range from an already-lent owner is
    refused fail-closed with `.refusedOverlappingLend`. -/
theorem overlapping_concurrent_lend_from_owner_refused
    (owner borrower1 borrower2 resource : Nat) (held candidate : Range)
    (h1o : borrower1 ≠ owner) (h21 : borrower2 ≠ borrower1) (h2o : borrower2 ≠ owner)
    (hOverlap : overlaps held candidate = true) :
    let env : Env :=
      [(borrower1, .borrowed resource (.mutableRange held)), (owner, .owned resource)]
    decideLend env owner borrower2 candidate = .refusedOverlappingLend ∧
    openWriteLend env owner borrower2 candidate = none := by
  have h1o' : (borrower1 == owner) = false := beq_false_of_ne h1o
  have h21' : (borrower1 == borrower2) = false := beq_false_of_ne (Ne.symm h21)
  have h2o' : (owner == borrower2) = false := beq_false_of_ne (Ne.symm h2o)
  simp [decideLend, openWriteLend, lookup, activeLoans, hasWholeBorrow, admitsLend,
    blocksLend, h1o', h21', h2o', hOverlap]

/-- A live whole-resource borrow (`.shared` or `.mutable`) refuses any
    non-empty write lend from the owner. -/
theorem whole_borrow_blocks_nonempty_lend
    (owner holder borrower resource : Nat) (kind : LoanKind) (r : Range)
    (hho : holder ≠ owner) (hbh : borrower ≠ holder) (hbo : borrower ≠ owner)
    (nonempty : r.low < r.high) (isWhole : kind = .shared ∨ kind = .mutable) :
    let env : Env := [(holder, .borrowed resource kind), (owner, .owned resource)]
    decideLend env owner borrower r = .refusedWholeBorrowConflict ∧
    openWriteLend env owner borrower r = none := by
  have hho' : (holder == owner) = false := beq_false_of_ne hho
  have hbh' : (holder == borrower) = false := beq_false_of_ne (Ne.symm hbh)
  have hbo' : (owner == borrower) = false := beq_false_of_ne (Ne.symm hbo)
  rcases isWhole with rfl | rfl <;>
    simp [decideLend, openWriteLend, lookup, activeLoans, hasWholeBorrow,
      hho', hbh', hbo', nonempty]

/-- Lending into an already-bound name (including self-lending `borrower = owner`)
    refuses with `.refusedShadowing`. -/
theorem shadowing_borrower_refused
    (env : Env) (owner borrower : Nat) (r : Range) (existing : BindingKind)
    (bound : lookup env borrower = some existing) :
    decideLend env owner borrower r = .refusedShadowing ∧
    openWriteLend env owner borrower r = none := by
  simp [decideLend, openWriteLend, bound]

/-- Lending from a moved, dropped, aggregate, or unbound name refuses with
    `.refusedNotOwned`. -/
theorem non_owned_source_refused
    (env : Env) (owner borrower : Nat) (r : Range)
    (fresh : lookup env borrower = none)
    (notOwned :
      lookup env owner = some .moved ∨
      lookup env owner = some .dropped ∨
      lookup env owner = some .aggregate ∨
      lookup env owner = none) :
    decideLend env owner borrower r = .refusedNotOwned ∧
    openWriteLend env owner borrower r = none := by
  rcases notOwned with h | h | h | h <;>
    simp [decideLend, openWriteLend, fresh, h]

/-! ## 3. Owner exclusion and borrower confinement while a lend is live -/

/-- While `borrower` holds a write lend over `r`, an owner write to any byte
    inside `r` is refused. -/
theorem owner_write_inside_live_lend_refused
    (owner borrower resource : Nat) (r : Range) (i : Nat)
    (hbo : borrower ≠ owner) (inside : r.contains i = true) :
    let env : Env :=
      [(borrower, .borrowed resource (.mutableRange r)), (owner, .owned resource)]
    canOwnerAccess env owner true (writeRange i) = false := by
  have hbo' : (borrower == owner) = false := beq_false_of_ne hbo
  simp [canOwnerAccess, lookup, activeLoans, hbo',
    the_owner_is_excluded_exactly_where_the_loan_holds, inside]

/-- While `borrower` holds a write lend over `r`, an owner read of any byte
    inside `r` is also refused. -/
theorem owner_read_inside_live_lend_refused
    (owner borrower resource : Nat) (r : Range) (i : Nat)
    (hbo : borrower ≠ owner) (inside : r.contains i = true) :
    let env : Env :=
      [(borrower, .borrowed resource (.mutableRange r)), (owner, .owned resource)]
    canOwnerAccess env owner false (writeRange i) = false := by
  have hbo' : (borrower == owner) = false := beq_false_of_ne hbo
  simp [canOwnerAccess, lookup, activeLoans, hbo',
    the_owner_is_excluded_exactly_where_the_loan_holds, inside]

/-- While `borrower` holds a write lend over `r`, dropping `owner` is refused. -/
theorem owner_drop_while_lent_refused
    (owner borrower resource : Nat) (r : Range) (hbo : borrower ≠ owner) :
    let env : Env :=
      [(borrower, .borrowed resource (.mutableRange r)), (owner, .owned resource)]
    canDrop env owner = false := by
  have hbo' : (borrower == owner) = false := beq_false_of_ne hbo
  simp [canDrop, lookup, activeLoans, hasLoan, hbo']

/-- Dropping a borrowed binding is always refused. -/
theorem borrower_drop_refused
    (env : Env) (borrower resource : Nat) (kind : LoanKind)
    (isBorrow : lookup env borrower = some (.borrowed resource kind)) :
    canDrop env borrower = false := by
  simp [canDrop, isBorrow]

/-- A borrower write to any byte outside its lent range `r` is refused. -/
theorem borrower_write_outside_lend_refused
    (env : Env) (borrower resource : Nat) (r : Range) (i : Nat)
    (isRangeLoan : lookup env borrower = some (.borrowed resource (.mutableRange r)))
    (outside : r.contains i = false) :
    canBorrowerWrite env borrower (writeRange i) = false := by
  simp only [Range.contains, Bool.and_eq_false_iff, decide_eq_false_iff_not] at outside
  simp only [canBorrowerWrite, isRangeLoan, writeRange, Bool.and_eq_false_iff]
  rcases outside with hLow | hHigh
  · exact Or.inl (decide_eq_false hLow)
  · exact Or.inr (decide_eq_false (by omega))

/-! ## 4. Positive controls: direct lend, write, clean return, disjoint lends -/

/-- Direct `owner -> borrower` write lend is admitted and installs the range
    loan in the environment. -/
theorem direct_owner_lend_admitted
    (owner borrower resource : Nat) (r : Range) (hbo : borrower ≠ owner) :
    let env0 : Env := [(owner, .owned resource)]
    decideLend env0 owner borrower r = .admitted ∧
    openWriteLend env0 owner borrower r =
      some ((borrower, .borrowed resource (.mutableRange r)) :: env0) := by
  have hbo' : (owner == borrower) = false := beq_false_of_ne (Ne.symm hbo)
  simp [decideLend, openWriteLend, lookup, activeLoans, hasWholeBorrow, admitsLend, hbo']

/-- Inside the admitted write lend, the borrower can write any byte inside `r`. -/
theorem borrower_write_inside_lend_admitted
    (owner borrower resource : Nat) (r : Range) (i : Nat)
    (inside : r.contains i = true) :
    let env1 : Env :=
      [(borrower, .borrowed resource (.mutableRange r)), (owner, .owned resource)]
    canBorrowerWrite env1 borrower (writeRange i) = true := by
  simp only [Range.contains, Bool.and_eq_true, decide_eq_true_eq] at inside
  simp only [canBorrowerWrite, lookup, beq_self_eq_true, ↓reduceIte, writeRange,
    Bool.and_eq_true]
  exact ⟨decide_eq_true inside.1, decide_eq_true (by omega)⟩

/-- Closing the write lend returns the environment to the sole owner binding,
    restoring owner read, owner write, and owner drop authority. -/
theorem owner_access_and_drop_restored_after_return
    (owner borrower resource : Nat) (r : Range) (write : Bool) (i : Nat)
    (hbo : borrower ≠ owner) :
    let env1 : Env :=
      [(borrower, .borrowed resource (.mutableRange r)), (owner, .owned resource)]
    let env2 : Env := closeWriteLend env1 borrower
    env2 = [(owner, .owned resource)] ∧
    canOwnerAccess env2 owner write (writeRange i) = true ∧
    canDrop env2 owner = true := by
  have hbo' : (owner != borrower) = true := bne_iff_ne.mpr (Ne.symm hbo)
  simp [closeWriteLend, canOwnerAccess, canDrop, lookup, activeLoans,
    ownerBlocked, hasLoan, hbo']

/-- Two non-transitive lends directly from `owner` on disjoint ranges `r1`,
    `r2` are both admitted, while re-lending from either borrower to a third
    binding `b3` remains refused. -/
theorem disjoint_owner_lends_both_admitted_and_neither_relendable
    (owner b1 b2 b3 resource : Nat) (r1 r2 r3 : Range)
    (h1o : b1 ≠ owner) (h2o : b2 ≠ owner) (h21 : b2 ≠ b1)
    (h3o : b3 ≠ owner) (h31 : b3 ≠ b1) (h32 : b3 ≠ b2)
    (disjoint : overlaps r1 r2 = false) :
    let env1 : Env := [(b1, .borrowed resource (.mutableRange r1)), (owner, .owned resource)]
    let env2 : Env := (b2, .borrowed resource (.mutableRange r2)) :: env1
    decideLend env1 owner b2 r2 = .admitted ∧
    openWriteLend env1 owner b2 r2 = some env2 ∧
    decideLend env2 b1 b3 r3 = .refusedLendOfBorrow ∧
    decideLend env2 b2 b3 r3 = .refusedLendOfBorrow := by
  have h1o' : (b1 == owner) = false := beq_false_of_ne h1o
  have h2o' : (owner == b2) = false := beq_false_of_ne (Ne.symm h2o)
  have h21' : (b1 == b2) = false := beq_false_of_ne (Ne.symm h21)
  have h3o' : (owner == b3) = false := beq_false_of_ne (Ne.symm h3o)
  have h31' : (b1 == b3) = false := beq_false_of_ne (Ne.symm h31)
  have h32' : (b2 == b3) = false := beq_false_of_ne (Ne.symm h32)
  have h21sym : (b2 == b1) = false := beq_false_of_ne h21
  simp [decideLend, openWriteLend, lookup, activeLoans, hasWholeBorrow, admitsLend,
    blocksLend, h1o', h2o', h21', h3o', h31', h32', h21sym, disjoint]

end QCore.WriteLendRelendBoundary
