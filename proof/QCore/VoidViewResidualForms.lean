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

import QCore.VoidViewReadback

/-!
# Residual `void *` view forms boundary (card CG12-VIEW-RESIDUAL-FORMS, gateway rule 11j)

Formalizes the fail-closed refusal boundary for the residual `void *` view forms
that CG12-VOID-VIEW-READBACK does NOT read, implemented across
`crates/qcore-c-gateway/src/void_view.rs`,
`crates/qcore-c-gateway/src/typed_access_path.rs` (`Reader::path`,
`Reader::statement`, `Reader::expression`),
`crates/qcore-c-gateway/src/cast_semantics.rs` (`access_view`, `classify`), and
`crates/qcore-c-gateway/src/pointer_store.rs` (`read_store`).

Five residual forms stay refused (`Unknown`, never `Safe`):

1. **`char *` pointer-arithmetic views** (`*(int *)((char *)p + off)`):
   `unwind_offsets` does not cross an explicit cast, so `Reader::path` peels
   `(int *)` and stops at `BinaryOperator +` (`None`).
2. **Chained assignment as value** (`a = *(int *)p = v`):
   `Reader::statement` reads the RHS through `Reader::expression`, which
   refuses `BinaryOperator =` (`None`).
3. **View over a call result** (`*(int *)get_void()`):
   `Reader::path` peels `(int *)` and stops at `CallExpr` (`None`).
4. **Double-pointer residual stores**:
   - `**(int **)p = v` where `p : void **`: `void ** -> int **` is an
     object-pointer-to-object-pointer cast (`OperandClass.objectPointer`),
     refused as a pun (`viewOf .bitCast .objectPointer .object ≠ .view`).
   - `**(int ***)p = q` (pointer-valued store of a formal/local pointer `q`):
     refused by CG11 (`ValueClass.FormalPointer` / `LocalPointer` is not neutral).
   - `**(int **)p = v` over a tracked `q_alloc()` `void *`: refused because
     `saw_view` sets `root_untracked_only = true` (`positionAdmits .root false true = false`).
   (By contrast, a scalar store `**(int **)p = 1` over an untracked `void *`
   formal is already pinned `Safe` in `cg12_void_view_readback.rs`.)
5. **View over a tracked `q_alloc()` identity** (`*(int *)p`, `((struct S *)p)->a`,
   or `((struct S *)h->v)->a` over a tracked owner): refused by
   `positionAdmits p n true = false` (`root_untracked_only = true`).

Positive controls:
* Direct scalar/member view of an untracked `void *` formal
  (`*(const int *)p`, `((const struct S *)p)->a`) and a local typed alias
  (`const struct S *s = (const struct S *)p; return s->a;`) certify `Safe`.
-/

namespace QCore.VoidViewResidualForms

open QCore.VoidViewReadback
  (CastClass OperandClass TargetClass ViewDecision ViewPosition viewOf positionAdmits)

/-! ## Verdict model -/

/-- Gateway verdict for a view-form obligation. -/
inductive ViewVerdict where
  | safe
  | unknown
  | unsafe_
  deriving DecidableEq, Repr

/-- Sticky fail-closed verdict join (`Safe < Unknown < Unsafe`). -/
def joinVerdict : ViewVerdict → ViewVerdict → ViewVerdict
  | .unsafe_, _ => .unsafe_
  | _, .unsafe_ => .unsafe_
  | .unknown, _ => .unknown
  | _, .unknown => .unknown
  | .safe, .safe => .safe

/-! ## Residual and admitted view forms -/

/-- Why a double-pointer `**` store is refused fail-closed. -/
inductive DoublePointerRefusal where
  /-- `p : void **`: `(int **)p` casts object pointer `void **` to `int **` (pun). -/
  | voidPtrPtrPun
  /-- `**(int ***)p = q`: pointer-valued store of non-neutral formal/local pointer `q`. -/
  | nonNeutralPointerStore
  /-- `**(int **)p = 1` where `p` holds a tracked `q_alloc()` identity. -/
  | trackedRoot
  deriving DecidableEq, Repr

