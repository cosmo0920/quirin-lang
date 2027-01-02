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

import QCore.TypedAccessPathPositionResiduals

/-!
# Access-path position residuals conformance boundary (card W47-ACCESS-PATH-POSITION-RESIDUALS)

Formalizes the fail-closed conformance boundary of the typed access-path
position reader (`crates/qcore-c-gateway/src/typed_access_path.rs`,
`crates/qcore-c-gateway/src/typed_access_positions.rs`, and
`crates/qcore-c-gateway/src/legacy_condition_desugar.rs` `typed_call_free_plan`)
across controlling-expression, `return`, and call-actual positions:

* **Fail-closed reader boundary:** expressions refused by the typed access-path
  position reader — including pointer-arithmetic dereferences through a cast
  (`*(int *)((char *)p + 4)` in a condition or return), side-effectful member
  assignments in a condition (`(s->a = 1) != 0`), custody-taking call actuals
  (`q_free(s->p)`), uncontracted callees, and any unlisted shape — never
  certify `Safe`; they remain `Unknown`.
* **Fail-closed custody/liveness boundary:** even when the position reader
  admits a clean typed scalar member read (`s->a`), dereferencing a released
  pointer (`q_free(s)` followed by `if (s->a > 0)` or `return s->a;`) or an
  unguarded nullable pointer never certifies `Safe`.
* **Positive boundary:** clean typed scalar member reads in a condition
  (`if (s->a > 0)`), a return (`return s->a;`), and a borrowed scalar call
  actual (`r_sink_int(s->a)`) on an untracked formal `struct S *s` certify
  `Safe`.
* **`typed_call_free_plan` retention gate:** a call-free controlling-expression
  plan is retained only when desugaring succeeded and at least one admitting
  witness (typed position use, elaborated leaf, checked read, or narrow
  condition write) fired; refused expressions are never retained.

Faithful Clang AST extraction and Rust-to-Lean correspondence remain stated
review premises (trust boundary 28).
-/

namespace QCore.AccessPathPositionResiduals

/-- The three statement-position slots audited for W47-ACCESS-PATH-POSITION-RESIDUALS. -/
inductive PositionKind where
  | condition
  | returnExpr
  | callActual
deriving DecidableEq, Repr

/-- Abstracted expression shapes at a position slot. -/
inductive ExprShape where
  /-- Clean typed scalar member read (`s->a`, `s->a > 0`). -/
  | scalarMemberRead
  /-- Pointer-arithmetic dereference through a cast (`*(int *)((char *)p + 4)`). -/
  | pointerArithCastDeref
  /-- Side-effectful member assignment inside an expression (`(s->a = 1) != 0`). -/
  | memberAssignmentInExpr
  /-- Typed pointer-valued place (`s->p`) passed to a callee. -/
  | typedPlaceActual
  /-- Any other expression shape outside the admitted vocabulary. -/
  | unlisted
deriving DecidableEq, Repr

/-- Abstract custody / liveness state of the root pointer dereferenced by a path. -/
inductive RootCustody where
  | untrackedFormal
  | liveOwned
  | released
  | maybeNull
deriving DecidableEq, Repr

/-- Contract mode of a call-actual parameter slot (ignored for non-call positions). -/
inductive ParamCustody where
  | borrowed
  | released
  | uncontracted
deriving DecidableEq, Repr

/-- Fail-closed verdict lattice (`Safe < Unknown < Unsafe`). -/
inductive Verdict where
  | safe
  | unknown
  | unsafe_
deriving DecidableEq, Repr

/-- Stage 1: whether the typed access-path position reader admits `(pos, shape, param)`.
Matches `typed_access_path.rs` (`Reader::expression`, `Reader::path`) and
`typed_access_positions.rs` (`condition`, `returned`, `argument`). -/
def readerAdmits (pos : PositionKind) (shape : ExprShape) (param : ParamCustody) : Bool :=
  match pos, shape, param with
  | .condition, .scalarMemberRead, _ => true
  | .returnExpr, .scalarMemberRead, _ => true
  | .callActual, .scalarMemberRead, .borrowed => true
  | _, _, _ => false

/-- Stage 2: end-to-end certification combining reader admission with root
custody/liveness obligations at the CFG transfer node. -/
def certify
    (pos : PositionKind)
    (shape : ExprShape)
    (root : RootCustody)
    (param : ParamCustody) : Verdict :=
  if readerAdmits pos shape param then
    match root with
    | .untrackedFormal => .safe
    | .liveOwned => .safe
    | .released => .unsafe_
    | .maybeNull => .unknown
  else
    .unknown

/-- Mirror of `legacy_condition_desugar.rs` (`typed_call_free_plan`): a
call-free controlling-expression plan is kept only if desugaring succeeded and
at least one admitting witness fired. -/
def typedCallFreePlanKeep
    (desugaredOk typedUsed elaborated checkedRead conditionWrite : Bool) : Bool :=
  desugaredOk && (conditionWrite || typedUsed || elaborated || checkedRead)

/-! ## Fail-closed reader refusal theorems -/

theorem reader_refuses_pointer_arith_cast_deref
    (pos : PositionKind) (param : ParamCustody) :
    readerAdmits pos .pointerArithCastDeref param = false := by
  cases pos <;> cases param <;> rfl

theorem reader_refuses_member_assignment
    (pos : PositionKind) (param : ParamCustody) :
    readerAdmits pos .memberAssignmentInExpr param = false := by
  cases pos <;> cases param <;> rfl

