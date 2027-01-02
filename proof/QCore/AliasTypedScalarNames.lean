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

/-!
# Typed scalar names vs. tracked pointer identities
(card `W47-ALIAS-TYPED-SCALAR-NAMES`)

Formalizes the fail-closed conformance boundary for `W47-ALIAS-TYPED-SCALAR-NAMES`:
scalar-typed names (`int`, `size_t`, `enum`, scalar `typedef`) are never confused
with tracked pointer identities or admitted as pointer roots in dereference or
custody positions, while passing typed scalar locals and formals to borrowed
scalar contracts alongside live tracked pointers preserves the custody frame and
certifies `Safe`.

Corresponds to:
* `crates/qcore-c-gateway/src/typed_field_access.rs` (`DeclaredType`,
  `FunctionTypes::declared_is_scalar`, `FunctionTypes::pointer_kind`,
  `FunctionTypes::pointed_records`)
* `crates/qcore-c-gateway/src/may_alias.rs` (peer relation restricted to
  `pointed_records`, disjoint from `DeclaredType::Scalar`)
* `crates/qcore-c-gateway/src/legacy_token_shapes.rs` (`contract_argument_place`,
  `canonical_place`, `cast_place`)
* `crates/qcore-c-gateway/src/legacy_transfer.rs` (`resource_action` refusing
  unbound or scalar-typed custody actuals with `UnknownAlias`, while borrowed
  scalar actuals leave tracked pointer custody intact)

Key invariants proved:
1. **Type-class disjointness:** every `DeclaredType.scalar _` satisfies
   `declaredIsScalar = true`, `isPointerRoot = false`, and
   `inPointedRecords = none`, so a scalar-typed name can never enter the
   pointer-root or may-alias peer relation. Unreadable/undeclared names also
   fail closed (`declaredIsScalarOpt none = false`).
2. **Fail-closed negative controls:**
   * Casting a scalar `size_t x` to `void *` and passing it to a pointer
     releasing contract (`q_free((void *)(__SIZE_TYPE__)x)`) stays `Unknown`
     (never `Safe`).
   * Dereferencing a scalar cast (`*(int *)(__SIZE_TYPE__)x` or
     `((struct S *)(__SIZE_TYPE__)x)->a`) stays `Unknown` (never `Safe`).
   * Passing a scalar-typed variable directly to a pointer-releasing contract
     or dereference root stays `Unknown` (never `Safe`), even if a live
     pointer exists in the same function.
3. **Positive controls and frame preservation:** passing typed scalar locals
   and formals (`int`, `__SIZE_TYPE__`, `enum`, scalar `typedef`) to borrowed
   scalar contracts (`r_sink_int(n)`, etc.) preserves the tracked pointer
   custody frame and certifies `Safe` alongside `q_alloc()` / `q_free()`.
-/

namespace QCore.AliasTypedScalarNames

/-! ## 1. Declared type classification (`typed_field_access.rs`) -/

/-- Subkinds of non-pointer scalar declarations recognized by
    `TypeModel::classify_specifiers` as `DeclaredType::Scalar`. -/
inductive ScalarSubkind where
  /-- Standard arithmetic scalar (`int`, `unsigned int`, `char`, etc.). -/
  | intType
  /-- Target-width size type (`__SIZE_TYPE__` / `size_t`). -/
  | sizeType
  /-- Enumeration type (`enum E` / untagged `enum`). -/
  | enumType
  /-- Non-pointer typedef resolving to a scalar (e.g. `typedef unsigned int my_flag_t`). -/
  | scalarTypedef
  deriving DecidableEq, Repr

/-- Mirror of `DeclaredType` and pointer-class projections in
    `crates/qcore-c-gateway/src/typed_field_access.rs`. -/
inductive DeclaredType where
  | scalar (sub : ScalarSubkind)
  | recordPointer (tag : Nat)
  | scalarPointer
  | voidPointer
  | record (tag : Nat)
  | array
  | opaque
  deriving DecidableEq, Repr

/-- Mirror of `FunctionTypes::declared_is_scalar`. -/
def declaredIsScalar : DeclaredType → Bool
  | .scalar _ => true
  | _ => false