/-- Why a view over a tracked identity is refused fail-closed. -/
inductive TrackedViewKind where
  /-- View directly over a tracked `q_alloc()` root (`*(int *)p`, `((struct S *)p)->a`). -/
  | trackedRoot
  /-- View over a pointer loaded from a tracked owner (`((struct S *)h->v)->a`). -/
  | trackedLoad
  deriving DecidableEq, Repr

/-- The five residual `void *` view forms CG12 does NOT read. -/
inductive ResidualForm where
  /-- `*(int *)((char *)p + off)`: view whose operand is `char *` pointer arithmetic. -/
  | charPtrArithmeticView
  /-- `a = *(int *)p = v`: chained assignment used as a value. -/
  | chainedAssignmentValue
  /-- `*(int *)get_void()`: view over a call result. -/
  | callResultView
  /-- Double-pointer residual store (`void **p` pun, non-neutral pointer store, or tracked root). -/
  | doublePointerStore (reason : DoublePointerRefusal)
  /-- View over a tracked `q_alloc()` identity or a load from a tracked owner. -/
  | trackedIdentityView (kind : TrackedViewKind)
  deriving DecidableEq, Repr

/-- The admitted untracked `void *` view forms (positive controls). -/
inductive AdmittedViewForm where
  /-- Direct scalar or member view of an untracked `void *` formal (`((const struct S *)p)->a`, `*(const int *)p`). -/
  | untrackedFormalDirectView
  /-- Local typed alias of an untracked `void *` formal (`const struct S *s = (const struct S *)p; return s->a;`). -/
  | untrackedFormalTypedAlias
  deriving DecidableEq, Repr

/-- All view forms in the CG12-VIEW-RESIDUAL-FORMS conformance boundary. -/
inductive ViewForm where
  | residual (r : ResidualForm)
  | admitted (a : AdmittedViewForm)
  deriving DecidableEq, Repr

/-- Operational predicate for `Reader::path` / `Reader::statement` / flow checks.
Models the exact conjunction of gates:
1. Cast is an admitted `void *` view (`viewOf cast op target == .view`),
2. Operand under the cast is a declared root or never-bound load (not pointer
   arithmetic `BinaryOperator +` and not a `CallExpr`),
3. Statement context is not a chained assignment-as-value (`BinaryOperator =` in
   expression position),
4. If the access is a pointer-valued store, the stored value is neutral,
5. Position and tracking gate (`positionAdmits pos neverBound tracked == true`). -/
def viewFormAdmitted
    (cast : CastClass)
    (op : OperandClass)
    (target : TargetClass)
    (operandIsArith : Bool)
    (operandIsCall : Bool)
    (chainedAssignValue : Bool)
    (nonNeutralPtrStore : Bool)
    (pos : ViewPosition)
    (neverBound : Bool)
    (tracked : Bool) : Bool :=
  (viewOf cast op target == .view) &&
  !operandIsArith &&
  !operandIsCall &&
  !chainedAssignValue &&
  !nonNeutralPtrStore &&
  positionAdmits pos neverBound tracked

/-- Verdict for any `ViewForm` in the CG12-VIEW-RESIDUAL-FORMS boundary. -/
def decideViewForm : ViewForm → ViewVerdict
  | .residual _ => .unknown
  | .admitted _ => .safe

/-- Verdict of a function body modelled as a list of view-form obligations. -/
def functionVerdict (forms : List ViewForm) : ViewVerdict :=
  forms.foldl (fun acc f => joinVerdict acc (decideViewForm f)) .safe

/-! ## Per-class fail-closed refusal theorems -/

