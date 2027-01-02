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
# Non-identifier callee expression forms (card `W45-CALLEE-EXPRESSION-FORMS`)

Formalizes the fail-closed conformance boundary for
`W45-CALLEE-EXPRESSION-FORMS`: any call whose callee expression is NOT a plain
identifier — parenthesised dereference `(*fp)(p)`, conditional callee
`(c ? a : b)(p)`, call-returned callee `get_fn()(p)`, cast callee
`((int (*)(void *))fp)(p)`, array-subscript callee `fns[i](p)`, or comma callee
`(c, f)(p)` — stays refused fail-closed (`Unknown`, never `Safe`) across
statement, condition, and return positions, while a direct plain-name call
`r_borrow_code(p)` to a contracted function certifies `Safe`.

Corresponds to:
* `crates/qcore-c-gateway/src/legacy_parenthesised_callee.rs` (`opaque_call`,
  `is_opaque_call_operator`, `Parser::opaque_callee`,
  `Parser::refuse_opaque_call`, `REFUSAL`)
* `crates/qcore-c-gateway/src/legacy_classify.rs` (statement and condition
  hooks calling `refuse_opaque_call` and `opaque_callee`)
* `crates/qcore-c-gateway/src/legacy_condition_routes.rs` and
  `crates/qcore-c-gateway/src/legacy_return_routes.rs` (condition and return
  expression guards calling `opaque_callee`)

Key invariants proved:
1. **Opaque callee classification:** every non-identifier callee form
   (`parenDeref`, `conditional`, `callReturned`, `castCallee`,
   `arraySubscript`, `commaCallee`) satisfies `isOpaqueCallee = true`, whereas
   `plainName` satisfies `isOpaqueCallee = false`.
2. **Statement guard (`refuseOpaqueCall`):** replacing any non-refusal
   instruction (including `noOp` or a contract call) with `unknownRefusal`
   whenever `isOpaqueCallee = true`, while preserving existing `unknownRefusal`
   instructions and leaving `plainName` calls unchanged.
3. **Position-uniform fail-closed verdicts:** every non-identifier callee form
   yields `Verdict.unknown` (never `Verdict.safe`) in statement, condition, and
   return positions, including when embedded alongside `q_alloc()` / `q_free()`.
4. **Positive control:** a direct plain-name call to a contracted function
   (`r_borrow_code(p)`) certifies `Verdict.safe` in statement, condition, and
   return positions and preserves a `Safe` program verdict alongside
   `q_alloc()` / `q_free()`.
-/

namespace QCore.CalleeExpressionForms

/-! ## 1. Callee expression forms and call positions -/

/-- Syntactic forms of a C call's callee expression after parenthesised-name
    normalisation (`legacy_parenthesised_callee.rs`). -/
inductive CalleeExpr where
  /-- Direct plain identifier: `r_borrow_code(p)`. -/
  | plainName (id : Nat)
  /-- Parenthesised dereference: `(*fp)(p)`. -/
  | parenDeref (fp : Nat)
  /-- Conditional callee: `(c ? a : b)(p)`. -/
  | conditional (left right : CalleeExpr)
  /-- Call-returned callee: `get_fn()(p)`. -/
  | callReturned (getter : Nat)
  /-- Cast callee: `((int (*)(void *))fp)(p)`. -/
  | castCallee (inner : CalleeExpr)
  /-- Array-subscript callee: `fns[i](p)`. -/
  | arraySubscript (arr idx : Nat)
  /-- Comma callee: `(c, f)(p)`. -/
  | commaCallee (lhs : Nat) (rhs : CalleeExpr)
  deriving DecidableEq, Repr

/-- Syntactic positions where a call expression may appear in a C function. -/
inductive CallPosition where
  | statement
  | condition
  | returnExpr
  deriving DecidableEq, Repr

/-- Whether a callee expression is a plain identifier (`NAME (`). -/
def isPlainName : CalleeExpr → Bool
  | .plainName _ => true
  | _ => false

/-- Mirror of `legacy_parenthesised_callee::opaque_call` / `Parser::opaque_callee`:
    true for every callee expression that is not a plain identifier. -/
def isOpaqueCallee (e : CalleeExpr) : Bool :=
  !isPlainName e

theorem plainName_not_opaque (id : Nat) :
    isOpaqueCallee (.plainName id) = false := rfl

theorem parenDeref_is_opaque (fp : Nat) :
    isOpaqueCallee (.parenDeref fp) = true := rfl

theorem conditional_is_opaque (l r : CalleeExpr) :
    isOpaqueCallee (.conditional l r) = true := rfl

theorem callReturned_is_opaque (getter : Nat) :
    isOpaqueCallee (.callReturned getter) = true := rfl

theorem castCallee_is_opaque (inner : CalleeExpr) :
    isOpaqueCallee (.castCallee inner) = true := rfl

theorem arraySubscript_is_opaque (arr idx : Nat) :
    isOpaqueCallee (.arraySubscript arr idx) = true := rfl