/-- Mirror of `FunctionTypes::declared_is_scalar` when the function's
    declarations may be unreadable (`variables = None`) or the name undeclared. -/
def declaredIsScalarOpt : Option DeclaredType → Bool
  | some t => declaredIsScalar t
  | none => false

/-- Mirror of `FunctionTypes::pointer_kind(name).is_some()`. -/
def isPointerRoot : DeclaredType → Bool
  | .recordPointer _ => true
  | .scalarPointer => true
  | _ => false

/-- Mirror of `FunctionTypes::pointed_records`: only record pointers carry a
    record tag for `may_alias` peer tracking. -/
def inPointedRecords : DeclaredType → Option Nat
  | .recordPointer tag => some tag
  | _ => none

/-- Two declared names can be `may_alias` record-pointer peers only when both
    resolve to the same record pointer class. -/
def mayAliasRecordPeer (t1 t2 : DeclaredType) : Bool :=
  match inPointedRecords t1, inPointedRecords t2 with
  | some a, some b => a == b
  | _, _ => false

theorem scalar_is_declared_scalar (sub : ScalarSubkind) :
    declaredIsScalar (.scalar sub) = true := rfl

theorem scalar_never_pointer_root (sub : ScalarSubkind) :
    isPointerRoot (.scalar sub) = false := rfl

theorem scalar_never_in_pointed_records (sub : ScalarSubkind) :
    inPointedRecords (.scalar sub) = none := rfl

theorem declared_is_scalar_disjoint_from_pointer_root (t : DeclaredType)
    (h : declaredIsScalar t = true) :
    isPointerRoot t = false := by
  cases t <;> simp [declaredIsScalar, isPointerRoot] at h ⊢

theorem scalar_never_may_alias_peer_left (sub : ScalarSubkind) (other : DeclaredType) :
    mayAliasRecordPeer (.scalar sub) other = false := rfl

theorem scalar_never_may_alias_peer_right (other : DeclaredType) (sub : ScalarSubkind) :
    mayAliasRecordPeer other (.scalar sub) = false := by
  cases other <;> rfl

theorem unreadable_or_undeclared_never_scalar :
    declaredIsScalarOpt none = false := rfl

/-! ## 2. Custody verdicts, actual shapes, and use positions -/

/-- Three-valued custody verdict (`Safe < Unknown < Unsafe`). -/
inductive Verdict where
  | safe
  | unknown
  | unsafe_
  deriving DecidableEq, Repr

/-- Monotone join (`Safe < Unknown < Unsafe`). -/
def joinVerdict : Verdict → Verdict → Verdict
  | .unsafe_, _ => .unsafe_
  | _, .unsafe_ => .unsafe_
  | .unknown, _ => .unknown
  | _, .unknown => .unknown
  | .safe, .safe => .safe

theorem joinVerdict_unknown_left (v : Verdict) :
    joinVerdict .unknown v ≠ .safe := by
  cases v <;> decide

theorem joinVerdict_unknown_right (v : Verdict) :
    joinVerdict v .unknown ≠ .safe := by
  cases v <;> decide

theorem joinVerdict_safe_safe :
    joinVerdict .safe .safe = .safe := rfl

/-- Shape of an operand or call actual at a checked position. -/
inductive ActualExpr where
  /-- Plain identifier `x` with optional declared type and whether it holds a
      live tracked pointer identity in the current custody state. -/
  | plainName (decl : Option DeclaredType) (trackedLive : Bool)
  /-- Scalar cast to pointer type, e.g. `(void *)(__SIZE_TYPE__)x` or `(void *)x`. -/
  | scalarCastToPointer (sub : ScalarSubkind)
  /-- Dereference of a scalar cast, e.g. `*(int *)(__SIZE_TYPE__)x` or
      `((struct S *)(__SIZE_TYPE__)x)->a`. -/
  | scalarCastDeref (sub : ScalarSubkind)
  deriving DecidableEq, Repr

