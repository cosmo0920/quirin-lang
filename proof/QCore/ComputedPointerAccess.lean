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
# Computed pointer scalar access (card W43-INDEX-TRAVERSAL-COMPUTED-POINTER-ACCESS)

Formal companion to:
- `crates/qcore-c-gateway/src/typed_field_access.rs` (`computed_pointer_base`,
  `typed_access`, `MAX_COMPUTED_POINTER_DEPTH`)
- `crates/qcore-c-gateway/src/legacy_classify.rs` (`Parser::stepped_access_statement`)

Models scalar reads and stores through a computed pointer offset `*(P ± E)`
(including bounded nested offsets `*((P + E1) ± E2)` and commutative `*(E + P)`)
and stores of a custody-free contracted scalar call (`*(p++) = f(x)`,
`*(p + i) = f(x)`).

Proves:
1. Every admitted access carries the full dereference obligation on base `P`,
   plus every read obligation inside `E` and the RHS.
2. An admitted scalar read/store preserves the resource custody frame.
3. Released base `P` (or any released read in `E`/RHS) is accused (`unsafe_`),
   never `safe`.
4. Unchecked-NULL base `P` (or any nullable read in `E`/RHS) is refused
   (`unknown`), never `safe`.
5. Pointer-valued stores, `volatile`/`_Atomic` pointees, `union` pointees,
   uncontracted calls, custody-bearing calls, unsequenced stepped names, and
   over-depth offset nesting are strictly refused (`none` / `unknown`).
-/

namespace QCore.ComputedPointerAccess

/-- Maximum offset nesting depth matching `MAX_COMPUTED_POINTER_DEPTH = 8`. -/
def maxOffsetDepth : Nat := 8

/-- Pointee classification for the base pointer `P` in `*(P ± E)`. -/
inductive PointeeKind where
  | scalar
  | pointer
  | record
  | union_
  | void_
  | volatile_
  | atomic_
  deriving DecidableEq, Repr

/-- Abstract liveness/nullness status of a pointer base in the resource frame. -/
inductive BaseStatus where
  | liveNonNull
  | nullable
  | released
  | unbound
  deriving DecidableEq, Repr

/-- Binary pointer-offset operator. -/
inductive OffsetOp where
  | add
  | sub
  deriving DecidableEq, Repr

/-- Computed pointer offset expression inside `*(...)`, carrying the read
    obligations discovered in each scalar offset operand `E`. -/
inductive OffsetExpr where
  | base (name : Nat)
  | addOffset (inner : OffsetExpr) (op : OffsetOp) (offsetReads : List Nat)
  | commAdd (offsetReads : List Nat) (inner : OffsetExpr)
  deriving DecidableEq, Repr

/-- Classification of an optional RHS call in a scalar store. -/
inductive CallKind where
  | none
  | staticNone
  | custodyBearing
  | uncontracted
  deriving DecidableEq, Repr

/-- Verdict outcome for evaluating a computed-pointer access against a frame. -/
inductive AccessOutcome where
  | safe (obligations : List Nat)
  | unsafe_
  | unknown
  deriving DecidableEq, Repr

/-- Only plain unqualified scalar pointees are admitted. -/
def isScalarPointee : PointeeKind → Bool
  | .scalar => true
  | _ => false

/-- Only call-free RHS or strictly custody-free `StaticNone` calls are admitted. -/
def isCustodyFreeCall : CallKind → Bool
  | .none => true
  | .staticNone => true
  | .custodyBearing => false
  | .uncontracted => false

/-- Unwind a computed pointer offset expression within `fuel` steps, returning
    the base pointer name and all scalar read obligations in the offsets. -/
def unwindBase : Nat → OffsetExpr → Option (Nat × List Nat)
  | _, .base name => some (name, [])
  | 0, .addOffset _ _ _ => none
  | 0, .commAdd _ _ => none
  | fuel + 1, .addOffset inner _ reads =>
      match unwindBase fuel inner with
      | some (b, innerReads) => some (b, innerReads ++ reads)
      | none => none
  | fuel + 1, .commAdd reads inner =>
      match unwindBase fuel inner with
      | some (b, innerReads) => some (b, reads ++ innerReads)
      | none => none

/-- Syntactic/type admission gate for `*(P ± E)` (and `*(p++) = call`).
    Returns `(base, allObligations)` when admitted, or `none` when refused. -/
