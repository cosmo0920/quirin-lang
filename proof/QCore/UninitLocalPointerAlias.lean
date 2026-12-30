-- SPDX-License-Identifier: Apache-2.0

import QCore.SourceReviewObservations

/-! Card `UNINIT-ARG-LOCAL-POINTER-ALIAS`: Lean 4 parity model for the
must-initialize walk's tracking of block-local pointer aliases `T *p = &x;`
and stores `*p = e` in
`crates/qcore-c-gateway/src/index_extent/source_observations.rs`
(`local_pointer_alias_admitted`, `local_pointer_alias_store_discharges`,
`record_local_ptr_alias`, `deref_of_local_pointer`, and `State::join`).

A block-local automatic pointer `p` initialized to `&x` establishes a must-alias
binding `p ↦ x` only when `p` is automatic, non-volatile, never address-taken,
never reassigned anywhere in the function body, initialized to the uncast exact
address `&x` of a tracked automatic local `x`, and has a pointee type matching
`x`'s type without narrowing cast. A plain assignment (`=`) whose LHS through
parentheses alone is `*p` with matching dereference type discharges `x`'s
missing-initialization obligation. Every other alias or store shape stays
fail-closed. -/

namespace QCore.UninitLocalPointerAlias

open QCore.SourceReviewObservations (Incoming joinMissing)

/-- Declaration facts of a local pointer variable `p` examined at its `VarDecl`. -/
structure PtrDeclFacts where
  automatic : Bool
  volatile : Bool
  addressTaken : Bool
  reassigned : Bool
  pointeeType : Nat
  deriving Repr, DecidableEq

/-- Abstract syntax of a pointer variable's initializer expression. -/
inductive InitExpr where
  | addrOfVar (targetId : Nat) (targetIsAuto : Bool) (targetType : Nat)
  | paren (inner : InitExpr)
  | cast (inner : InitExpr)
  | varRef (otherPtr : Nat)
  | other
  deriving Repr, DecidableEq

/-- Abstract syntax of an assignment left-hand side examined for alias stores. -/
inductive StoreLhs where
  | derefPtr (ptrId : Nat) (derefType : Nat)
  | paren (inner : StoreLhs)
  | derefCast (ptrId : Nat)
  | derefPtrAdd (ptrId : Nat) (offset : Int)
  | doubleDeref (ptrId : Nat)
  | subscript (ptrId : Nat) (idx : Int)
  | other
  deriving Repr, DecidableEq

/-- Strip arbitrarily nested parentheses (`strip` in `index_extent.rs`). -/
def stripInitParens : InitExpr → InitExpr
  | .paren inner => stripInitParens inner
  | e => e

/-- Strip arbitrarily nested parentheses on an assignment LHS. -/
def stripLhsParens : StoreLhs → StoreLhs
  | .paren inner => stripLhsParens inner
  | e => e

/-- Mirror of `local_pointer_alias_admitted` in `source_observations.rs`:
all four premises are required to admit a must-alias binding `p ↦ x`. -/
def localPointerAliasAdmitted (autoNonVolatileUnaddressed neverReassigned
    initIsExactAddrOfLocal pointeeMatchesTarget : Bool) : Bool :=
  autoNonVolatileUnaddressed && neverReassigned && initIsExactAddrOfLocal && pointeeMatchesTarget

/-- Mirror of `local_pointer_alias_store_discharges` in `source_observations.rs`:
all five premises are required for `*p = e` to discharge `x`. -/
def localPointerAliasStoreDischarges (plainAssignment derefOfLocalPtr
    aliasBindingPresent targetIsAutomaticLocal derefTypeMatchesTarget : Bool) : Bool :=
  plainAssignment && derefOfLocalPtr && aliasBindingPresent &&
    targetIsAutomaticLocal && derefTypeMatchesTarget

/-- Must-alias map `ptrId ↦ Option (targetId, targetType)`. -/
abbrev AliasMap := Nat → Option (Nat × Nat)

/-- Empty must-alias map. -/
def emptyAliases : AliasMap := fun _ => none

/-- Must-alias join across control-flow merges (`State::join` intersection):
a binding `p ↦ (x, T)` survives only when both incoming paths agree on it. -/
def joinAliases (a b : AliasMap) : AliasMap :=
  fun p =>
    match a p, b p with
    | some v1, some v2 => if v1 == v2 then some v1 else none
    | _, _ => none