theorem commaCallee_is_opaque (lhs : Nat) (rhs : CalleeExpr) :
    isOpaqueCallee (.commaCallee lhs rhs) = true := rfl

theorem opaque_iff_not_plainName (e : CalleeExpr) :
    isOpaqueCallee e = true ↔ isPlainName e = false := by
  cases e <;> simp [isOpaqueCallee, isPlainName]

/-! ## 2. Statement guard (`Parser::refuse_opaque_call`) -/

/-- Abstract statement lowering seen by `Parser::refuse_opaque_call`. -/
inductive Instruction where
  | contractCall (id : Nat)
  | noOp
  | unknownRefusal
  deriving DecidableEq, Repr

/-- Mirror of `Parser::refuse_opaque_call`: an admission for an opaque callee
    is replaced by `unknownRefusal`; an existing refusal stays refused; a plain
    name call is left unchanged. -/
def refuseOpaqueCall (e : CalleeExpr) (inst : Instruction) : Instruction :=
  match inst with
  | .unknownRefusal => .unknownRefusal
  | _ => if isOpaqueCallee e then .unknownRefusal else inst

theorem refuseOpaqueCall_preserves_unknown (e : CalleeExpr) :
    refuseOpaqueCall e .unknownRefusal = .unknownRefusal := rfl

theorem refuseOpaqueCall_preserves_plainName (id : Nat) (inst : Instruction) :
    refuseOpaqueCall (.plainName id) inst = inst := by
  cases inst <;> rfl

theorem refuseOpaqueCall_refuses_opaque (e : CalleeExpr) (inst : Instruction)
    (h : isOpaqueCallee e = true) :
    refuseOpaqueCall e inst = .unknownRefusal := by
  cases inst <;> simp [refuseOpaqueCall, h]

theorem refuseOpaqueCall_never_admits_noOp_for_opaque (e : CalleeExpr)
    (h : isOpaqueCallee e = true) :
    refuseOpaqueCall e .noOp ≠ .noOp := by
  rw [refuseOpaqueCall_refuses_opaque e .noOp h]
  decide

/-! ## 3. Four-valued verdict lattice (`Safe < Pending < Unknown < Unsafe`) -/

/-- Four-valued verdict lattice (`§L21.2`). -/
inductive Verdict where
  | safe
  | pending
  | unknown
  | unsafe_
  deriving DecidableEq, Repr

/-- Lattice rank: `Safe < Pending < Unknown < Unsafe`. -/
def verdictRank : Verdict → Nat
  | .safe => 0
  | .pending => 1
  | .unknown => 2
  | .unsafe_ => 3

/-- Lattice join of two verdicts. -/
def joinVerdict (a b : Verdict) : Verdict :=
  if verdictRank a ≥ verdictRank b then a else b

theorem joinVerdict_unknown_left (v : Verdict) :
    joinVerdict .unknown v ≠ .safe := by
  cases v <;> decide

theorem joinVerdict_unknown_right (v : Verdict) :
    joinVerdict v .unknown ≠ .safe := by
  cases v <;> decide

theorem joinVerdict_safe_safe :
    joinVerdict .safe .safe = .safe := rfl

/-! ## 4. Position-uniform call classification and program verdicts -/

/-- Verdict of a call expression in `pos` given a predicate `contracted` on
    plain callee identifiers. Any non-identifier callee refuses fail-closed
    (`Verdict.unknown`) regardless of `pos`; a plain identifier certifies
    `Verdict.safe` only when contracted. -/
def classifyCall (_pos : CallPosition) (e : CalleeExpr) (contracted : Nat → Bool) : Verdict :=
  if isOpaqueCallee e then
    .unknown
  else
    match e with
    | .plainName id => if contracted id then .safe else .unknown
    | _ => .unknown

/-- Program verdict when a call appears alongside balanced `q_alloc()` /
    `q_free()` (whose own custody obligations discharge to `Verdict.safe`). -/
def programVerdict (pos : CallPosition) (e : CalleeExpr) (contracted : Nat → Bool) : Verdict :=
  joinVerdict .safe (classifyCall pos e contracted)

theorem opaque_callee_is_unknown_in_every_position
    (pos : CallPosition) (e : CalleeExpr) (contracted : Nat → Bool)
    (h : isOpaqueCallee e = true) :
    classifyCall pos e contracted = .unknown := by
  simp [classifyCall, h]

theorem opaque_callee_never_safe_in_every_position
    (pos : CallPosition) (e : CalleeExpr) (contracted : Nat → Bool)
    (h : isOpaqueCallee e = true) :
    classifyCall pos e contracted ≠ .safe := by
  rw [opaque_callee_is_unknown_in_every_position pos e contracted h]
  decide

theorem parenDeref_unknown_all_positions (pos : CallPosition) (fp : Nat)
    (contracted : Nat → Bool) :
    classifyCall pos (.parenDeref fp) contracted = .unknown :=
  opaque_callee_is_unknown_in_every_position pos (.parenDeref fp) contracted rfl