def admitComputedAccess
    (k : PointeeKind)
    (e : OffsetExpr)
    (rhsCall : CallKind)
    (rhsReads : List Nat)
    (steppedUnsequenced : Bool) : Option (Nat × List Nat) :=
  if !isScalarPointee k || !isCustodyFreeCall rhsCall || steppedUnsequenced then
    none
  else
    match unwindBase maxOffsetDepth e with
    | some (b, offsetReads) => some (b, b :: (offsetReads ++ rhsReads))
    | none => none

/-- Join of two obligation outcomes under the four-value lattice
    (`safe < unknown < unsafe_`). -/
def joinOutcome : AccessOutcome → AccessOutcome → AccessOutcome
  | .unsafe_, _ => .unsafe_
  | _, .unsafe_ => .unsafe_
  | .unknown, _ => .unknown
  | _, .unknown => .unknown
  | .safe a, .safe b => .safe (a ++ b)

/-- Dereference obligation check for one base in the resource frame. -/
def checkBase (frame : Nat → BaseStatus) (name : Nat) : AccessOutcome :=
  match frame name with
  | .liveNonNull => .safe [name]
  | .unbound => .safe [name]
  | .nullable => .unknown
  | .released => .unsafe_

/-- Check all dereference obligations in order. -/
def checkObligations (frame : Nat → BaseStatus) : List Nat → AccessOutcome
  | [] => .safe []
  | x :: xs => joinOutcome (checkBase frame x) (checkObligations frame xs)

/-- Full evaluation of a computed-pointer access against a resource frame. -/
def evalComputedAccess
    (frame : Nat → BaseStatus)
    (k : PointeeKind)
    (e : OffsetExpr)
    (rhsCall : CallKind)
    (rhsReads : List Nat)
    (steppedUnsequenced : Bool) : AccessOutcome :=
  match admitComputedAccess k e rhsCall rhsReads steppedUnsequenced with
  | none => .unknown
  | some (_, obligations) => checkObligations frame obligations

/-- A scalar read or store through `*(P ± E)` (with no custody-bearing call)
    preserves the resource custody frame identically. -/
def stepFrame (frame : Nat → BaseStatus) (_admitted : Bool) : Nat → BaseStatus :=
  frame

/-! ## Soundness theorems -/

theorem base_obligation_always_present
    (k : PointeeKind) (e : OffsetExpr) (rhsCall : CallKind)
    (rhsReads : List Nat) (steppedUnsequenced : Bool)
    (b : Nat) (obs : List Nat)
    (h : admitComputedAccess k e rhsCall rhsReads steppedUnsequenced = some (b, obs)) :
    b ∈ obs := by
  unfold admitComputedAccess at h
  split at h
  · cases h
  · cases hu : unwindBase maxOffsetDepth e with
    | none => simp [hu] at h
    | some pair =>
        simp [hu] at h
        rcases h with ⟨rfl, rfl⟩
        exact List.mem_cons_self

theorem offset_and_rhs_obligations_preserved
    (k : PointeeKind) (e : OffsetExpr) (rhsCall : CallKind)
    (rhsReads : List Nat) (steppedUnsequenced : Bool)
    (b : Nat) (offsetReads obs : List Nat)
    (hu : unwindBase maxOffsetDepth e = some (b, offsetReads))
    (h : admitComputedAccess k e rhsCall rhsReads steppedUnsequenced = some (b, obs)) :
    (∀ x ∈ offsetReads, x ∈ obs) ∧ (∀ y ∈ rhsReads, y ∈ obs) := by
  unfold admitComputedAccess at h
  split at h
  · cases h
  · simp [hu] at h
    subst h
    constructor
    · intro x hx
      exact List.mem_cons_of_mem b (List.mem_append_left rhsReads hx)
    · intro y hy
      exact List.mem_cons_of_mem b (List.mem_append_right offsetReads hy)

theorem scalar_access_preserves_frame (frame : Nat → BaseStatus) (admitted : Bool) (x : Nat) :
    stepFrame frame admitted x = frame x := rfl

private theorem joinOutcome_unsafe_left (o : AccessOutcome) :
    joinOutcome .unsafe_ o = .unsafe_ := by
  cases o <;> rfl

private theorem joinOutcome_unsafe_right (o : AccessOutcome) :
    joinOutcome o .unsafe_ = .unsafe_ := by
  cases o <;> rfl