/-- Mirror of `record_local_ptr_alias` in `source_observations.rs`. -/
def recordLocalPtrAlias (ptrId : Nat) (facts : PtrDeclFacts) (init : InitExpr)
    (aliases : AliasMap) : AliasMap :=
  match stripInitParens init with
  | .addrOfVar targetId targetIsAuto targetType =>
    let witnessOk := facts.automatic && !facts.volatile && !facts.addressTaken
    let neverReassigned := !facts.reassigned
    let typeMatches := facts.pointeeType == targetType
    if localPointerAliasAdmitted witnessOk neverReassigned targetIsAuto typeMatches then
      fun p => if p == ptrId then some (targetId, targetType) else aliases p
    else
      aliases
  | _ => aliases

/-- Mirror of `deref_of_local_pointer` + alias lookup in `source_observations.rs`. -/
def aliasStoreTarget (lhs : StoreLhs) (aliases : AliasMap)
    (targetIsAuto : Nat → Bool) : Option Nat :=
  match stripLhsParens lhs with
  | .derefPtr ptrId derefType =>
    match aliases ptrId with
    | some (targetId, targetType) =>
      if localPointerAliasStoreDischarges true true true
          (targetIsAuto targetId) (derefType == targetType) then
        some targetId
      else
        none
    | none => none
  | _ => none

/-- Must-initialize state update for an assignment (`plainAssignment = true`
for `=`, `false` for compound assignments like `+=`). -/
def missingAfterAliasStore (plainAssignment : Bool) (lhs : StoreLhs)
    (aliases : AliasMap) (targetIsAuto : Nat → Bool)
    (missing : Nat → Bool) (v : Nat) : Bool :=
  if plainAssignment then
    match aliasStoreTarget lhs aliases targetIsAuto with
    | some id => if v == id then false else missing v
    | none => missing v
  else
    missing v

/-! ## Acceptance theorems -/

/-- Exact `T *p = &x;` for an automatic, non-volatile, unaddressed,
never-reassigned local pointer `p` and matching automatic local `x` records
`p ↦ (x, T)`. -/
theorem exact_alias_decl_admitted (ptrId targetId ty : Nat) (aliases : AliasMap) :
    let facts : PtrDeclFacts :=
      { automatic := true, volatile := false, addressTaken := false
        reassigned := false, pointeeType := ty }
    recordLocalPtrAlias ptrId facts (.addrOfVar targetId true ty) aliases ptrId =
      some (targetId, ty) := by
  simp [recordLocalPtrAlias, stripInitParens, localPointerAliasAdmitted]

/-- Parenthesized initializer `T *p = (&x);` preserves admission. -/
theorem paren_init_preserves_admission (ptrId : Nat) (facts : PtrDeclFacts)
    (init : InitExpr) (aliases : AliasMap) :
    recordLocalPtrAlias ptrId facts (.paren init) aliases =
      recordLocalPtrAlias ptrId facts init aliases := by
  simp [recordLocalPtrAlias, stripInitParens]

/-- Plain `*p = e` through an admitted alias `p ↦ (x, T)` discharges `x` while
leaving every other variable `y ≠ x` untouched. -/
theorem exact_alias_store_discharges_target_only (ptrId targetId ty y : Nat)
    (missing : Nat → Bool) :
    let facts : PtrDeclFacts :=
      { automatic := true, volatile := false, addressTaken := false
        reassigned := false, pointeeType := ty }
    let aliases := recordLocalPtrAlias ptrId facts (.addrOfVar targetId true ty) emptyAliases
    missingAfterAliasStore true (.derefPtr ptrId ty) aliases (fun _ => true) missing y =
      if y == targetId then false else missing y := by
  simp [missingAfterAliasStore, aliasStoreTarget, stripLhsParens,
    recordLocalPtrAlias, stripInitParens, localPointerAliasAdmitted,
    localPointerAliasStoreDischarges]

/-- Parenthesized LHS `(*p) = e` preserves alias-store discharge. -/
theorem paren_lhs_preserves_discharge (lhs : StoreLhs) (aliases : AliasMap)
    (targetIsAuto : Nat → Bool) :
    aliasStoreTarget (.paren lhs) aliases targetIsAuto =
      aliasStoreTarget lhs aliases targetIsAuto := by
  simp [aliasStoreTarget, stripLhsParens]

