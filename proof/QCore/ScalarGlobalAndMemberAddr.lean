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

/-! Soundness model for two Cycle 3–4 C-gateway admissions:
1. **File-scope scalar declarations** (`TypedAccessModel::file_scope_scalars`,
   `neutral_position.rs`, `legacy_classify.rs`): an unshadowed file-scope
   variable whose every declaration in the unit resolves to `Scalar` (with
   `false` absorbing on any non-scalar or conflicting declaration) carries no
   pointer or descriptor custody; reading or assigning a non-descriptor scalar
   to it is a custody no-op.
2. **Null-guarded formal member address return** (`legacy_return_routes.rs`):
   `return (p != NULL) ? &p->field : NULL;` where `p` is a never-bound formal
   pointer to a complete struct with addressable member `field` neither
   dereferences `NULL` nor transfers, acquires, or leaks custody. -/
namespace QCore.ScalarGlobalAndMemberAddr

/-- Classification of a file-scope variable declaration in one translation unit. -/
inductive FileScopeDecl where
  | scalar
  | nonScalar
  deriving DecidableEq, Repr

/-- Absorbing fold over all file-scope declarations of a name (`false` absorbs). -/
def allFileScopeScalar : List FileScopeDecl → Bool
  | [] => false
  | [d] => d == .scalar
  | d :: ds => (d == .scalar) && allFileScopeScalar ds

/-- Abstract custody state: count of live heap/descriptor obligations. -/
structure CustodyState where
  liveObligations : Nat
  faulted : Bool
  deriving DecidableEq, Repr

/-- Whether a name is admitted as a custody-free scalar in the current function:
it must not be shadowed by a local/formal non-scalar declaration, must not be a
tracked descriptor, and must have at least one file-scope declaration with all
declarations scalar. -/
def admittedFileScopeScalar (localShadowed : Bool) (isDescriptor : Bool)
    (decls : List FileScopeDecl) : Bool :=
  !localShadowed && !isDescriptor && allFileScopeScalar decls

/-- Transfer of assigning a non-descriptor scalar to an admitted file-scope scalar. -/
def scalarGlobalCopy (s : CustodyState) (srcScalar dstAdmitted : Bool) : Option CustodyState :=
  if srcScalar && dstAdmitted then some s else none

/-- Any non-scalar declaration retires the file-scope scalar fact (`false` absorbs). -/
theorem nonScalar_retires_fact (decls : List FileScopeDecl)
    (h : FileScopeDecl.nonScalar ∈ decls) :
    allFileScopeScalar decls = false := by
  induction decls with
  | nil => cases h
  | cons d ds ih =>
    cases ds with
    | nil =>
      simp only [List.mem_singleton] at h
      subst h
      rfl
    | cons d2 ds2 =>
      rcases List.mem_cons.mp h with rfl | hmem
      · rfl
      · simp [allFileScopeScalar, ih hmem]

/-- A shadowed local name is never admitted as a file-scope scalar. -/
theorem shadowed_refused (isDesc : Bool) (decls : List FileScopeDecl) :
    admittedFileScopeScalar true isDesc decls = false := by
  rfl

/-- A tracked descriptor name is never admitted as a file-scope scalar. -/
theorem descriptor_refused (shadowed : Bool) (decls : List FileScopeDecl) :
    admittedFileScopeScalar shadowed true decls = false := by
  cases shadowed <;> rfl

/-- An admitted scalar-to-file-scope-scalar copy preserves all live obligations
and introduces no fault. -/
theorem scalar_global_copy_preserves_custody (s : CustodyState)
    (srcScalar dstAdmitted : Bool) (s' : CustodyState)
    (h : scalarGlobalCopy s srcScalar dstAdmitted = some s') :
    s' = s := by
  unfold scalarGlobalCopy at h
  split at h
  · exact (Option.some.inj h).symm
  · cases h

/-- Evaluation of `(p != NULL) ? &p->field : NULL` on a never-bound formal `p`. -/
inductive GuardedAddrResult where
  | nullPtr
  | borrowedInterior
  deriving DecidableEq, Repr

/-- Semantics of `(p != NULL) ? &p->field : NULL`: null input yields `nullPtr`
without dereferencing; non-null input yields a borrowed interior pointer. -/
def evalNullGuardedMemberAddr (isNonNull : Bool) : GuardedAddrResult :=
  if isNonNull then .borrowedInterior else .nullPtr

/-- Return transfer for `(p != NULL) ? &p->field : NULL` when `p` is a
never-bound formal with an addressable struct field: custody is unchanged on
both branches (neither acquires, releases, nor escapes an obligation). -/
def nullGuardedMemberAddrReturn (s : CustodyState)
    (isFormal neverBound addressableField isNonNull : Bool) :
    Option (CustodyState × GuardedAddrResult) :=
  if isFormal && neverBound && addressableField then
    some (s, evalNullGuardedMemberAddr isNonNull)
  else
    none

/-- On both null and non-null branches, the admitted return preserves custody
and never faults. -/
theorem null_guarded_member_addr_preserves_custody (s : CustodyState)
    (isFormal neverBound addressableField isNonNull : Bool)
    (s' : CustodyState) (res : GuardedAddrResult)
    (h : nullGuardedMemberAddrReturn s isFormal neverBound addressableField isNonNull =
      some (s', res)) :
    s' = s := by
  unfold nullGuardedMemberAddrReturn at h
  split at h
  · have hpair := Option.some.inj h
    exact (Prod.mk.inj hpair).1.symm
  · cases h

/-- On a null input, the guarded ternary returns `nullPtr` without dereferencing. -/
theorem null_guarded_member_addr_null_safe :
    evalNullGuardedMemberAddr false = .nullPtr := by
  rfl

/-- If the base is not a never-bound formal, the rule refuses (fail-closed). -/
theorem bound_base_refused (s : CustodyState) (isFormal addressableField isNonNull : Bool) :
    nullGuardedMemberAddrReturn s isFormal false addressableField isNonNull = none := by
  cases isFormal <;> rfl

/-- Transfer for a borrowed pointer offset argument (`base + *scalar_ptr` or
`base + scalar`) at a `Borrowed` parameter position when `base` is never-bound
and the offset is a non-descriptor scalar or dereference of a never-bound
scalar pointer. -/
def borrowedPointerOffsetArg (s : CustodyState)
    (isBorrowedMode baseNeverBound offsetScalar : Bool) : Option CustodyState :=
  if isBorrowedMode && baseNeverBound && offsetScalar then some s else none

/-- An admitted borrowed pointer offset preserves all live obligations. -/
theorem borrowed_pointer_offset_preserves_custody (s : CustodyState)
    (isBorrowedMode baseNeverBound offsetScalar : Bool) (s' : CustodyState)
    (h : borrowedPointerOffsetArg s isBorrowedMode baseNeverBound offsetScalar = some s') :
    s' = s := by
  unfold borrowedPointerOffsetArg at h
  split at h
  · exact (Option.some.inj h).symm
  · cases h

/-- A bound base or non-borrowed parameter mode is always refused (fail-closed). -/
theorem bound_base_offset_refused (s : CustodyState) (b o : Bool) :
    borrowedPointerOffsetArg s b false o = none ∧
    borrowedPointerOffsetArg s false b o = none := by
  cases b <;> cases o <;> exact ⟨rfl, rfl⟩

end QCore.ScalarGlobalAndMemberAddr
