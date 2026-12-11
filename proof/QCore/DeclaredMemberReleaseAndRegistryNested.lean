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
# Declared Member-Release Body Admissibility and Nested Calls Inside Pure Registry Invocations

Models the two gateway extensions added for `src/flb_pack.c`:

1. **Declared member-release body admissibility** (`legacy_member_effect.rs`):
   When a function has a declared retaining contract whose unguarded
   `quant live #P: T.path |-> #released | #stale;` states on a `Borrowed`
   formal cover every kept-formal member release performed by its body
   (`Cleared` covered by `#released` or `#stale`; `Stale` covered only by
   `#stale`), the body keeps its admitted release places while clearing its
   derived `MemberEffect` (so callers continue to read the declared contract).
   If any released member is uncovered, or if a `Stale` release is only
   declared `#released`, the body fails closed.

2. **Nested pure data calls inside pure `RegistryInvoked` calls**
   (`legacy_nested_call.rs`):
   A retaining contract whose only non-empty clause is `RegistryInvoked`
   (not withdrawn, all parameters `Borrowed`, result `None`, no other
   retentions/removals/slots/member-paths/references/lifetimes) may expose
   its borrowed footprint to nested-call lowering, while the rewritten outer
   call still passes through full `instantiate_call` registry-holder checks.
-/

namespace QCore.DeclaredMemberReleaseAndRegistryNested

inductive BodyMemberFate where
  | cleared
  | stale
  deriving DecidableEq, Repr

inductive DeclaredPathFate where
  | released
  | moved
  | stale
  | kept
  deriving DecidableEq, Repr

inductive ParamMode where
  | borrowed
  | owned
  | released
  deriving DecidableEq, Repr

structure BodyRelease where
  position : Nat
  path : String
  fate : BodyMemberFate
  deriving DecidableEq, Repr

structure DeclaredMemberPath where
  position : Nat
  path : String
  fate : DeclaredPathFate
  unguarded : Bool
  deriving DecidableEq, Repr

def fateCovers (body : BodyMemberFate) (decl : DeclaredPathFate) : Bool :=
  match body, decl with
  | .cleared, .released => true
  | .cleared, .stale => true
  | .stale, .stale => true
  | _, _ => false

def oneReleaseCovered
    (paramMode : Nat → Option ParamMode)
    (declared : List DeclaredMemberPath)
    (rel : BodyRelease) : Bool :=
  (paramMode rel.position == some .borrowed) &&
    declared.any (fun st =>
      st.position == rel.position &&
      st.path == rel.path &&
      st.unguarded &&
      fateCovers rel.fate st.fate)

def declaredMemberPathsCover
    (paramMode : Nat → Option ParamMode)
    (declared : List DeclaredMemberPath)
    (bodyReleases : List BodyRelease) : Bool :=
  bodyReleases.all (oneReleaseCovered paramMode declared)

/-- A `Stale` body release (released without nulling) is never covered by
    `#released` (which promises the member reads cleared). -/
theorem stale_not_covered_by_released :
    fateCovers .stale .released = false := rfl

/-- If `declaredMemberPathsCover` returns `true`, every body release is
    backed by a `Borrowed` formal and an unguarded matching declared path
    state whose fate soundly covers the body's fate. -/
theorem cover_implies_every_release_backed
    (paramMode : Nat → Option ParamMode)
    (declared : List DeclaredMemberPath)
    (bodyReleases : List BodyRelease)
    (h : declaredMemberPathsCover paramMode declared bodyReleases = true)
    (rel : BodyRelease)
    (hmem : rel ∈ bodyReleases) :
    paramMode rel.position = some .borrowed ∧
      ∃ st ∈ declared,
        st.position = rel.position ∧
        st.path = rel.path ∧
        st.unguarded = true ∧
        fateCovers rel.fate st.fate = true := by
  have hall := List.all_eq_true.mp h rel hmem
  unfold oneReleaseCovered at hall
  simp only [Bool.and_eq_true, beq_iff_eq, List.any_eq_true] at hall
  rcases hall with ⟨hpm, st, hstMem, ⟨⟨⟨hpos, hpath⟩, hung⟩, hfate⟩⟩
  exact ⟨hpm, st, hstMem, hpos, hpath, hung, hfate⟩

