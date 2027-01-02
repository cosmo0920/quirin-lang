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
# Guarded-clause widening boundary (card `GUARDED-CLAUSE-WIDENING`)

Formalizes the fail-closed contract-loader and gateway boundary for guarded
clauses under `resource_contract_v1` (contract specification `§C04.14.1`,
gateway rule `12w`, card `GUARDED-CLAUSE-WIDENING`):

1. **Clause-kind restriction (`contract_loader.rs` / `contract_retained_by.rs`)**:
   - Guards (`when X OP K`) stand **only** on plain `resource_retained_by(P, H)`
     (and `resource_retained_by(P, result, nullable)`).
   - A guard on any parameter custody mode (`resource_borrowed`, `resource_owned`,
     `resource_released`, `resource_out`), any result mode (`resource_return_*`),
     a holder reset (`resource_holder_reset`), a holder path
     (`resource_retained_by(P, H.FIELD)`), or a retained descriptor
     (`resource_kind(P, descriptor)`) rejects the entire contract module.
   - `OP` is restricted to `{==, <, >, <=, >=}` (`!=` rejects), `X` must be an
     integer parameter distinct from `P` and `H`, and `K` must lie in `X`'s
     range and nontrivially partition it.
2. **Call-site evaluation and cautious union (`legacy_retained_by.rs` /
   `legacy_retention_guard.rs`)**:
   - Only a decided in-range integer literal or unshadowed file-scope
     enumeration constant that fails `X OP K` drops the retention clause.
   - Every decided success and every undecided actual (variable, out-of-range
     constant, shadowed enumerator, arbitrary expression) keeps the retention
     clause active (the cautious union).
