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

import QCore.VariadicTailActuals

/-!
# Unmatched declared-tail variadic statements (card CG26-TAIL-UNMATCHED-STATEMENTS)

Conforms the fail-closed boundary of gateway rule 11w's statement fallback
(`crates/qcore-c-gateway/src/legacy_variadics.rs`, `variadic_tail_statement` /
`variadic_tail_lowering`, `statement_call`, and `legacy_elaboration.rs`,
`elaboration_node`).

When an older route refuses a call to a declared-tail variadic callee with the
tail refusal, rule 11w's fallback attempts to match the statement's tokens on
its source line to a **unique** outermost Clang AST node (`selectNode`), extract
a direct call statement (`CallExpr`, single-declarator `DeclStmt` initializer,
or `=` `BinaryOperator` right-hand side) naming that callee (`extractCall`),
verify that every trailing argument has a promoted scalar or pointer type,
has no uncontracted nested call, and is admitted by rule 12g's Clang reading
(`QCore.VariadicTailActuals.read`).

Whenever matching finds zero candidates (e.g. a macro-rewritten `_Generic` or
absent statement index), two or more candidates on the same line (ambiguous
match), an unmodeled statement shape (e.g. a comma expression), a callee
mismatch, a non-promoted trailing argument, an uncontracted call in the tail,
or a refused trailing actual (such as pointer arithmetic or `_Generic`), the
fallback declines and preserves the original fail-closed tail refusal
(`Unknown`, never `Safe`).

When a declared-tail statement matches uniquely and every trailing actual is
admitted, the call is still checked under `borrowed_tail_contract`: any
`borrowed` pointer place that has been released (`live n = false`) yields
`Unsafe` (never `Safe`), while cleanly matched data or live borrowed actuals
certify `Safe`.
-/

namespace QCore.VariadicTailUnmatched

open QCore.VariadicTailActuals

/-- One trailing actual in a matched Clang `CallExpr` node. -/
structure TailArg where
  /-- Whether Clang's promoted argument type is arithmetic, enumeration, or
      pointer (`variadic_tail::promoted_scalar_or_pointer`). -/
  promoted : Bool
  /-- Whether the trailing actual contains an uncontracted nested call. -/
  hasUncontractedCall : Bool
  /-- Abstract expression shape (`QCore.VariadicTailActuals.Expr`). -/
  expr : Expr
  deriving DecidableEq, Repr

/-- The outermost Clang AST node shapes `statement_call` inspects. -/
inductive StmtShape where
  | callExpr (callee : Nat) (tail : List TailArg)
  | declInit (callee : Nat) (tail : List TailArg)
  | assignRhs (callee : Nat) (tail : List TailArg)
  | other
  deriving DecidableEq, Repr

/-- Why rule 11w's statement fallback declines and keeps the fail-closed
    tail refusal. -/
inductive DeclineReason where
  | noTailContract
  | noUniqueNode
  | notStatementCall
  | nonPromotedTail
  | uncontractedTailCall
  | refusedTailActual
  deriving DecidableEq, Repr

/-- Outcome of rule 11w's statement fallback. -/
inductive FallbackOutcome where
  | admitted (readings : List Reading)
  | keepRefusal (reason : DeclineReason)
  deriving DecidableEq, Repr

/-- Three-valued statement verdict for the conformance boundary. -/
inductive Verdict where
  | safe
  | unknown
  | unsafe_
  deriving DecidableEq, Repr

/-- `elaboration_node`'s uniqueness gate: only a singleton match succeeds;
    zero matches or two-or-more matches return `none`. -/
def selectNode {α : Type} : List α → Option α
  | [x] => some x
  | _ => none

/-- `statement_call`: extract the trailing arguments iff the matched node is a
    direct call, single-declarator initializer call, or assignment RHS call to
    `expectedCallee`. -/
def extractCall (expectedCallee : Nat) : StmtShape → Option (List TailArg)
  | .callExpr c tail => if c == expectedCallee then some tail else none
  | .declInit c tail => if c == expectedCallee then some tail else none
  | .assignRhs c tail => if c == expectedCallee then some tail else none
  | .other => none

/-- Whether a `VariadicTailActuals.Reading` is refused. -/
def isRefused : Reading → Bool
  | .refused _ => true
  | _ => false

/-- Rule 11w's statement fallback decision over the candidate Clang AST nodes
    matched on the statement's line. -/
def fallback (hasTailContract : Bool) (borrowedTail : Bool) (expectedCallee : Nat)
    (facts : Facts) (candidates : List StmtShape) : FallbackOutcome :=
  if !hasTailContract then
    .keepRefusal .noTailContract
  else
    match selectNode candidates with
    | none => .keepRefusal .noUniqueNode
    | some shape =>
      match extractCall expectedCallee shape with
      | none => .keepRefusal .notStatementCall
      | some tail =>
        if !tail.all (fun a => a.promoted) then
          .keepRefusal .nonPromotedTail
        else if tail.any (fun a => a.hasUncontractedCall) then
          .keepRefusal .uncontractedTailCall
        else
          let readings := tail.map (fun a => read facts borrowedTail a.expr)
          if readings.any isRefused then
            .keepRefusal .refusedTailActual
          else
            .admitted readings