private theorem joinOutcome_not_safe_of_left_not_safe {a b : AccessOutcome}
    (ha : ∀ xs, a ≠ .safe xs) : ∀ xs, joinOutcome a b ≠ .safe xs := by
  cases a with
  | safe ys => exact (ha ys rfl).elim
  | unsafe_ => intro xs; simp [joinOutcome_unsafe_left]
  | unknown => cases b <;> intro xs <;> simp [joinOutcome]

private theorem joinOutcome_not_safe_of_right_not_safe {a b : AccessOutcome}
    (hb : ∀ xs, b ≠ .safe xs) : ∀ xs, joinOutcome a b ≠ .safe xs := by
  cases b with
  | safe ys => exact (hb ys rfl).elim
  | unsafe_ => intro xs; simp [joinOutcome_unsafe_right]
  | unknown => cases a <;> intro xs <;> simp [joinOutcome]

theorem checkObligations_released_is_unsafe (frame : Nat → BaseStatus) :
    ∀ (obs : List Nat) (x : Nat), x ∈ obs → frame x = .released →
      checkObligations frame obs = .unsafe_
  | [], _, hx, _ => by cases hx
  | y :: ys, x, hx, hrel => by
      simp only [checkObligations]
      cases List.mem_cons.mp hx with
      | inl hxy =>
          subst hxy
          simp [checkBase, hrel, joinOutcome_unsafe_left]
      | inr hmem =>
          rw [checkObligations_released_is_unsafe frame ys x hmem hrel]
          exact joinOutcome_unsafe_right _

theorem checkObligations_nullable_not_safe (frame : Nat → BaseStatus) :
    ∀ (obs : List Nat) (x : Nat), x ∈ obs → frame x = .nullable →
      ∀ out, checkObligations frame obs ≠ .safe out
  | [], _, hx, _, _ => by cases hx
  | y :: ys, x, hx, hnull, out => by
      simp only [checkObligations]
      cases List.mem_cons.mp hx with
      | inl hxy =>
          subst hxy
          have hleft : ∀ zs, checkBase frame x ≠ .safe zs := by
            intro zs; simp [checkBase, hnull]
          exact joinOutcome_not_safe_of_left_not_safe hleft out
      | inr hmem =>
          exact joinOutcome_not_safe_of_right_not_safe
            (checkObligations_nullable_not_safe frame ys x hmem hnull) out

theorem released_base_accused
    (frame : Nat → BaseStatus) (k : PointeeKind) (e : OffsetExpr)
    (rhsCall : CallKind) (rhsReads : List Nat) (steppedUnsequenced : Bool)
    (b : Nat) (obs : List Nat)
    (hadm : admitComputedAccess k e rhsCall rhsReads steppedUnsequenced = some (b, obs))
    (hrel : frame b = .released) :
    evalComputedAccess frame k e rhsCall rhsReads steppedUnsequenced = .unsafe_ := by
  unfold evalComputedAccess
  rw [hadm]
  exact checkObligations_released_is_unsafe frame obs b
    (base_obligation_always_present k e rhsCall rhsReads steppedUnsequenced b obs hadm) hrel

theorem nullable_base_not_safe
    (frame : Nat → BaseStatus) (k : PointeeKind) (e : OffsetExpr)
    (rhsCall : CallKind) (rhsReads : List Nat) (steppedUnsequenced : Bool)
    (b : Nat) (obs : List Nat)
    (hadm : admitComputedAccess k e rhsCall rhsReads steppedUnsequenced = some (b, obs))
    (hnull : frame b = .nullable) :
    ∀ out, evalComputedAccess frame k e rhsCall rhsReads steppedUnsequenced ≠ .safe out := by
  intro out
  unfold evalComputedAccess
  rw [hadm]
  exact checkObligations_nullable_not_safe frame obs b
    (base_obligation_always_present k e rhsCall rhsReads steppedUnsequenced b obs hadm) hnull out

theorem released_offset_read_accused
    (frame : Nat → BaseStatus) (k : PointeeKind) (e : OffsetExpr)
    (rhsCall : CallKind) (rhsReads : List Nat) (steppedUnsequenced : Bool)
    (b x : Nat) (offsetReads obs : List Nat)
    (hu : unwindBase maxOffsetDepth e = some (b, offsetReads))
    (hadm : admitComputedAccess k e rhsCall rhsReads steppedUnsequenced = some (b, obs))
    (hx : x ∈ offsetReads)
    (hrel : frame x = .released) :
    evalComputedAccess frame k e rhsCall rhsReads steppedUnsequenced = .unsafe_ := by
  unfold evalComputedAccess
  rw [hadm]
  have hmem := (offset_and_rhs_obligations_preserved k e rhsCall rhsReads steppedUnsequenced
    b offsetReads obs hu hadm).1 x hx
  exact checkObligations_released_is_unsafe frame obs x hmem hrel

