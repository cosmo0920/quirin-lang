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

import QCore.CtypeTableRead
import QCore.CallInSubscriptIndex

/-!
# Call-rooted places fail-closed boundary (card CG05-CALL-ROOTED-PLACES)

Formalizes the fail-closed conformance boundary for C places whose base or
subscript index holds a function call (`f(r)->m = 1;`, `int x = f(r)->m;`,
`*get_errno() = 0;`, `a[get_idx()] = 1;`), matching:

* `crates/qcore-c-gateway/src/typed_access_path.rs` (`Reader::statement`,
  `Reader::store`, `Reader::expression`, `Reader::path`),
* `crates/qcore-c-gateway/src/legacy_sub_object_store.rs` (`parse_root`,
  `read_destination`), and
* `crates/qcore-c-gateway/src/ctype_table_read.rs` (`eligible`,
  `table_read_index`).

## Boundary

1. **General typed access paths (`Reader::path`) and sub-object stores
   (`read_destination`)**: every admitted place terminates at a declared
   variable or formal parameter (`DeclRefExpr` to `VarDecl` / `ParmVarDecl`),
   never at a `CallExpr`, and every subscript index must be free of unlowered
   calls. Any call-rooted place (`f(r)->m`, `*get_errno()`) or call-indexed
   subscript (`a[get_idx()]`) is refused fail-closed (`Unknown`, never `Safe`).
2. **Explicit read-only `<ctype.h>` exception (`ctype_table_read.rs`)**:
   only `(*__ctype_*_loc())[expr]` in read-only scalar position
   (`Position.scalarRead`) with an eligible external zero-arg `const` table
   accessor and a call-free index is admitted. Any store, address-of, pointer
   read, or call inside the index refuses fail-closed (`Unknown`).
3. **Storing the call result in a local variable first** (`struct S *s =
   get_rec(r); s->a = 1;`) lowers the call separately through its contract and
   leaves `s->a` as a variable-rooted place (`varRoot s`), which is admitted.

Faithful Clang AST extraction and Rust-to-Lean correspondence remain trust
boundary 28 premises.
-/

namespace QCore.CallRootedPlaces

/-- Abstract representation of a C place expression walked by `Reader::path`
and `legacy_sub_object_store::read_destination`. -/
inductive PlaceExpr where
  /-- A declared `VarDecl` or `ParmVarDecl` root (`s`, `a`, `r`). -/
  | varRoot (v : Nat)
  /-- A function call root (`get_rec(r)`, `get_errno()`, `__ctype_b_loc()`). -/
  | callRoot (callee : Nat)
  /-- Member selection (`base->field` when `isArrow = true`, `base.field` otherwise). -/
  | member (base : PlaceExpr) (isArrow : Bool) (field : Nat)
  /-- Pointer dereference (`*base`). -/
  | deref (base : PlaceExpr)
  /-- Array subscript (`base[idx]`), recording whether `idx` contains an
  unlowered `CallExpr`. -/
  | subscript (base : PlaceExpr) (indexHasCall : Bool)
  deriving DecidableEq, Repr

/-- How the place is accessed at the statement site. -/
inductive AccessKind where
  | read
  | write
  | addressOf
  deriving DecidableEq, Repr

/-- Whether an explicit sound read-only rule governs the site. -/
inductive ReadOnlyRule where
  /-- General typed access path (`Reader::path`) / sub-object store. -/
  | none
  /-- Explicit glibc `<ctype.h>` read-only table rule (`K7-CTYPE-TABLE-READS`). -/
  | ctypeTableRead
      (accessor : QCore.CtypeTableRead.AccessorKind)
      (external zeroArgProto zeroActuals constTablePtr scalarElem scalarIndex : Bool)
  deriving DecidableEq, Repr

/-- Whether the innermost root of `p` is a `CallExpr`. -/
def hasCallRoot : PlaceExpr → Bool
  | .varRoot _ => false
  | .callRoot _ => true
  | .member base _ _ => hasCallRoot base
  | .deref base => hasCallRoot base
  | .subscript base _ => hasCallRoot base

/-- Whether any subscript index along `p` holds an unlowered `CallExpr`. -/
def hasCallInIndex : PlaceExpr → Bool
  | .varRoot _ => false
  | .callRoot _ => false
  | .member base _ _ => hasCallInIndex base
  | .deref base => hasCallInIndex base
  | .subscript base indexHasCall => indexHasCall || hasCallInIndex base