/-- Class 1: `char *` pointer-arithmetic views (`*(int *)((char *)p + off)`) are
never admitted by the operational gate, regardless of cast or tracking facts. -/
theorem char_ptr_arithmetic_view_refused
    (cast : CastClass) (op : OperandClass) (target : TargetClass)
    (isCall chained nonNeutral : Bool) (pos : ViewPosition) (nb tr : Bool) :
    viewFormAdmitted cast op target true isCall chained nonNeutral pos nb tr = false := by
  cases cast <;> cases op <;> cases target <;>
    cases isCall <;> cases chained <;> cases nonNeutral <;>
    cases pos <;> cases nb <;> cases tr <;> rfl

/-- Class 1 verdict: `charPtrArithmeticView` is `Unknown` (never `Safe`). -/
theorem char_ptr_arithmetic_view_not_safe :
    decideViewForm (.residual .charPtrArithmeticView) = .unknown ∧
      decideViewForm (.residual .charPtrArithmeticView) ≠ .safe := by
  decide

/-- Class 2: chained assignment as value (`a = *(int *)p = v`) is never
admitted by the operational gate. -/
theorem chained_assignment_value_refused
    (cast : CastClass) (op : OperandClass) (target : TargetClass)
    (isArith isCall nonNeutral : Bool) (pos : ViewPosition) (nb tr : Bool) :
    viewFormAdmitted cast op target isArith isCall true nonNeutral pos nb tr = false := by
  cases cast <;> cases op <;> cases target <;>
    cases isArith <;> cases isCall <;> cases nonNeutral <;>
    cases pos <;> cases nb <;> cases tr <;> rfl

/-- Class 2 verdict: `chainedAssignmentValue` is `Unknown` (never `Safe`). -/
theorem chained_assignment_value_not_safe :
    decideViewForm (.residual .chainedAssignmentValue) = .unknown ∧
      decideViewForm (.residual .chainedAssignmentValue) ≠ .safe := by
  decide

/-- Class 3: view over a call result (`*(int *)get_void()`) is never admitted
by the operational gate. -/
theorem call_result_view_refused
    (cast : CastClass) (op : OperandClass) (target : TargetClass)
    (isArith chained nonNeutral : Bool) (pos : ViewPosition) (nb tr : Bool) :
    viewFormAdmitted cast op target isArith true chained nonNeutral pos nb tr = false := by
  cases cast <;> cases op <;> cases target <;>
    cases isArith <;> cases chained <;> cases nonNeutral <;>
    cases pos <;> cases nb <;> cases tr <;> rfl

/-- Class 3 verdict: `callResultView` is `Unknown` (never `Safe`). -/
theorem call_result_view_not_safe :
    decideViewForm (.residual .callResultView) = .unknown ∧
      decideViewForm (.residual .callResultView) ≠ .safe := by
  decide

/-- Class 4a: double-pointer `**(int **)p = v` where `p : void **` casts an
object pointer (`void **`) to `int **`, which `VoidViewReadback.viewOf` refuses
as a pun (`≠ .view`), so the operational gate returns `false`. -/
theorem double_pointer_void_ptr_ptr_pun_refused
    (cast : CastClass) (target : TargetClass)
    (isArith isCall chained nonNeutral : Bool) (pos : ViewPosition) (nb tr : Bool) :
    viewFormAdmitted cast .objectPointer target isArith isCall chained nonNeutral pos nb tr = false := by
  have h : viewOf cast .objectPointer target ≠ .view :=
    QCore.VoidViewReadback.a_cast_between_object_pointers_is_never_a_view cast target
  cases cast <;> cases target <;> simp [viewFormAdmitted, viewOf] at h ⊢

/-- Class 4b: double-pointer store of a non-neutral formal/local pointer
(`**(int ***)p = q`) is never admitted by the operational gate. -/
theorem double_pointer_non_neutral_store_refused
    (cast : CastClass) (op : OperandClass) (target : TargetClass)
    (isArith isCall chained : Bool) (pos : ViewPosition) (nb tr : Bool) :
    viewFormAdmitted cast op target isArith isCall chained true pos nb tr = false := by
  cases cast <;> cases op <;> cases target <;>
    cases isArith <;> cases isCall <;> cases chained <;>
    cases pos <;> cases nb <;> cases tr <;> rfl