theorem conditional_unknown_all_positions (pos : CallPosition) (l r : CalleeExpr)
    (contracted : Nat → Bool) :
    classifyCall pos (.conditional l r) contracted = .unknown :=
  opaque_callee_is_unknown_in_every_position pos (.conditional l r) contracted rfl

theorem callReturned_unknown_all_positions (pos : CallPosition) (getter : Nat)
    (contracted : Nat → Bool) :
    classifyCall pos (.callReturned getter) contracted = .unknown :=
  opaque_callee_is_unknown_in_every_position pos (.callReturned getter) contracted rfl

theorem castCallee_unknown_all_positions (pos : CallPosition) (inner : CalleeExpr)
    (contracted : Nat → Bool) :
    classifyCall pos (.castCallee inner) contracted = .unknown :=
  opaque_callee_is_unknown_in_every_position pos (.castCallee inner) contracted rfl

theorem arraySubscript_unknown_all_positions (pos : CallPosition) (arr idx : Nat)
    (contracted : Nat → Bool) :
    classifyCall pos (.arraySubscript arr idx) contracted = .unknown :=
  opaque_callee_is_unknown_in_every_position pos (.arraySubscript arr idx) contracted rfl

theorem commaCallee_unknown_all_positions (pos : CallPosition) (lhs : Nat) (rhs : CalleeExpr)
    (contracted : Nat → Bool) :
    classifyCall pos (.commaCallee lhs rhs) contracted = .unknown :=
  opaque_callee_is_unknown_in_every_position pos (.commaCallee lhs rhs) contracted rfl

theorem uncontracted_plainName_is_unknown (pos : CallPosition) (id : Nat)
    (contracted : Nat → Bool) (h : contracted id = false) :
    classifyCall pos (.plainName id) contracted = .unknown := by
  simp [classifyCall, isOpaqueCallee, isPlainName, h]

theorem direct_contracted_plainName_certifies_safe (pos : CallPosition) (id : Nat)
    (contracted : Nat → Bool) (h : contracted id = true) :
    classifyCall pos (.plainName id) contracted = .safe := by
  simp [classifyCall, isOpaqueCallee, isPlainName, h]

theorem program_with_opaque_call_never_safe (pos : CallPosition) (e : CalleeExpr)
    (contracted : Nat → Bool) (h : isOpaqueCallee e = true) :
    programVerdict pos e contracted ≠ .safe := by
  unfold programVerdict
  rw [opaque_callee_is_unknown_in_every_position pos e contracted h]
  exact joinVerdict_unknown_right .safe

theorem program_with_direct_contracted_call_certifies_safe (pos : CallPosition) (id : Nat)
    (contracted : Nat → Bool) (h : contracted id = true) :
    programVerdict pos (.plainName id) contracted = .safe := by
  unfold programVerdict
  rw [direct_contracted_plainName_certifies_safe pos id contracted h]
  exact joinVerdict_safe_safe

/-! ## 5. Concrete conformance witness -/

/-- Concrete witness exercising every negative fail-closed callee form across
    statement, condition, and return positions alongside the positive plain-name
    control (`r_borrow_code`, id 1). -/
theorem concrete_callee_expression_forms_witness :
    let contracted := fun id => id == 1
    let borrow := CalleeExpr.plainName 1
    programVerdict .statement (.parenDeref 2) contracted = .unknown ∧
    programVerdict .condition (.parenDeref 2) contracted = .unknown ∧
    programVerdict .returnExpr (.parenDeref 2) contracted = .unknown ∧
    programVerdict .statement (.conditional borrow borrow) contracted = .unknown ∧
    programVerdict .condition (.conditional borrow borrow) contracted = .unknown ∧
    programVerdict .returnExpr (.conditional borrow borrow) contracted = .unknown ∧
    programVerdict .statement (.callReturned 3) contracted = .unknown ∧
    programVerdict .condition (.callReturned 3) contracted = .unknown ∧
    programVerdict .returnExpr (.callReturned 3) contracted = .unknown ∧
    programVerdict .statement (.castCallee (.parenDeref 2)) contracted = .unknown ∧
    programVerdict .condition (.castCallee (.parenDeref 2)) contracted = .unknown ∧
    programVerdict .returnExpr (.castCallee (.parenDeref 2)) contracted = .unknown ∧
    programVerdict .statement (.arraySubscript 4 0) contracted = .unknown ∧
    programVerdict .condition (.arraySubscript 4 0) contracted = .unknown ∧
    programVerdict .returnExpr (.arraySubscript 4 0) contracted = .unknown ∧
    programVerdict .statement borrow contracted = .safe ∧
    programVerdict .condition borrow contracted = .safe ∧
    programVerdict .returnExpr borrow contracted = .safe := by
  decide

end QCore.CalleeExpressionForms