theorem pointer_store_refused
    (frame : Nat → BaseStatus) (e : OffsetExpr) (rhsCall : CallKind)
    (rhsReads : List Nat) (steppedUnsequenced : Bool) :
    evalComputedAccess frame .pointer e rhsCall rhsReads steppedUnsequenced = .unknown := by
  simp [evalComputedAccess, admitComputedAccess, isScalarPointee]

theorem volatile_pointee_refused
    (frame : Nat → BaseStatus) (e : OffsetExpr) (rhsCall : CallKind)
    (rhsReads : List Nat) (steppedUnsequenced : Bool) :
    evalComputedAccess frame .volatile_ e rhsCall rhsReads steppedUnsequenced = .unknown := by
  simp [evalComputedAccess, admitComputedAccess, isScalarPointee]

theorem atomic_pointee_refused
    (frame : Nat → BaseStatus) (e : OffsetExpr) (rhsCall : CallKind)
    (rhsReads : List Nat) (steppedUnsequenced : Bool) :
    evalComputedAccess frame .atomic_ e rhsCall rhsReads steppedUnsequenced = .unknown := by
  simp [evalComputedAccess, admitComputedAccess, isScalarPointee]

theorem union_pointee_refused
    (frame : Nat → BaseStatus) (e : OffsetExpr) (rhsCall : CallKind)
    (rhsReads : List Nat) (steppedUnsequenced : Bool) :
    evalComputedAccess frame .union_ e rhsCall rhsReads steppedUnsequenced = .unknown := by
  simp [evalComputedAccess, admitComputedAccess, isScalarPointee]

theorem uncontracted_call_refused
    (frame : Nat → BaseStatus) (k : PointeeKind) (e : OffsetExpr)
    (rhsReads : List Nat) (steppedUnsequenced : Bool) :
    evalComputedAccess frame k e .uncontracted rhsReads steppedUnsequenced = .unknown := by
  simp [evalComputedAccess, admitComputedAccess, isCustodyFreeCall]

theorem custody_bearing_call_refused
    (frame : Nat → BaseStatus) (k : PointeeKind) (e : OffsetExpr)
    (rhsReads : List Nat) (steppedUnsequenced : Bool) :
    evalComputedAccess frame k e .custodyBearing rhsReads steppedUnsequenced = .unknown := by
  simp [evalComputedAccess, admitComputedAccess, isCustodyFreeCall]

theorem unsequenced_step_refused
    (frame : Nat → BaseStatus) (k : PointeeKind) (e : OffsetExpr)
    (rhsCall : CallKind) (rhsReads : List Nat) :
    evalComputedAccess frame k e rhsCall rhsReads true = .unknown := by
  simp [evalComputedAccess, admitComputedAccess]

/-- Nesting deeper than `maxOffsetDepth` is refused fail-closed. -/
def nestAdds : Nat → OffsetExpr → OffsetExpr
  | 0, e => e
  | n + 1, e => .addOffset (nestAdds n e) .add []

theorem over_depth_offset_refused (baseName : Nat) :
    unwindBase maxOffsetDepth (nestAdds (maxOffsetDepth + 1) (.base baseName)) = none := rfl

theorem admitted_live_scalar_access_safe
    (frame : Nat → BaseStatus) (b : Nat) (h : frame b = .liveNonNull) :
    evalComputedAccess frame .scalar (.addOffset (.base b) .add []) .none [] false =
      .safe [b] := by
  simp [evalComputedAccess, admitComputedAccess, isScalarPointee, isCustodyFreeCall,
    unwindBase, maxOffsetDepth, checkObligations, checkBase, h, joinOutcome]

theorem admitted_static_call_store_safe
    (frame : Nat → BaseStatus) (b : Nat) (h : frame b = .liveNonNull) :
    evalComputedAccess frame .scalar (.addOffset (.base b) .sub []) .staticNone [] false =
      .safe [b] := by
  simp [evalComputedAccess, admitComputedAccess, isScalarPointee, isCustodyFreeCall,
    unwindBase, maxOffsetDepth, checkObligations, checkBase, h, joinOutcome]

end QCore.ComputedPointerAccess