/-- Checked position where an operand or call actual is used. -/
inductive UsePosition where
  /-- Pointer-releasing custody parameter (`q_free`, `resource_released(p, nonnull)`). -/
  | pointerCustodyRelease
  /-- Pointer dereference root (`*p`, `p->a`). -/
  | pointerDereference
  /-- Borrowed scalar contract parameter (`r_sink_int(n)`, `r_sink_size(sz)`, `r_sink_flag(f)`). -/
  | borrowedScalarParam
  /-- Borrowed pointer contract parameter. -/
  | borrowedPointerParam
  deriving DecidableEq, Repr

/-- Whether a declared type is a valid tracked pointer type for custody release. -/
def isCustodyPointerType : DeclaredType → Bool
  | .recordPointer _ => true
  | .scalarPointer => true
  | .voidPointer => true
  | _ => false

/-- Fail-closed evaluation of one use position on one actual expression,
    mirroring `contract_argument_place`, `typed_field_access`, and
    `legacy_transfer::resource_action`. -/
def evalUse (pos : UsePosition) (expr : ActualExpr) : Verdict :=
  match pos, expr with
  | .pointerCustodyRelease, .plainName (some t) true =>
    if isCustodyPointerType t then .safe else .unknown
  | .pointerCustodyRelease, _ => .unknown
  | .pointerDereference, .plainName (some t) true =>
    if isPointerRoot t then .safe else .unknown
  | .pointerDereference, _ => .unknown
  | .borrowedScalarParam, .plainName (some t) _ =>
    if declaredIsScalar t then .safe else .unknown
  | .borrowedScalarParam, _ => .unknown
  | .borrowedPointerParam, .plainName (some t) true =>
    if isCustodyPointerType t then .safe else .unknown
  | .borrowedPointerParam, _ => .unknown

/-! ## 3. Fail-closed negative control theorems -/

theorem scalar_cast_to_release_is_unknown (sub : ScalarSubkind) :
    evalUse .pointerCustodyRelease (.scalarCastToPointer sub) = .unknown := rfl

theorem scalar_cast_to_release_never_safe (sub : ScalarSubkind) :
    evalUse .pointerCustodyRelease (.scalarCastToPointer sub) ≠ .safe := by
  intro h; cases h

theorem scalar_cast_deref_is_unknown (sub : ScalarSubkind) :
    evalUse .pointerDereference (.scalarCastDeref sub) = .unknown := rfl

theorem scalar_cast_deref_never_safe (sub : ScalarSubkind) :
    evalUse .pointerDereference (.scalarCastDeref sub) ≠ .safe := by
  intro h; cases h

theorem scalar_cast_to_deref_is_unknown (sub : ScalarSubkind) :
    evalUse .pointerDereference (.scalarCastToPointer sub) = .unknown := rfl

theorem scalar_var_to_pointer_release_is_unknown (sub : ScalarSubkind) (live : Bool) :
    evalUse .pointerCustodyRelease (.plainName (some (.scalar sub)) live) = .unknown := by
  cases live <;> rfl

theorem scalar_var_to_pointer_release_never_safe (sub : ScalarSubkind) (live : Bool) :
    evalUse .pointerCustodyRelease (.plainName (some (.scalar sub)) live) ≠ .safe := by
  cases live <;> intro h <;> cases h

theorem scalar_var_to_pointer_deref_is_unknown (sub : ScalarSubkind) (live : Bool) :
    evalUse .pointerDereference (.plainName (some (.scalar sub)) live) = .unknown := by
  cases live <;> rfl

theorem undeclared_or_opaque_to_release_is_unknown (live : Bool) :
    evalUse .pointerCustodyRelease (.plainName none live) = .unknown ∧
    evalUse .pointerCustodyRelease (.plainName (some .opaque) live) = .unknown := by
  cases live <;> exact ⟨rfl, rfl⟩

/-! ## 4. Frame preservation and positive control theorems -/

/-- Minimal tracked-pointer custody frame for a function holding one live
    pointer acquired via `q_alloc()` and released via `q_free()`. -/
structure CustodyFrame where
  /-- Whether the tracked allocation is still live (unreleased). -/
  allocLive : Bool
  /-- Accumulated verdict across statements in the function. -/
  verdict : Verdict
  deriving DecidableEq, Repr

/-- Executing a borrowed scalar contract call (`r_sink_int(n)`, etc.) on a
    typed scalar local or formal preserves `allocLive` and joins the use verdict. -/
