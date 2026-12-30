-- SPDX-License-Identifier: Apache-2.0

import QCore.SourceReviewObservations

/-! Card `UNINIT-ARG-STORE-THROUGH-ADDRESS`: Lean 4 parity model for the
must-initialize walk's recognition of `*(&x) = e` in
`crates/qcore-c-gateway/src/index_extent/source_observations.rs`
(`store_through_address_discharges` and `store_through_exact_address`).

Only a plain assignment (`=`) whose left-hand side, after stripping parentheses
alone, is a dereference (`*`) of the exact address (`&`) of a tracked automatic
local `VarDecl` discharges that variable's missing-initialization obligation.
Casts (including narrowing casts like `*(unsigned char *)(&x)`), pointer
arithmetic (`*(&x + k)`), double dereferences (`**(&p)`), compound assignments
(`*(&x) += e`), local pointer aliases (`*p = e`), subscripts (`(&x)[0] = e`),
and non-local targets stay fail-closed. -/

namespace QCore.UninitStoreThroughAddress

open QCore.SourceReviewObservations (Incoming joinMissing)

/-- Abstract syntax of left-hand-side expressions examined by
`store_through_exact_address`. -/
inductive LhsExpr where
  | var (id : Nat) (isAutomaticLocal : Bool)
  | paren (inner : LhsExpr)
  | deref (ptr : LhsExpr)
  | addrOf (target : LhsExpr)
  | cast (inner : LhsExpr)
  | ptrAdd (base : LhsExpr) (offset : Int)
  | subscript (base : LhsExpr) (idx : Int)
  | other
  deriving Repr, DecidableEq

/-- Strip arbitrarily nested parentheses (`strip` in `index_extent.rs`). -/
def stripParens : LhsExpr → LhsExpr
  | .paren inner => stripParens inner
  | e => e

/-- Mirror of `store_through_address_discharges` in `source_observations.rs`:
all four premises are required to discharge missing initialization. -/
def storeThroughAddressDischarges (plainAssignment derefOfAddress
    directVarRef automaticLocal : Bool) : Bool :=
  plainAssignment && derefOfAddress && directVarRef && automaticLocal

/-- Mirror of `store_through_exact_address` in `source_observations.rs`:
returns `some id` only when `lhs`, through parentheses alone, has the exact
shape `*(&x)` for an automatic local `VarDecl` `x`. -/
def storeThroughExactAddress (lhs : LhsExpr) : Option Nat :=
  match stripParens lhs with
  | .deref ptr =>
    match stripParens ptr with
    | .addrOf target =>
      match stripParens target with
      | .var id isAuto =>
        if storeThroughAddressDischarges true true true isAuto then some id else none
      | _ => none
    | _ => none
  | _ => none

/-- Must-initialize state update for an assignment (`plainAssignment = true`
for `=`, `false` for compound assignments like `+=`). -/
def missingAfterStore (plainAssignment : Bool) (lhs : LhsExpr)
    (missing : Nat → Bool) (v : Nat) : Bool :=
  if plainAssignment then
    match storeThroughExactAddress lhs with
    | some id => if v == id then false else missing v
    | none => missing v
  else
    missing v

/-! ## Acceptance theorems -/

/-- Exact `*(&x) = e` for an automatic local `x` discharges `x`. -/
theorem exact_store_through_address_accepts (id : Nat) :
    storeThroughExactAddress (.deref (.addrOf (.var id true))) = some id := by
  simp [storeThroughExactAddress, stripParens, storeThroughAddressDischarges]

/-- Stripping outer parentheses around `*(&x)` preserves acceptance. -/
theorem paren_outer_preserves_acceptance (e : LhsExpr) :
    storeThroughExactAddress (.paren e) = storeThroughExactAddress e := by
  simp [storeThroughExactAddress, stripParens]

/-- Parenthesized forms such as `(*(&(x))) = e` discharge `x`. -/
theorem parenthesized_store_through_address_accepts (id : Nat) :
    storeThroughExactAddress (.paren (.deref (.paren (.addrOf (.paren (.var id true)))))) =
      some id := by
  simp [storeThroughExactAddress, stripParens, storeThroughAddressDischarges]