/-- Whether `p` contains a call either as its root or inside a subscript index. -/
def hasCall (p : PlaceExpr) : Bool :=
  hasCallRoot p || hasCallInIndex p

/-- Decision of the call-rooted-place boundary check. -/
inductive Decision where
  | admit
  | refuseCallRoot
  | refuseCallIndex
  | refuseWriteOnCallPlace
  | refuseAddressOfCallPlace
  | refuseIneligibleReadOnlyRule
  deriving DecidableEq, Repr

/-- Abstract verdict (`Safe` only when admitted; every refusal is fail-closed
`Unknown`). -/
inductive Verdict where
  | safe
  | unknown
  deriving DecidableEq, Repr

def verdictOf : Decision → Verdict
  | .admit => .safe
  | .refuseCallRoot => .unknown
  | .refuseCallIndex => .unknown
  | .refuseWriteOnCallPlace => .unknown
  | .refuseAddressOfCallPlace => .unknown
  | .refuseIneligibleReadOnlyRule => .unknown

/-- Whether `p` has the exact `(*callee())[idx]` shape of a glibc `<ctype.h>`
table subscript with a call-free index. -/
def isCtypeSubscriptShape : PlaceExpr → Bool
  | .subscript (.deref (.callRoot _)) false => true
  | _ => false

/-- Check a place `p` under access mode `acc` and read-only rule `rule`. -/
def checkPlace (p : PlaceExpr) (acc : AccessKind) (rule : ReadOnlyRule) : Decision :=
  if hasCallInIndex p then
    .refuseCallIndex
  else if hasCallRoot p then
    match acc, rule with
    | .write, _ => .refuseWriteOnCallPlace
    | .addressOf, _ => .refuseAddressOfCallPlace
    | .read, .none => .refuseCallRoot
    | .read, .ctypeTableRead k ext proto args cptr se si =>
      if isCtypeSubscriptShape p &&
          QCore.CtypeTableRead.eligible k ext proto args cptr .scalarRead se si then
        .admit
      else
        .refuseIneligibleReadOnlyRule
  else
    .admit

/-- Under the general path reader (`ReadOnlyRule.none`), any call-rooted place
is refused fail-closed (`Unknown`) regardless of access mode. -/
theorem call_root_general_refused (p : PlaceExpr) (acc : AccessKind)
    (hroot : hasCallRoot p = true) :
    verdictOf (checkPlace p acc .none) = .unknown := by
  unfold checkPlace
  cases hidx : hasCallInIndex p <;> cases acc <;> simp [hroot, verdictOf]

/-- Any place with a call inside a subscript index is refused fail-closed
(`Unknown`) under every access mode and every read-only rule. -/
theorem call_index_always_refused (p : PlaceExpr) (acc : AccessKind) (rule : ReadOnlyRule)
    (hidx : hasCallInIndex p = true) :
    checkPlace p acc rule = .refuseCallIndex ∧
    verdictOf (checkPlace p acc rule) = .unknown := by
  simp [checkPlace, hidx, verdictOf]

/-- Writing to any call-rooted place is refused fail-closed (`Unknown`) under
every rule, including `<ctype.h>`. -/
theorem write_to_call_rooted_place_always_refused (p : PlaceExpr) (rule : ReadOnlyRule)
    (hroot : hasCallRoot p = true) :
    verdictOf (checkPlace p .write rule) = .unknown := by
  unfold checkPlace
  cases hidx : hasCallInIndex p <;> simp [hroot, verdictOf]

/-- Taking the address of any call-rooted place is refused fail-closed
(`Unknown`) under every rule, including `<ctype.h>`. -/
theorem address_of_call_rooted_place_always_refused (p : PlaceExpr) (rule : ReadOnlyRule)
    (hroot : hasCallRoot p = true) :
    verdictOf (checkPlace p .addressOf rule) = .unknown := by
  unfold checkPlace
  cases hidx : hasCallInIndex p <;> simp [hroot, verdictOf]

/-- Negative control: member write through a call result (`get_rec(r)->a = 1;`)
is refused fail-closed (`Unknown`) under every rule. -/
theorem member_write_through_call_refused (callee field : Nat) (rule : ReadOnlyRule) :
    verdictOf (checkPlace (.member (.callRoot callee) true field) .write rule) = .unknown := by
  simp [checkPlace, hasCallInIndex, hasCallRoot, verdictOf]