def stepBorrowedScalar (frame : CustodyFrame) (expr : ActualExpr) : CustodyFrame :=
  { allocLive := frame.allocLive
    verdict := joinVerdict frame.verdict (evalUse .borrowedScalarParam expr) }

/-- Releasing the tracked pointer via `q_free(p)` discharges `allocLive` when
    the pointer is live and typed as a custody pointer. -/
def stepReleaseTracked (frame : CustodyFrame) (t : DeclaredType) : CustodyFrame :=
  if frame.allocLive && isCustodyPointerType t then
    { allocLive := false, verdict := frame.verdict }
  else
    { allocLive := frame.allocLive, verdict := joinVerdict frame.verdict .unknown }

/-- Final function verdict: `Safe` only if no live allocation leaked and the
    accumulated verdict is `Safe`. -/
def finalizeFrame (frame : CustodyFrame) : Verdict :=
  if frame.allocLive then joinVerdict frame.verdict .unsafe_ else frame.verdict

theorem typed_scalar_to_borrowed_scalar_param_is_safe (sub : ScalarSubkind) (live : Bool) :
    evalUse .borrowedScalarParam (.plainName (some (.scalar sub)) live) = .safe := rfl

theorem borrowed_scalar_preserves_alloc_live (frame : CustodyFrame) (sub : ScalarSubkind) :
    (stepBorrowedScalar frame (.plainName (some (.scalar sub)) false)).allocLive =
      frame.allocLive := rfl

theorem borrowed_scalar_preserves_safe_verdict (frame : CustodyFrame) (sub : ScalarSubkind)
    (h : frame.verdict = .safe) :
    (stepBorrowedScalar frame (.plainName (some (.scalar sub)) false)).verdict = .safe := by
  simp [stepBorrowedScalar, evalUse, declaredIsScalar, h, joinVerdict]

theorem positive_alloc_borrowed_scalars_free_certifies_safe
    (s1 s2 s3 : ScalarSubkind) :
    let f0 : CustodyFrame := { allocLive := true, verdict := .safe }
    let f1 := stepBorrowedScalar f0 (.plainName (some (.scalar s1)) false)
    let f2 := stepBorrowedScalar f1 (.plainName (some (.scalar s2)) false)
    let f3 := stepBorrowedScalar f2 (.plainName (some (.scalar s3)) false)
    let f4 := stepReleaseTracked f3 .voidPointer
    finalizeFrame f4 = .safe := by
  rfl

theorem negative_scalar_cast_alongside_alloc_free_never_safe
    (sub : ScalarSubkind) :
    let f0 : CustodyFrame := { allocLive := true, verdict := .safe }
    let fBad : CustodyFrame :=
      { allocLive := f0.allocLive
        verdict := joinVerdict f0.verdict
          (evalUse .pointerCustodyRelease (.scalarCastToPointer sub)) }
    let fEnd := stepReleaseTracked fBad .voidPointer
    finalizeFrame fEnd ≠ .safe := by
  dsimp only
  intro h
  cases h

/-! ## 5. Concrete conformance witnesses -/

/-- Concrete witness covering all four scalar subkinds (`int`, `size_t`, `enum`,
    scalar `typedef`) in positive borrowed-scalar position and negative custody /
    dereference positions. -/
theorem concrete_scalar_boundary_witness :
    evalUse .pointerCustodyRelease (.scalarCastToPointer .sizeType) = .unknown ∧
    evalUse .pointerDereference (.scalarCastDeref .sizeType) = .unknown ∧
    evalUse .pointerCustodyRelease (.plainName (some (.scalar .intType)) false) = .unknown ∧
    evalUse .borrowedScalarParam (.plainName (some (.scalar .intType)) false) = .safe ∧
    evalUse .borrowedScalarParam (.plainName (some (.scalar .sizeType)) false) = .safe ∧
    evalUse .borrowedScalarParam (.plainName (some (.scalar .enumType)) false) = .safe ∧
    evalUse .borrowedScalarParam (.plainName (some (.scalar .scalarTypedef)) false) = .safe := by
  decide

end QCore.AliasTypedScalarNames