theorem reader_refuses_custody_actual (shape : ExprShape) :
    readerAdmits .callActual shape .released = false := by
  cases shape <;> rfl

theorem reader_refuses_uncontracted_actual (shape : ExprShape) :
    readerAdmits .callActual shape .uncontracted = false := by
  cases shape <;> rfl

theorem reader_refuses_typed_place_at_custody_actual :
    readerAdmits .callActual .typedPlaceActual .released = false := rfl

theorem reader_refuses_unlisted
    (pos : PositionKind) (param : ParamCustody) :
    readerAdmits pos .unlisted param = false := by
  cases pos <;> cases param <;> rfl

/-! ## Fail-closed verdict theorems -/

theorem reader_refusal_is_unknown
    (pos : PositionKind) (shape : ExprShape) (root : RootCustody) (param : ParamCustody)
    (h : readerAdmits pos shape param = false) :
    certify pos shape root param = .unknown := by
  simp [certify, h]

theorem freed_root_never_safe
    (pos : PositionKind) (shape : ExprShape) (param : ParamCustody) :
    certify pos shape .released param ≠ .safe := by
  unfold certify
  cases readerAdmits pos shape param <;> decide

theorem maybe_null_root_never_safe
    (pos : PositionKind) (shape : ExprShape) (param : ParamCustody) :
    certify pos shape .maybeNull param ≠ .safe := by
  unfold certify
  cases readerAdmits pos shape param <;> decide

/-- Soundness characterization: `certify` yields `Safe` if and only if the
position reader admitted the expression and the dereferenced root is valid
(`untrackedFormal` or `liveOwned`). -/
theorem safe_iff_admitted_and_valid_root
    (pos : PositionKind) (shape : ExprShape) (root : RootCustody) (param : ParamCustody) :
    certify pos shape root param = .safe ↔
      readerAdmits pos shape param = true ∧
        (root = .untrackedFormal ∨ root = .liveOwned) := by
  unfold certify
  cases h : readerAdmits pos shape param
  · simp
  · cases root <;> simp

/-! ## Concrete negative and positive controls -/

theorem condition_freed_pointer_not_safe (param : ParamCustody) :
    certify .condition .scalarMemberRead .released param ≠ .safe := by
  exact freed_root_never_safe .condition .scalarMemberRead param

theorem return_freed_pointer_not_safe (param : ParamCustody) :
    certify .returnExpr .scalarMemberRead .released param ≠ .safe := by
  exact freed_root_never_safe .returnExpr .scalarMemberRead param

theorem condition_pointer_arith_cast_deref_not_safe
    (root : RootCustody) (param : ParamCustody) :
    certify .condition .pointerArithCastDeref root param ≠ .safe := by
  rw [reader_refusal_is_unknown _ _ _ _ (reader_refuses_pointer_arith_cast_deref .condition param)]
  decide

theorem return_pointer_arith_cast_deref_not_safe
    (root : RootCustody) (param : ParamCustody) :
    certify .returnExpr .pointerArithCastDeref root param ≠ .safe := by
  rw [reader_refusal_is_unknown _ _ _ _ (reader_refuses_pointer_arith_cast_deref .returnExpr param)]
  decide

theorem condition_member_assignment_not_safe
    (root : RootCustody) (param : ParamCustody) :
    certify .condition .memberAssignmentInExpr root param ≠ .safe := by
  rw [reader_refusal_is_unknown _ _ _ _ (reader_refuses_member_assignment .condition param)]
  decide

theorem custody_place_actual_not_safe (root : RootCustody) :
    certify .callActual .typedPlaceActual root .released ≠ .safe := by
  rw [reader_refusal_is_unknown _ _ _ _ reader_refuses_typed_place_at_custody_actual]
  decide

theorem clean_scalar_member_read_condition_safe :
    certify .condition .scalarMemberRead .untrackedFormal .borrowed = .safe := rfl

theorem clean_scalar_member_read_return_safe :
    certify .returnExpr .scalarMemberRead .untrackedFormal .borrowed = .safe := rfl

theorem clean_scalar_member_read_borrowed_actual_safe :
    certify .callActual .scalarMemberRead .untrackedFormal .borrowed = .safe := rfl

/-! ## `typed_call_free_plan` retention gate -/

theorem typed_call_free_plan_refused_never_kept
    (typedUsed elaborated checkedRead conditionWrite : Bool) :
    typedCallFreePlanKeep false typedUsed elaborated checkedRead conditionWrite = false := rfl

theorem typed_call_free_plan_requires_witness (desugaredOk : Bool) :
    typedCallFreePlanKeep desugaredOk false false false false = false := by
  cases desugaredOk <;> rfl

theorem typed_call_free_plan_kept_implies_desugared_and_witness
    (desugaredOk typedUsed elaborated checkedRead conditionWrite : Bool)
    (h : typedCallFreePlanKeep desugaredOk typedUsed elaborated checkedRead conditionWrite = true) :
    desugaredOk = true ∧
      (conditionWrite = true ∨ typedUsed = true ∨ elaborated = true ∨ checkedRead = true) := by
  cases desugaredOk <;> cases typedUsed <;> cases elaborated <;> cases checkedRead <;>
    cases conditionWrite <;> simp_all [typedCallFreePlanKeep]

end QCore.AccessPathPositionResiduals