/-- Negative control: member read through a call result (`int x = get_rec(r)->a;`)
is refused fail-closed (`Unknown`) under every rule (it is not a `<ctype.h>`
table subscript). -/
theorem member_read_through_call_refused (callee field : Nat) (rule : ReadOnlyRule) :
    verdictOf (checkPlace (.member (.callRoot callee) true field) .read rule) = .unknown := by
  cases rule with
  | none =>
    simp [checkPlace, hasCallInIndex, hasCallRoot, verdictOf]
  | ctypeTableRead k ext proto args cptr se si =>
    simp [checkPlace, hasCallInIndex, hasCallRoot, isCtypeSubscriptShape, verdictOf]

/-- Negative control: dereference write through a call result (`*get_errno() = 0;`)
is refused fail-closed (`Unknown`) under every rule. -/
theorem deref_write_through_call_refused (callee : Nat) (rule : ReadOnlyRule) :
    verdictOf (checkPlace (.deref (.callRoot callee)) .write rule) = .unknown := by
  simp [checkPlace, hasCallInIndex, hasCallRoot, verdictOf]

/-- Negative control: array subscript write with a call index (`a[get_idx()] = 1;`)
is refused fail-closed (`Unknown`) under every rule. -/
theorem subscript_write_with_call_index_refused (arr : Nat) (rule : ReadOnlyRule) :
    checkPlace (.subscript (.varRoot arr) true) .write rule = .refuseCallIndex ∧
    verdictOf (checkPlace (.subscript (.varRoot arr) true) .write rule) = .unknown := by
  simp [checkPlace, hasCallInIndex, verdictOf]

/-- Explicit read-only `<ctype.h>` table read (`(*__ctype_*_loc())[expr]`) is
admitted iff `QCore.CtypeTableRead.eligible` holds for `.scalarRead`. -/
theorem ctype_table_read_admitted_iff (callee : Nat)
    (k : QCore.CtypeTableRead.AccessorKind) (ext proto args cptr se si : Bool) :
    checkPlace (.subscript (.deref (.callRoot callee)) false) .read
        (.ctypeTableRead k ext proto args cptr se si) = .admit ↔
      QCore.CtypeTableRead.eligible k ext proto args cptr .scalarRead se si = true := by
  simp [checkPlace, hasCallInIndex, hasCallRoot, isCtypeSubscriptShape]

/-- Negative control: writing through a `<ctype.h>` table expression
(`(*__ctype_b_loc())[c] = 0;`) is always refused fail-closed (`Unknown`). -/
theorem ctype_table_store_refused (callee : Nat)
    (k : QCore.CtypeTableRead.AccessorKind) (ext proto args cptr se si : Bool) :
    verdictOf (checkPlace (.subscript (.deref (.callRoot callee)) false) .write
        (.ctypeTableRead k ext proto args cptr se si)) = .unknown := by
  simp [checkPlace, hasCallInIndex, hasCallRoot, verdictOf]

/-- Positive control: storing the contracted call result into a local variable
first (`struct S *s = get_rec(r); s->a = 1;`) produces a variable-rooted place
(`varRoot s`) with `hasCall = false`, which is admitted (`Safe`). -/
theorem local_variable_binding_admits_member_write (localVar field : Nat) :
    hasCall (.member (.varRoot localVar) true field) = false ∧
    checkPlace (.member (.varRoot localVar) true field) .write .none = .admit ∧
    verdictOf (checkPlace (.member (.varRoot localVar) true field) .write .none) = .safe := by
  simp [hasCall, hasCallRoot, hasCallInIndex, checkPlace, verdictOf]

/-- Alignment with `QCore.CtypeTableRead.store_is_refused`: the `<ctype.h>`
predicate itself refuses `.store` unconditionally. -/
theorem alignment_with_ctype_store_refused
    (k : QCore.CtypeTableRead.AccessorKind) (ext proto args cptr se si : Bool) :
    QCore.CtypeTableRead.eligible k ext proto args cptr .store se si = false :=
  QCore.CtypeTableRead.store_is_refused k ext proto args cptr se si

/-- Alignment with `QCore.CallInSubscriptIndex.non_scalar_return_is_refused`:
`K7-CALL-IN-SUBSCRIPT-INDEX` only applies to scalar `return` statements, never
to store statements like `a[get_idx()] = 1;`. -/
theorem alignment_with_call_in_subscript_non_scalar_return
    (sc st ra rn ab cn : Bool) :
    QCore.CallInSubscriptIndex.decide false sc st ra rn ab cn = .decline :=
  QCore.CallInSubscriptIndex.non_scalar_return_is_refused sc st ra rn ab cn

end QCore.CallRootedPlaces