/-- If `*p = e` executes on both live branches, joining them discharges `x`. -/
theorem both_branches_alias_store_discharges (ptrId targetId ty : Nat)
    (missing : Nat → Bool) :
    let facts : PtrDeclFacts :=
      { automatic := true, volatile := false, addressTaken := false
        reassigned := false, pointeeType := ty }
    let aliases := recordLocalPtrAlias ptrId facts (.addrOfVar targetId true ty) emptyAliases
    let thenEdge : Incoming :=
      { live := true
        missing := missingAfterAliasStore true (.derefPtr ptrId ty) aliases
          (fun _ => true) missing targetId }
    let elseEdge : Incoming :=
      { live := true
        missing := missingAfterAliasStore true (.derefPtr ptrId ty) aliases
          (fun _ => true) missing targetId }
    joinMissing thenEdge elseEdge = false := by
  simp [joinMissing, missingAfterAliasStore, aliasStoreTarget, stripLhsParens,
    recordLocalPtrAlias, stripInitParens, localPointerAliasAdmitted,
    localPointerAliasStoreDischarges]

/-! ## Fail-closed refusal theorems -/

/-- Admission requires every single premise. -/
theorem admit_needs_every_fact (w nr addr ty : Bool)
    (h : localPointerAliasAdmitted w nr addr ty = true) :
    w = true ∧ nr = true ∧ addr = true ∧ ty = true := by
  cases w <;> cases nr <;> cases addr <;> cases ty <;>
    simp [localPointerAliasAdmitted] at h ⊢

/-- Store discharge requires every single premise. -/
theorem discharge_needs_every_fact (p d b a ty : Bool)
    (h : localPointerAliasStoreDischarges p d b a ty = true) :
    p = true ∧ d = true ∧ b = true ∧ a = true ∧ ty = true := by
  cases p <;> cases d <;> cases b <;> cases a <;> cases ty <;>
    simp [localPointerAliasStoreDischarges] at h ⊢

/-- A reassigned pointer (`reassigned = true`) is refused at declaration. -/
theorem reassigned_pointer_refused (ptrId targetId ty : Nat) (aliases : AliasMap)
    (h : aliases ptrId = none) :
    let facts : PtrDeclFacts :=
      { automatic := true, volatile := false, addressTaken := false
        reassigned := true, pointeeType := ty }
    recordLocalPtrAlias ptrId facts (.addrOfVar targetId true ty) aliases ptrId = none := by
  simp [recordLocalPtrAlias, stripInitParens, localPointerAliasAdmitted, h]

/-- An address-taken pointer (`addressTaken = true`) is refused at declaration. -/
theorem address_taken_pointer_refused (ptrId targetId ty : Nat) (aliases : AliasMap)
    (h : aliases ptrId = none) :
    let facts : PtrDeclFacts :=
      { automatic := true, volatile := false, addressTaken := true
        reassigned := false, pointeeType := ty }
    recordLocalPtrAlias ptrId facts (.addrOfVar targetId true ty) aliases ptrId = none := by
  simp [recordLocalPtrAlias, stripInitParens, localPointerAliasAdmitted, h]

/-- A `volatile` pointer (`volatile = true`) is refused at declaration. -/
theorem volatile_pointer_refused (ptrId targetId ty : Nat) (aliases : AliasMap)
    (h : aliases ptrId = none) :
    let facts : PtrDeclFacts :=
      { automatic := true, volatile := true, addressTaken := false
        reassigned := false, pointeeType := ty }
    recordLocalPtrAlias ptrId facts (.addrOfVar targetId true ty) aliases ptrId = none := by
  simp [recordLocalPtrAlias, stripInitParens, localPointerAliasAdmitted, h]

/-- A non-automatic pointer (`static`/`extern`) is refused at declaration. -/
theorem non_automatic_pointer_refused (ptrId targetId ty : Nat) (aliases : AliasMap)
    (h : aliases ptrId = none) :
    let facts : PtrDeclFacts :=
      { automatic := false, volatile := false, addressTaken := false
        reassigned := false, pointeeType := ty }
    recordLocalPtrAlias ptrId facts (.addrOfVar targetId true ty) aliases ptrId = none := by
  simp [recordLocalPtrAlias, stripInitParens, localPointerAliasAdmitted, h]

/-- A mismatched or narrowing pointee type (`pointeeType ≠ targetType`) is refused. -/
theorem pointee_type_mismatch_refused (ptrId targetId ptrTy targetTy : Nat)
    (hne : ptrTy ≠ targetTy) (aliases : AliasMap) (h : aliases ptrId = none) :
    let facts : PtrDeclFacts :=
      { automatic := true, volatile := false, addressTaken := false
        reassigned := false, pointeeType := ptrTy }
    recordLocalPtrAlias ptrId facts (.addrOfVar targetId true targetTy) aliases ptrId = none := by
  simp [recordLocalPtrAlias, stripInitParens, localPointerAliasAdmitted, hne, h]