/-- Plain `*(&x) = e` discharges `x` while leaving every other variable
`y ≠ x` untouched. -/
theorem exact_store_discharges_target_only (id y : Nat) (missing : Nat → Bool) :
    missingAfterStore true (.deref (.addrOf (.var id true))) missing y =
      if y == id then false else missing y := by
  simp [missingAfterStore, exact_store_through_address_accepts]

/-! ## Fail-closed refusal theorems -/

/-- Discharge requires every single premise; if any premise is false,
`storeThroughAddressDischarges` returns `false`. -/
theorem discharge_needs_every_fact (p d r a : Bool)
    (h : storeThroughAddressDischarges p d r a = true) :
    p = true ∧ d = true ∧ r = true ∧ a = true := by
  cases p <;> cases d <;> cases r <;> cases a <;>
    simp [storeThroughAddressDischarges] at h ⊢

/-- Any cast between `*` and `&x` (including narrowing casts) is refused. -/
theorem cast_between_deref_and_addr_refused (inner : LhsExpr) :
    storeThroughExactAddress (.deref (.cast inner)) = none := by
  simp [storeThroughExactAddress, stripParens]

/-- Pointer arithmetic `*(&x + k)` is refused, even for `k = 0`. -/
theorem ptr_arith_refused (base : LhsExpr) (k : Int) :
    storeThroughExactAddress (.deref (.ptrAdd base k)) = none := by
  simp [storeThroughExactAddress, stripParens]

/-- Double dereference `**(&p)` is refused. -/
theorem double_deref_refused (inner : LhsExpr) :
    storeThroughExactAddress (.deref (.deref inner)) = none := by
  simp [storeThroughExactAddress, stripParens]

/-- Dereference of a local pointer alias `*p` is refused. -/
theorem pointer_alias_refused (id : Nat) (isAuto : Bool) :
    storeThroughExactAddress (.deref (.var id isAuto)) = none := by
  simp [storeThroughExactAddress, stripParens]

/-- Array/pointer subscript `(&x)[0]` is refused. -/
theorem subscript_refused (base : LhsExpr) (idx : Int) :
    storeThroughExactAddress (.subscript base idx) = none := by
  simp [storeThroughExactAddress, stripParens]

/-- Non-automatic storage (`static`/`extern` or parameter) is refused. -/
theorem non_automatic_target_refused (id : Nat) :
    storeThroughExactAddress (.deref (.addrOf (.var id false))) = none := by
  simp [storeThroughExactAddress, stripParens, storeThroughAddressDischarges]

/-- Compound assignment (`*(&x) += e`) never discharges `x`, because it reads
`x` before writing it. -/
theorem compound_assign_preserves_missing (lhs : LhsExpr) (missing : Nat → Bool) (v : Nat) :
    missingAfterStore false lhs missing v = missing v := by
  simp [missingAfterStore]

/-- Any refused LHS preserves `missing` for every variable. -/
theorem refused_lhs_preserves_missing (lhs : LhsExpr) (missing : Nat → Bool) (v : Nat)
    (h : storeThroughExactAddress lhs = none) :
    missingAfterStore true lhs missing v = missing v := by
  simp [missingAfterStore, h]

/-- If `*(&x) = e` executes on only one live branch while the other live branch
leaves `x` missing, joining the branches keeps `x` missing. -/
theorem single_branch_store_keeps_missing (id : Nat) (missing : Nat → Bool)
    (hm : missing id = true) :
    let thenEdge : Incoming :=
      { live := true
        missing := missingAfterStore true (.deref (.addrOf (.var id true))) missing id }
    let elseEdge : Incoming := { live := true, missing := missing id }
    joinMissing thenEdge elseEdge = true := by
  simp [joinMissing, missingAfterStore, exact_store_through_address_accepts, hm]

/-- If `*(&x) = e` executes on both live branches, joining them discharges `x`. -/
theorem both_branches_store_discharges (id : Nat) (missing : Nat → Bool) :
    let thenEdge : Incoming :=
      { live := true
        missing := missingAfterStore true (.deref (.addrOf (.var id true))) missing id }
    let elseEdge : Incoming :=
      { live := true
        missing := missingAfterStore true (.deref (.addrOf (.var id true))) missing id }
    joinMissing thenEdge elseEdge = false := by
  simp [joinMissing, missingAfterStore, exact_store_through_address_accepts]

end QCore.UninitStoreThroughAddress