/-- Whether a single admitted reading satisfies the flow's liveness check:
    `data` demands nothing, while `borrowed n` requires `live n = true`. -/
def readingLive (live : Nat → Bool) : Reading → Bool
  | .data => true
  | .borrowed n => live n
  | .refused _ => false

/-- Statement verdict after rule 11w's fallback and the borrowed-tail flow
    liveness check. -/
def verdict (live : Nat → Bool) : FallbackOutcome → Verdict
  | .keepRefusal _ => .unknown
  | .admitted readings =>
    if readings.all (readingLive live) then .safe else .unsafe_

/-! ## Uniqueness gate (`elaboration_node`) -/

theorem selectNode_nil {α : Type} : selectNode ([] : List α) = none := rfl

theorem selectNode_ambiguous {α : Type} (a b : α) (rest : List α) :
    selectNode (a :: b :: rest) = none := rfl

theorem selectNode_unique {α : Type} (x : α) : selectNode [x] = some x := rfl

theorem selectNode_some_iff {α : Type} (xs : List α) (x : α) :
    selectNode xs = some x ↔ xs = [x] := by
  cases xs with
  | nil => simp [selectNode]
  | cons h t =>
    cases t with
    | nil => simp [selectNode]
    | cons h2 t2 => simp [selectNode]

/-! ## Fail-closed refusal preservation -/

theorem no_tail_contract_keeps_refusal (borrowedTail : Bool) (callee : Nat)
    (facts : Facts) (candidates : List StmtShape) :
    fallback false borrowedTail callee facts candidates = .keepRefusal .noTailContract := by
  simp [fallback]

theorem unmatched_keeps_refusal (borrowedTail : Bool) (callee : Nat) (facts : Facts) :
    fallback true borrowedTail callee facts [] = .keepRefusal .noUniqueNode := by
  simp [fallback, selectNode]

theorem ambiguous_keeps_refusal (borrowedTail : Bool) (callee : Nat) (facts : Facts)
    (a b : StmtShape) (rest : List StmtShape) :
    fallback true borrowedTail callee facts (a :: b :: rest) = .keepRefusal .noUniqueNode := by
  simp [fallback, selectNode]

theorem unmodeled_shape_keeps_refusal (borrowedTail : Bool) (callee : Nat) (facts : Facts) :
    fallback true borrowedTail callee facts [.other] = .keepRefusal .notStatementCall := by
  simp [fallback, selectNode, extractCall]

theorem callee_mismatch_keeps_refusal (borrowedTail : Bool) (expected actual : Nat)
    (facts : Facts) (tail : List TailArg) (hne : actual ≠ expected) :
    fallback true borrowedTail expected facts [.callExpr actual tail] =
      .keepRefusal .notStatementCall := by
  have hbeq : (actual == expected) = false := beq_false_of_ne hne
  simp [fallback, selectNode, extractCall, hbeq]

theorem non_promoted_keeps_refusal (borrowedTail : Bool) (callee : Nat) (facts : Facts)
    (tail : List TailArg) (h : ∃ a ∈ tail, a.promoted = false) :
    fallback true borrowedTail callee facts [.callExpr callee tail] =
      .keepRefusal .nonPromotedTail := by
  rcases h with ⟨a, hmem, hnp⟩
  have hall : tail.all (fun x => x.promoted) = false := by
    rw [List.all_eq_false]
    exact ⟨a, hmem, by simp [hnp]⟩
  simp [fallback, selectNode, extractCall, hall]

theorem uncontracted_tail_call_keeps_refusal (borrowedTail : Bool) (callee : Nat)
    (facts : Facts) (tail : List TailArg)
    (hprom : tail.all (fun x => x.promoted) = true)
    (hunc : ∃ a ∈ tail, a.hasUncontractedCall = true) :
    fallback true borrowedTail callee facts [.callExpr callee tail] =
      .keepRefusal .uncontractedTailCall := by
  rcases hunc with ⟨a, hmem, hu⟩
  have hany : tail.any (fun x => x.hasUncontractedCall) = true := by
    rw [List.any_eq_true]
    exact ⟨a, hmem, hu⟩
  simp [fallback, selectNode, extractCall, hprom, hany]