3. **In-unit structural body check (`legacy_retention_guard.rs::settle`)**:
   - When the callee's C body is defined in the unit, a guard stands only if
     the body structurally validates it (e.g., an exact `if (X OP K) { ... }`
     block or non-fallthrough `switch (X)` `case` arm, `X` unmodified, no
     `goto`).
   - Otherwise `settle` strips the guard in that unit, reverting to cautious
     unconditional retention (the `rd_kafka_confval_set_type` shape that
     switches on the holder's own field rather than the argument).
4. **Cautious widening lattice (discharge semantics)**:
   - Models the cautious join on parameter custody modes and cautious meet on
     holder resets for any future widening: an undecided guard never assumes
     a favourable mode or a holder reset.

Corresponds to:
* `crates/qcore-contract/src/contract_loader.rs` (`retained_by::split_guard`)
* `crates/qcore-contract/src/contract_retained_by.rs` (`split_guard`, `guard_partitions`)
* `crates/qcore-c-gateway/src/legacy_retained_by.rs` (call-site `retention_guard::decide`)
* `crates/qcore-c-gateway/src/legacy_retention_guard.rs` (`decide`, `settle`, `validated`)
* `crates/qcore-c-gateway/tests/guarded_clause_widening.rs`
-/

namespace QCore.GuardedClauseWidening

/-! ## 1. Four-value verdict lattice (`§L21.2`) -/

/-- Mirror of `AnalysisStatus` / the four-value verdict lattice
    `Safe < Pending < Unknown < Unsafe`. -/
inductive AnalysisStatus where
  | safe
  | pending
  | unknown
  | unsafe_
  deriving DecidableEq, Repr

/-- Lattice rank for `Safe < Pending < Unknown < Unsafe`. -/
def statusRank : AnalysisStatus → Nat
  | .safe => 0
  | .pending => 1
  | .unknown => 2
  | .unsafe_ => 3

/-- Monotone join on the four-value verdict lattice (`§L21.2`). -/
def joinStatus (a b : AnalysisStatus) : AnalysisStatus :=
  if statusRank a ≥ statusRank b then a else b

theorem joinStatus_safe_left (b : AnalysisStatus) :
    joinStatus .safe b = b := by
  cases b <;> rfl

theorem joinStatus_safe_right (a : AnalysisStatus) :
    joinStatus a .safe = a := by
  cases a <;> rfl

theorem joinStatus_unknown_never_safe (a : AnalysisStatus) :
    joinStatus a .unknown ≠ .safe := by
  cases a <;> decide

theorem joinStatus_unsafe_never_safe (a : AnalysisStatus) :
    joinStatus a .unsafe_ ≠ .safe := by
  cases a <;> decide

/-! ## 2. Contract-loader guard admission (`C04.14.1`, total-or-reject) -/

/-- Kinds of contract clauses that could syntactically carry a `when` guard. -/
inductive ClauseKind where
  /-- Plain `resource_retained_by(P, H)` (parameter, `global`, or nonnull `result`). -/
  | retainedBy
  /-- `resource_retained_by(P, result, nullable)`. -/
  | retainedByNullableResult
  /-- Dotted holder path `resource_retained_by(P, H.FIELD)`. -/
  | retainedByPath
  /-- Retained descriptor `resource_retained_by(fd, H)` with `resource_kind(fd, descriptor)`. -/
  | retainedDescriptor
  /-- Parameter custody mode (`resource_borrowed`, `resource_owned`, `resource_released`, `resource_out`). -/
  | parameterMode
  /-- Result custody mode (`resource_return_none`, `resource_return_owned`, etc.). -/
  | resultMode
  /-- Holder reset (`resource_holder_reset(H)`). -/
  | holderReset
  /-- Any other clause. -/
  | other
  deriving DecidableEq, Repr

/-- Only plain `resource_retained_by` (and its nullable-result form) admits a
    `C04.14.1` guard. Every other clause kind rejects at load time. -/
def admitsRetentionGuard : ClauseKind → Bool
  | .retainedBy => true
  | .retainedByNullableResult => true
  | .retainedByPath => false
  | .retainedDescriptor => false
  | .parameterMode => false
  | .resultMode => false
  | .holderReset => false
  | .other => false

/-- Guard comparison operators (including `ne` to model its rejection). -/
inductive GuardOp where
  | eq
  | lt
  | gt
  | le
  | ge
  | ne
  deriving DecidableEq, Repr

/-- Admitted guard operators (`C04.14.1`): `!=` is rejected. -/
def admitsGuardOp : GuardOp → Bool
  | .ne => false
  | _ => true

/-- Classification of the guard parameter `X` in `when X OP K`. -/
inductive GuardParamKind where
  /-- Integer scalar parameter distinct from `P` and `H`. -/
  | integerDistinct
  /-- Pointer, `bool`, float, `fnptr`, or `va_list`. -/
  | nonInteger
  /-- Same parameter as `P` or `H`. -/
  | sameAsClauseParam
  /-- Unknown parameter name. -/
  | unknownParam
  deriving DecidableEq, Repr

def admitsGuardParam : GuardParamKind → Bool
  | .integerDistinct => true
  | _ => false

/-- `contract_retained_by::guard_partitions`: `K` lies in `[lo, hi]` and
    nontrivially partitions `[lo, hi]`. -/
def guardPartitions (op : GuardOp) (k lo hi : Int) : Bool :=
  decide (lo ≤ k ∧ k ≤ hi) &&
    match op with
    | .eq => decide (lo < hi)
    | .lt | .ge => decide (lo < k)
    | .gt | .le => decide (k < hi)
    | .ne => false

/-- Total-or-reject loader acceptance predicate for a guarded clause. -/
def loaderAcceptsGuardedClause (ck : ClauseKind) (op : GuardOp)
    (pk : GuardParamKind) (k lo hi : Int) : Bool :=
  admitsRetentionGuard ck && admitsGuardOp op && admitsGuardParam pk &&
    guardPartitions op k lo hi

theorem guard_only_on_retained_by (ck : ClauseKind) (op : GuardOp)
    (pk : GuardParamKind) (k lo hi : Int)
    (h : loaderAcceptsGuardedClause ck op pk k lo hi = true) :
    ck = .retainedBy ∨ ck = .retainedByNullableResult := by
  cases ck <;> simp [loaderAcceptsGuardedClause, admitsRetentionGuard] at h ⊢

theorem guard_on_parameter_mode_rejected (op : GuardOp) (pk : GuardParamKind)
    (k lo hi : Int) :
    loaderAcceptsGuardedClause .parameterMode op pk k lo hi = false := by
  rfl

theorem guard_on_result_mode_rejected (op : GuardOp) (pk : GuardParamKind)
    (k lo hi : Int) :
    loaderAcceptsGuardedClause .resultMode op pk k lo hi = false := by
  rfl

theorem guard_on_holder_reset_rejected (op : GuardOp) (pk : GuardParamKind)
    (k lo hi : Int) :
    loaderAcceptsGuardedClause .holderReset op pk k lo hi = false := by
  rfl

theorem guard_on_path_rejected (op : GuardOp) (pk : GuardParamKind)
    (k lo hi : Int) :
    loaderAcceptsGuardedClause .retainedByPath op pk k lo hi = false := by
  rfl

theorem guard_on_descriptor_rejected (op : GuardOp) (pk : GuardParamKind)
    (k lo hi : Int) :
    loaderAcceptsGuardedClause .retainedDescriptor op pk k lo hi = false := by
  rfl

theorem guard_with_ne_rejected (ck : ClauseKind) (pk : GuardParamKind)
    (k lo hi : Int) :
    loaderAcceptsGuardedClause ck .ne pk k lo hi = false := by
  cases ck <;> rfl

theorem guard_on_non_integer_rejected (ck : ClauseKind) (op : GuardOp)
    (k lo hi : Int) :
    loaderAcceptsGuardedClause ck op .nonInteger k lo hi = false := by
  cases ck <;> cases op <;> rfl

theorem guard_on_clause_param_rejected (ck : ClauseKind) (op : GuardOp)
    (k lo hi : Int) :
    loaderAcceptsGuardedClause ck op .sameAsClauseParam k lo hi = false := by
  cases ck <;> cases op <;> rfl

/-! ## 3. Call-site evaluation, in-unit body settlement, and cautious union -/

/-- Call-site actual classification for the guard parameter `X`. -/
inductive ActualKind where
  /-- Structural decimal literal (`C04.5.1`). -/
  | decidedLiteral (v : Int)
  /-- Unshadowed file-scope C enumerator whose value Clang states. -/
  | decidedUnshadowedEnum (v : Int)
  /-- Runtime variable. -/
  | variable
  /-- Out-of-range integer constant (C converts it). -/
  | outOfRange
  /-- Enumerator shadowed by a local or parameter in the caller. -/
  | shadowedEnum
  /-- Any other expression (cast, arithmetic, call, etc.). -/
  | otherExpr
  deriving DecidableEq, Repr

/-- Mirror of `qcore_schemas::retained_by::GuardDecision`. -/
inductive GuardDecision where
  | holds
  | fails
  | undecided
  deriving DecidableEq, Repr

/-- Integer comparison semantics for admitted guard operators. -/
def evalOp : GuardOp → Int → Int → Bool
  | .eq, v, k => v == k
  | .lt, v, k => decide (v < k)
  | .gt, v, k => decide (v > k)
  | .le, v, k => decide (v ≤ k)
  | .ge, v, k => decide (v ≥ k)
  | .ne, _, _ => true

/-- Call-site guard decision (`legacy_retention_guard::decide`). -/
def decideGuard (op : GuardOp) (k lo hi : Int) : ActualKind → GuardDecision
  | .decidedLiteral v | .decidedUnshadowedEnum v =>
    if lo ≤ v ∧ v ≤ hi then
      if evalOp op v k then .holds else .fails
    else
      .undecided
  | .variable | .outOfRange | .shadowedEnum | .otherExpr => .undecided

/-- `RetentionGuard::in_force`: only a decided failure drops the clause. -/
def clauseInForce : GuardDecision → Bool
  | .fails => false
  | .holds | .undecided => true

/-- Outcome of `legacy_retention_guard::settle` in the analysed unit. -/
inductive BodyValidation where
  /-- Callee is declared externally (no C body in this unit). -/
  | externalCallee
  /-- Callee body is in this unit and structurally validated under the guard. -/
  | validatedBody
  /-- Callee body is in this unit and fails structural validation (e.g.
      holder-switched `rd_kafka_confval_set_type`, `goto`, `X` mutated, or
      unguarded retention of `P`). Guard is stripped to cautious unconditional. -/
  | unvalidatedBody
  deriving DecidableEq, Repr

/-- Whether the retention clause is active at a call site after `settle` and
    call-site `decide`. -/
def effectiveRetentionInForce (bv : BodyValidation) (op : GuardOp)
    (k lo hi : Int) (actual : ActualKind) : Bool :=
  match bv with
  | .unvalidatedBody => true
  | .externalCallee | .validatedBody => clauseInForce (decideGuard op k lo hi actual)

theorem only_decided_failure_drops_retention (bv : BodyValidation) (op : GuardOp)
    (k lo hi : Int) (actual : ActualKind)
    (h : effectiveRetentionInForce bv op k lo hi actual = false) :
    bv ≠ .unvalidatedBody ∧ decideGuard op k lo hi actual = .fails := by
  cases bv with
  | unvalidatedBody => simp [effectiveRetentionInForce] at h
  | externalCallee =>
    constructor
    · intro hEq; cases hEq
    · cases hd : decideGuard op k lo hi actual <;>
        simp [effectiveRetentionInForce, hd, clauseInForce] at h ⊢
  | validatedBody =>
    constructor
    · intro hEq; cases hEq
    · cases hd : decideGuard op k lo hi actual <;>
        simp [effectiveRetentionInForce, hd, clauseInForce] at h ⊢

theorem unvalidated_body_forces_cautious_retention (op : GuardOp)
    (k lo hi : Int) (actual : ActualKind) :
    effectiveRetentionInForce .unvalidatedBody op k lo hi actual = true := by
  rfl

theorem undecided_variable_keeps_retention (bv : BodyValidation) (op : GuardOp)
    (k lo hi : Int) :
    effectiveRetentionInForce bv op k lo hi .variable = true := by
  cases bv <;> rfl

theorem shadowed_enum_keeps_retention (bv : BodyValidation) (op : GuardOp)
    (k lo hi : Int) :
    effectiveRetentionInForce bv op k lo hi .shadowedEnum = true := by
  cases bv <;> rfl

theorem out_of_range_keeps_retention (bv : BodyValidation) (op : GuardOp)
    (k lo hi : Int) :
    effectiveRetentionInForce bv op k lo hi .outOfRange = true := by
  cases bv <;> rfl

/-! ## 4. Caller verdict monotonicity and fail-closed safety -/

/-- Caller usage pattern for a retained pointer `P` and holder `H`. -/
inductive CallerAction where
  /-- Caller releases tracked `P` while `H` is still live and unreset. -/
  | releaseWhileHeld
  /-- Holder `H` is caller-supplied (formal) with no outlives proof. -/
  | callerSuppliedHolder
  /-- Holder `H` is a stack frame local `&st` and `P` is freed only after return/reset. -/
  | resetBeforeRelease
  deriving DecidableEq, Repr

/-- Route-G verdict for a call site given whether the retention clause is active. -/
def evaluateCall (retentionActive : Bool) (action : CallerAction) : AnalysisStatus :=
  if retentionActive then
    match action with
    | .releaseWhileHeld => .unknown
    | .callerSuppliedHolder => .unknown
    | .resetBeforeRelease => .safe
  else
    .safe

theorem cautious_monotonicity (active : Bool) (action : CallerAction) :
    statusRank (evaluateCall active action) ≤ statusRank (evaluateCall true action) := by
  cases active <;> cases action <;> decide

theorem release_while_held_never_safe_when_active :
    evaluateCall true .releaseWhileHeld ≠ .safe := by
  decide

theorem caller_holder_never_safe_when_active :
    evaluateCall true .callerSuppliedHolder ≠ .safe := by
  decide

theorem unvalidated_body_never_safe_on_release_while_held (op : GuardOp)
    (k lo hi : Int) (actual : ActualKind) :
    evaluateCall (effectiveRetentionInForce .unvalidatedBody op k lo hi actual)
      .releaseWhileHeld ≠ .safe := by
  rw [unvalidated_body_forces_cautious_retention]
  exact release_while_held_never_safe_when_active

theorem undecided_variable_never_safe_on_release_while_held (bv : BodyValidation)
    (op : GuardOp) (k lo hi : Int) :
    evaluateCall (effectiveRetentionInForce bv op k lo hi .variable)
      .releaseWhileHeld ≠ .safe := by
  rw [undecided_variable_keeps_retention]
  exact release_while_held_never_safe_when_active

theorem shadowed_enum_never_safe_on_release_while_held (bv : BodyValidation)
    (op : GuardOp) (k lo hi : Int) :
    evaluateCall (effectiveRetentionInForce bv op k lo hi .shadowedEnum)
      .releaseWhileHeld ≠ .safe := by
  rw [shadowed_enum_keeps_retention]
  exact release_while_held_never_safe_when_active

/-! ## 5. Cautious widening lattice (discharge note: modes join, resets meet) -/

/-- Holder reset effect of one arm: either the arm resets the holder or it
    does not. Under an undecided guard, resets **meet** (a reset stands only
    when every arm resets). -/
inductive ResetEffect where
  | resets
  | noReset
  deriving DecidableEq, Repr

/-- Cautious meet of holder resets across two arms. -/
def meetReset : ResetEffect → ResetEffect → ResetEffect
  | .resets, .resets => .resets
  | _, _ => .noReset

theorem cautious_reset_meet_never_assumes_reset_when_one_arm_skips (a : ResetEffect) :
    meetReset a .noReset = .noReset ∧ meetReset .noReset a = .noReset := by
  cases a <;> constructor <;> rfl

/-! ## 6. Concrete control vectors matching Rust integration tests -/

/-- `when kind == 2` over `u32` (`[0, 4294967295]`). -/
def u32Max : Int := 4294967295

theorem control_loader_acceptance :
    loaderAcceptsGuardedClause .retainedBy .eq .integerDistinct 2 0 u32Max = true ∧
    loaderAcceptsGuardedClause .parameterMode .eq .integerDistinct 2 0 u32Max = false ∧
    loaderAcceptsGuardedClause .resultMode .eq .integerDistinct 2 0 u32Max = false ∧
    loaderAcceptsGuardedClause .holderReset .eq .integerDistinct 2 0 u32Max = false ∧
    loaderAcceptsGuardedClause .retainedByPath .eq .integerDistinct 2 0 u32Max = false ∧
    loaderAcceptsGuardedClause .retainedDescriptor .eq .integerDistinct 2 0 u32Max = false ∧
    loaderAcceptsGuardedClause .retainedBy .ne .integerDistinct 2 0 u32Max = false ∧
    loaderAcceptsGuardedClause .retainedBy .ge .integerDistinct 0 0 u32Max = false := by
  decide

theorem control_call_site_verdicts :
    -- Decided failure (literal 1 or enum KIND_INT = 0): retention dropped -> Safe.
    evaluateCall (effectiveRetentionInForce .externalCallee .eq 2 0 u32Max (.decidedLiteral 1))
      .releaseWhileHeld = .safe ∧
    evaluateCall (effectiveRetentionInForce .validatedBody .eq 2 0 u32Max (.decidedUnshadowedEnum 0))
      .releaseWhileHeld = .safe ∧
    -- Decided hold (literal 2): reset before free -> Safe; release while held -> Unknown.
    evaluateCall (effectiveRetentionInForce .externalCallee .eq 2 0 u32Max (.decidedLiteral 2))
      .resetBeforeRelease = .safe ∧
    evaluateCall (effectiveRetentionInForce .externalCallee .eq 2 0 u32Max (.decidedLiteral 2))
      .releaseWhileHeld = .unknown ∧
    -- Undecided actuals (variable, shadowed enum, out-of-range -1): cautious -> Unknown.
    evaluateCall (effectiveRetentionInForce .externalCallee .eq 2 0 u32Max .variable)
      .releaseWhileHeld = .unknown ∧
    evaluateCall (effectiveRetentionInForce .externalCallee .eq 2 0 u32Max .shadowedEnum)
      .releaseWhileHeld = .unknown ∧
    evaluateCall (effectiveRetentionInForce .externalCallee .eq 2 0 u32Max (.decidedLiteral (-1)))
      .releaseWhileHeld = .unknown ∧
    -- Unvalidated body (holder-switched / goto): guard stripped -> even literal 1 is Unknown.
    evaluateCall (effectiveRetentionInForce .unvalidatedBody .eq 2 0 u32Max (.decidedLiteral 1))
      .releaseWhileHeld = .unknown := by
  decide

end QCore.GuardedClauseWidening