/-- Class 4 verdict: every `doublePointerStore` residual is `Unknown` (never `Safe`). -/
theorem double_pointer_store_not_safe (reason : DoublePointerRefusal) :
    decideViewForm (.residual (.doublePointerStore reason)) = .unknown ∧
      decideViewForm (.residual (.doublePointerStore reason)) ≠ .safe := by
  cases reason <;> decide

/-- Class 5: view over a tracked `q_alloc()` identity (either directly over the
root or over a pointer loaded from a tracked owner) is refused by
`VoidViewReadback.positionAdmits` and therefore by the operational gate. -/
theorem tracked_identity_view_refused
    (cast : CastClass) (op : OperandClass) (target : TargetClass)
    (isArith isCall chained nonNeutral : Bool) (pos : ViewPosition) (nb : Bool) :
    viewFormAdmitted cast op target isArith isCall chained nonNeutral pos nb true = false := by
  have h : positionAdmits pos nb true = false :=
    QCore.VoidViewReadback.a_view_over_a_tracked_identity_is_refused pos nb
  simp [viewFormAdmitted, h]

/-- Class 5 (load link): a view over a pointer loaded from a bound (not never-bound)
owner (`((struct S *)h->v)->a`) is refused regardless of tracking state. -/
theorem tracked_load_view_refused
    (cast : CastClass) (op : OperandClass) (target : TargetClass)
    (isArith isCall chained nonNeutral tr : Bool) :
    viewFormAdmitted cast op target isArith isCall chained nonNeutral .load false tr = false := by
  have h : positionAdmits .load false tr = false :=
    QCore.VoidViewReadback.a_view_over_a_link_is_refused tr
  simp [viewFormAdmitted, h]

/-- Class 5 verdict: every `trackedIdentityView` residual is `Unknown` (never `Safe`). -/
theorem tracked_identity_view_not_safe (k : TrackedViewKind) :
    decideViewForm (.residual (.trackedIdentityView k)) = .unknown ∧
      decideViewForm (.residual (.trackedIdentityView k)) ≠ .safe := by
  cases k <;> decide

/-! ## Unified boundary and positive-control theorems -/

/-- Unified fail-closed theorem: every residual form in CG12-VIEW-RESIDUAL-FORMS
produces `Unknown` and never `Safe`. -/
theorem all_residual_forms_never_safe (r : ResidualForm) :
    decideViewForm (.residual r) = .unknown ∧ decideViewForm (.residual r) ≠ .safe := by
  cases r with
  | charPtrArithmeticView => exact char_ptr_arithmetic_view_not_safe
  | chainedAssignmentValue => exact chained_assignment_value_not_safe
  | callResultView => exact call_result_view_not_safe
  | doublePointerStore reason => exact double_pointer_store_not_safe reason
  | trackedIdentityView k => exact tracked_identity_view_not_safe k

/-- Positive control: a clean `void *` bit-cast to an object pointer over an
untracked root (not arithmetic, not call result, not chained assignment, not
non-neutral pointer store) is admitted by the operational gate. -/
theorem untracked_formal_view_operational_admitted (nb : Bool) :
    viewFormAdmitted .bitCast .voidPointer .object false false false false .root nb false = true := by
  cases nb <;> rfl

/-- Positive controls: every admitted untracked `void *` view form certifies `Safe`. -/
theorem admitted_view_forms_certify_safe (a : AdmittedViewForm) :
    decideViewForm (.admitted a) = .safe := by
  cases a <;> rfl