/-- Missing any released path fails closed (`false`). -/
theorem uncovered_release_refused
    (paramMode : Nat → Option ParamMode)
    (declared : List DeclaredMemberPath)
    (bodyReleases : List BodyRelease)
    (rel : BodyRelease)
    (hmem : rel ∈ bodyReleases)
    (hno : ∀ st ∈ declared,
      st.position = rel.position → st.path = rel.path → st.unguarded = true →
      fateCovers rel.fate st.fate = false) :
    declaredMemberPathsCover paramMode declared bodyReleases = false := by
  cases h : declaredMemberPathsCover paramMode declared bodyReleases with
  | false => rfl
  | true =>
    exfalso
    rcases cover_implies_every_release_backed paramMode declared bodyReleases h rel hmem with
      ⟨_, st, hstMem, hpos, hpath, hung, hfate⟩
    have hfalse := hno st hstMem hpos hpath hung
    rw [hfalse] at hfate
    cases hfate

/-! ### Pure `RegistryInvoked` Retaining Contracts in Nested Calls -/

structure RetainingShape where
  hasRegistryInvoked : Bool
  allRegistryInvoked : Bool
  callbacksWithdrawn : Bool
  allParamsBorrowed : Bool
  resultIsNone : Bool
  hasOtherSideEffects : Bool
  deriving DecidableEq, Repr

def isPureCallbackRegistryInvocation (s : RetainingShape) : Bool :=
  s.hasRegistryInvoked &&
    s.allRegistryInvoked &&
    !s.callbacksWithdrawn &&
    s.allParamsBorrowed &&
    s.resultIsNone &&
    !s.hasOtherSideEffects

/-- A pure registry-invocation contract exposed to nested-call lowering has
    no other retaining/slot/member/reference/lifetime side effects and takes
    all parameters as `Borrowed` with `None` result. -/
theorem pure_registry_has_no_other_effects
    (s : RetainingShape)
    (h : isPureCallbackRegistryInvocation s = true) :
    s.allParamsBorrowed = true ∧
    s.resultIsNone = true ∧
    s.callbacksWithdrawn = false ∧
    s.hasOtherSideEffects = false := by
  unfold isPureCallbackRegistryInvocation at h
  simp only [Bool.and_eq_true, Bool.not_eq_true'] at h
  rcases h with ⟨⟨⟨⟨⟨_, _⟩, hnw⟩, hpb⟩, hrn⟩, hno⟩
  exact ⟨hpb, hrn, hnw, hno⟩

/-- Withdrawn callback contracts are always refused fail-closed. -/
theorem withdrawn_registry_refused
    (s : RetainingShape)
    (hw : s.callbacksWithdrawn = true) :
    isPureCallbackRegistryInvocation s = false := by
  unfold isPureCallbackRegistryInvocation
  simp [hw]

/-- Any non-registry side effect causes fail-closed refusal. -/
theorem other_side_effects_refused
    (s : RetainingShape)
    (he : s.hasOtherSideEffects = true) :
    isPureCallbackRegistryInvocation s = false := by
  unfold isPureCallbackRegistryInvocation
  simp [he]

/-! ### Pure Scalar-to-Scalar `ImplicitCastExpr` Kinds -/

inductive ImplicitCastKind where
  | lvalueToRvalue
  | noOp
  | integralCast
  | integralToBoolean
  | floatingCast
  | integralToFloating
  | floatingToIntegral
  | floatingToBoolean
  | booleanToSignedIntegral
  | pointerToBoolean
  | pointerToIntegral
  | integralToPointer
  | bitCast
  deriving DecidableEq, Repr

def isScalarArithmeticCast (k : ImplicitCastKind) : Bool :=
  match k with
  | .integralToBoolean
  | .floatingCast
  | .integralToFloating
  | .floatingToIntegral
  | .floatingToBoolean
  | .booleanToSignedIntegral => true
  | _ => false

def scalarImplicitCastAdmitted
    (k : ImplicitCastKind) (outerScalar innerScalar : Bool) : Bool :=
  isScalarArithmeticCast k && outerScalar && innerScalar

/-- `PointerToBoolean` is never admitted as a scalar arithmetic implicit cast. -/
theorem pointer_to_boolean_refused (outerScalar innerScalar : Bool) :
    scalarImplicitCastAdmitted .pointerToBoolean outerScalar innerScalar = false := rfl

/-- Any admitted scalar arithmetic implicit cast guarantees both outer and inner
    expressions are scalar (never pointer-typed). -/
theorem scalar_implicit_cast_preserves_scalar
    (k : ImplicitCastKind) (outerScalar innerScalar : Bool)
    (h : scalarImplicitCastAdmitted k outerScalar innerScalar = true) :
    outerScalar = true ∧ innerScalar = true := by
  unfold scalarImplicitCastAdmitted at h
  simp only [Bool.and_eq_true] at h
  exact ⟨h.1.2, h.2⟩

end QCore.DeclaredMemberReleaseAndRegistryNested