theorem refused_tail_actual_keeps_refusal (borrowedTail : Bool) (callee : Nat)
    (facts : Facts) (tail : List TailArg)
    (hprom : tail.all (fun x => x.promoted) = true)
    (hcon : tail.any (fun x => x.hasUncontractedCall) = false)
    (href : ∃ a ∈ tail, ∃ r, read facts borrowedTail a.expr = .refused r) :
    fallback true borrowedTail callee facts [.callExpr callee tail] =
      .keepRefusal .refusedTailActual := by
  rcases href with ⟨a, hmem, r, hr⟩
  have hany : (tail.map (fun x => read facts borrowedTail x.expr)).any isRefused = true := by
    rw [List.any_eq_true]
    exact ⟨.refused r, List.mem_map.mpr ⟨a, hmem, hr⟩, rfl⟩
  simp [fallback, selectNode, extractCall, hprom, hcon, hany]

theorem pointer_arithmetic_tail_keeps_refusal (borrowedTail : Bool) (callee : Nat)
    (facts : Facts) (a b : Expr) :
    fallback true borrowedTail callee facts
      [.callExpr callee [{ promoted := true, hasUncontractedCall := false, expr := .binary true a b }]] =
      .keepRefusal .refusedTailActual := by
  have hnot := pointer_arithmetic_is_never_read facts borrowedTail a b
  cases hr : VariadicTailActuals.read facts borrowedTail (.binary true a b) with
  | data => exact absurd hr hnot.1
  | borrowed n => exact absurd hr (hnot.2 n)
  | refused r =>
    simp [fallback, selectNode, extractCall, hr, isRefused]

theorem generic_or_unread_tail_keeps_refusal (borrowedTail : Bool) (callee : Nat)
    (facts : Facts) :
    fallback true borrowedTail callee facts
      [.callExpr callee [{ promoted := true, hasUncontractedCall := false, expr := .other }]] =
      .keepRefusal .refusedTailActual := by
  simp [fallback, selectNode, extractCall, VariadicTailActuals.read, classify, isRefused]

/-! ## Verdict safety and positive certification -/

theorem keepRefusal_is_unknown (live : Nat → Bool) (reason : DeclineReason) :
    verdict live (.keepRefusal reason) = .unknown := rfl

theorem keepRefusal_never_safe (live : Nat → Bool) (reason : DeclineReason) :
    verdict live (.keepRefusal reason) ≠ .safe := by
  simp [verdict]

theorem unmatched_never_safe (borrowedTail : Bool) (callee : Nat) (facts : Facts)
    (live : Nat → Bool) :
    verdict live (fallback true borrowedTail callee facts []) ≠ .safe := by
  rw [unmatched_keeps_refusal]
  exact keepRefusal_never_safe live .noUniqueNode

theorem ambiguous_never_safe (borrowedTail : Bool) (callee : Nat) (facts : Facts)
    (live : Nat → Bool) (a b : StmtShape) (rest : List StmtShape) :
    verdict live (fallback true borrowedTail callee facts (a :: b :: rest)) ≠ .safe := by
  rw [ambiguous_keeps_refusal]
  exact keepRefusal_never_safe live .noUniqueNode

theorem freed_borrowed_tail_never_safe (live : Nat → Bool) (readings : List Reading)
    (n : Nat) (hmem : .borrowed n ∈ readings) (hdead : live n = false) :
    verdict live (.admitted readings) = .unsafe_ := by
  have hall : readings.all (readingLive live) = false := by
    rw [List.all_eq_false]
    exact ⟨.borrowed n, hmem, by simp [readingLive, hdead]⟩
  simp [verdict, hall]

theorem clean_matched_tail_certifies_safe (borrowedTail : Bool) (callee : Nat)
    (facts : Facts) (live : Nat → Bool) (tail : List TailArg)
    (hprom : tail.all (fun x => x.promoted) = true)
    (hcon : tail.any (fun x => x.hasUncontractedCall) = false)
    (hlive : ∀ a ∈ tail, readingLive live (read facts borrowedTail a.expr) = true) :
    verdict live (fallback true borrowedTail callee facts [.callExpr callee tail]) = .safe := by
  have hnotref : (tail.map (fun x => read facts borrowedTail x.expr)).any isRefused = false := by
    rw [List.any_eq_false]
    intro r hr
    rcases List.mem_map.mp hr with ⟨a, hmem, rfl⟩
    have hl := hlive a hmem
    cases hread : read facts borrowedTail a.expr with
    | data => simp [isRefused]
    | borrowed n => simp [isRefused]
    | refused ref => simp [hread, readingLive] at hl
  have hall : (tail.map (fun x => read facts borrowedTail x.expr)).all (readingLive live) = true := by
    rw [List.all_eq_true]
    intro r hr
    rcases List.mem_map.mp hr with ⟨a, hmem, rfl⟩
    exact hlive a hmem
  simp [fallback, selectNode, extractCall, hprom, hcon, hnotref, verdict, hall]

end QCore.VariadicTailUnmatched