/-- Exact classification: `decideViewForm f = .safe` iff `f` is an admitted
untracked `void *` view form. -/
theorem decideViewForm_safe_iff (f : ViewForm) :
    decideViewForm f = .safe ↔ ∃ a : AdmittedViewForm, f = .admitted a := by
  cases f with
  | residual r =>
    constructor
    · intro h
      exact absurd h (all_residual_forms_never_safe r).2
    · rintro ⟨a, h⟩
      cases h
  | admitted a =>
    exact ⟨fun _ => ⟨a, rfl⟩, fun _ => admitted_view_forms_certify_safe a⟩

/-! ## Function-level sticky fail-closed composition -/

theorem joinVerdict_non_safe_left (a b : ViewVerdict) (h : a ≠ .safe) :
    joinVerdict a b ≠ .safe := by
  cases a <;> cases b <;> simp [joinVerdict] at h ⊢

theorem joinVerdict_non_safe_right (a b : ViewVerdict) (h : b ≠ .safe) :
    joinVerdict a b ≠ .safe := by
  cases a <;> cases b <;> simp [joinVerdict] at h ⊢

theorem foldl_joinVerdict_non_safe (acc : ViewVerdict) (fs : List ViewForm) (h : acc ≠ .safe) :
    fs.foldl (fun a f => joinVerdict a (decideViewForm f)) acc ≠ .safe := by
  induction fs generalizing acc with
  | nil => exact h
  | cons f rest ih =>
    simp only [List.foldl_cons]
    exact ih (joinVerdict acc (decideViewForm f)) (joinVerdict_non_safe_left acc _ h)

/-- If a function contains any CG12 residual view form, the entire function's
verdict is non-`Safe`. -/
theorem functionVerdict_refuses_on_any_residual (fs : List ViewForm) (r : ResidualForm)
    (hmem : ViewForm.residual r ∈ fs) :
    functionVerdict fs ≠ .safe := by
  unfold functionVerdict
  suffices ∀ (acc : ViewVerdict),
      fs.foldl (fun a f => joinVerdict a (decideViewForm f)) acc ≠ .safe from
    this .safe
  induction fs with
  | nil => cases hmem
  | cons f rest ih =>
    intro acc
    simp only [List.foldl_cons]
    cases List.mem_cons.mp hmem with
    | inl heq =>
      subst heq
      apply foldl_joinVerdict_non_safe
      exact joinVerdict_non_safe_right acc _ (all_residual_forms_never_safe r).2
    | inr hrest =>
      exact ih hrest (joinVerdict acc (decideViewForm f))

/-! ## Conformance decision vectors -/

/-- Conformance vectors covering all 5 residual refusal classes plus the 2
positive controls. -/
def residualVectors : List (String × ViewForm × ViewVerdict) := [
  ("*(int *)((char *)p + 4)", .residual .charPtrArithmeticView, .unknown),
  ("x = *(int *)p = 1", .residual .chainedAssignmentValue, .unknown),
  ("*(int *)cg_get()", .residual .callResultView, .unknown),
  ("**(int **)p = 1 (p : void **)", .residual (.doublePointerStore .voidPtrPtrPun), .unknown),
  ("**(int ***)p = q (pointer store)", .residual (.doublePointerStore .nonNeutralPointerStore), .unknown),
  ("**(int **)p = 1 (tracked void *)", .residual (.doublePointerStore .trackedRoot), .unknown),
  ("*(int *)p (tracked q_alloc)", .residual (.trackedIdentityView .trackedRoot), .unknown),
  ("((struct S *)h->v)->a (tracked load)", .residual (.trackedIdentityView .trackedLoad), .unknown),
  ("((const struct S *)p)->a (untracked formal)", .admitted .untrackedFormalDirectView, .safe),
  ("const struct S *s = (const struct S *)p; return s->a;", .admitted .untrackedFormalTypedAlias, .safe)
]

theorem residual_vectors_hold :
    residualVectors.all (fun (_, f, v) => decideViewForm f == v) = true := by
  decide

theorem residual_vectors_count : residualVectors.length = 10 := by decide

end QCore.VoidViewResidualForms