/-- Any cast in the initializer (`(unsigned char *)&x`, `(int *)&x`) is refused. -/
theorem cast_init_refused (ptrId : Nat) (facts : PtrDeclFacts) (inner : InitExpr)
    (aliases : AliasMap) :
    recordLocalPtrAlias ptrId facts (.cast inner) aliases = aliases := by
  simp [recordLocalPtrAlias, stripInitParens]

/-- Chained pointer alias (`int *q = p;`) is refused. -/
theorem chained_alias_refused (ptrId otherPtr : Nat) (facts : PtrDeclFacts)
    (aliases : AliasMap) :
    recordLocalPtrAlias ptrId facts (.varRef otherPtr) aliases = aliases := by
  simp [recordLocalPtrAlias, stripInitParens]

/-- Pointer arithmetic `*(p + k) = e` is refused, even for `k = 0`. -/
theorem ptr_arith_store_refused (ptrId : Nat) (k : Int) (aliases : AliasMap)
    (targetIsAuto : Nat → Bool) :
    aliasStoreTarget (.derefPtrAdd ptrId k) aliases targetIsAuto = none := by
  simp [aliasStoreTarget, stripLhsParens]

/-- Cast at dereference `*(U *)p = e` is refused. -/
theorem cast_at_deref_refused (ptrId : Nat) (aliases : AliasMap)
    (targetIsAuto : Nat → Bool) :
    aliasStoreTarget (.derefCast ptrId) aliases targetIsAuto = none := by
  simp [aliasStoreTarget, stripLhsParens]

/-- Double dereference `**pp = e` is refused. -/
theorem double_deref_store_refused (ptrId : Nat) (aliases : AliasMap)
    (targetIsAuto : Nat → Bool) :
    aliasStoreTarget (.doubleDeref ptrId) aliases targetIsAuto = none := by
  simp [aliasStoreTarget, stripLhsParens]

/-- Subscript `p[0] = e` is refused. -/
theorem subscript_store_refused (ptrId : Nat) (idx : Int) (aliases : AliasMap)
    (targetIsAuto : Nat → Bool) :
    aliasStoreTarget (.subscript ptrId idx) aliases targetIsAuto = none := by
  simp [aliasStoreTarget, stripLhsParens]

/-- Compound assignment `*p += e` never discharges `x`, because it reads before write. -/
theorem compound_assign_preserves_missing (lhs : StoreLhs) (aliases : AliasMap)
    (targetIsAuto : Nat → Bool) (missing : Nat → Bool) (v : Nat) :
    missingAfterAliasStore false lhs aliases targetIsAuto missing v = missing v := by
  simp [missingAfterAliasStore]

/-- If `*p = e` executes on only one live branch while the other live branch
leaves `x` missing, joining the branches keeps `x` missing. -/
theorem single_branch_alias_store_keeps_missing (ptrId targetId ty : Nat)
    (missing : Nat → Bool) (hm : missing targetId = true) :
    let facts : PtrDeclFacts :=
      { automatic := true, volatile := false, addressTaken := false
        reassigned := false, pointeeType := ty }
    let aliases := recordLocalPtrAlias ptrId facts (.addrOfVar targetId true ty) emptyAliases
    let thenEdge : Incoming :=
      { live := true
        missing := missingAfterAliasStore true (.derefPtr ptrId ty) aliases
          (fun _ => true) missing targetId }
    let elseEdge : Incoming := { live := true, missing := missing targetId }
    joinMissing thenEdge elseEdge = true := by
  simp [joinMissing, missingAfterAliasStore, aliasStoreTarget, stripLhsParens,
    recordLocalPtrAlias, stripInitParens, localPointerAliasAdmitted,
    localPointerAliasStoreDischarges, hm]

/-- An alias binding present on only one branch does not survive `joinAliases`. -/
theorem single_branch_alias_binding_dropped_on_join (ptrId targetId ty : Nat) :
    let facts : PtrDeclFacts :=
      { automatic := true, volatile := false, addressTaken := false
        reassigned := false, pointeeType := ty }
    let branchAliases :=
      recordLocalPtrAlias ptrId facts (.addrOfVar targetId true ty) emptyAliases
    joinAliases branchAliases emptyAliases ptrId = none := by
  simp [joinAliases, recordLocalPtrAlias, stripInitParens, localPointerAliasAdmitted,
    emptyAliases]

end QCore.UninitLocalPointerAlias
