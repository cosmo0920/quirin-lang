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
# Refused call-free operand in a call-bearing condition stays fail-closed
(card `W44-CONDITION-CALL-FREE-OPERAND`)

Formalizes the fail-closed conformance boundary for
`W44-CONDITION-CALL-FREE-OPERAND`: inside a call-bearing short-circuit
controlling expression (`&&`, `||`, `!`, `?:`), every call-free operand must
decide through an admitted call-free route (null/validity test, distinctness
test, neutral scalar expression, typed condition read, typed assignment
operand, or elaborated leaf). If **any** call-free operand is refused by every
route (`Refusal::CallFreeLeafRefused`), the whole condition plan is refused
and never silently dropped — regardless of whether the refused operand appears
left-of-call or right-of-call, in `&&` or `||` — so the enclosing function
stays non-`Safe` (`Unknown` for an otherwise clean function). Conversely, when
every operand (both the modeled call and every call-free operand, such as a
null check or scalar comparison) is admitted, the condition desugars and an
otherwise clean function certifies `Safe`.

Corresponds to:
* `crates/qcore-c-gateway/src/legacy_condition_desugar.rs`
  (`Parser::condition_plan_unguarded`, `Parser::leaf_plan`,
  `Parser::call_free_decision`, `Refusal::CallFreeLeafRefused`)
* `crates/qcore-c-gateway/src/condition_acquisition.rs` (`LeafRoute::CallFree`)
* `crates/qcore-c-gateway/tests/condition_call_free_operand.rs`

Key invariants proved:
1. **Whole-condition admission equivalence:** `conditionAdmitted t = true` if
   and only if every leaf in `leaves t` is admitted (`leafAdmitted op = true`).
2. **Fail-closed negative controls:**
   * Any tree containing a refused call-free leaf (`OperandKind.callFree .refused`)
     is refused (`conditionAdmitted t = false`) and its enclosing analysis
     verdict is never `.safe` (and is exactly `.unknown` on a clean prefix).
   * Concrete short-circuit controls for all four positions — refused
     call-free operand left-of-call and right-of-call in both `&&` and `||` —
     are each refused and yield `.unknown`.
3. **Positive controls:**
   * Admitted null-check (`p != NULL`) or scalar comparison (`flag > 0`)
     beside an admitted modeled call in `&&` or `||` admits the condition and
     certifies `.safe` on a clean prefix.
-/

namespace QCore.ConditionCallFreeOperand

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

theorem joinStatus_safe_unknown :
    joinStatus .safe .unknown = .unknown := rfl

/-! ## 2. Boolean condition trees and call-free operand routes -/

/-- Mirror of the call-free leaf routes consulted by `Parser::leaf_plan`
    (`crates/qcore-c-gateway/src/legacy_condition_desugar.rs`). -/
inductive CallFreeRoute where
  | nullTest
  | distinctTest
  | neutralScalar
  | typedRead
  | typedAssignment
  | elaboratedLeaf
  | refused
  deriving DecidableEq, Repr

/-- Whether a call-free operand route admits the leaf. Only `.refused`
    (`Refusal::CallFreeLeafRefused`) declines. -/
def callFreeRouteAdmitted : CallFreeRoute → Bool
  | .refused => false
  | _ => true

/-- Classification of one leaf operand in a call-bearing condition tree. -/
inductive OperandKind where
  | modeledCall (admitted : Bool)
  | callFree (route : CallFreeRoute)
  deriving DecidableEq, Repr

/-- Outcome of classifying a single leaf operand (`Parser::leaf_plan`). -/
inductive LeafDecision where
  | admitted
  | refusedCallFree
  | refusedCall
  deriving DecidableEq, Repr

/-- Decision for one leaf operand. -/
def decideLeaf : OperandKind → LeafDecision
  | .modeledCall true => .admitted
  | .modeledCall false => .refusedCall
  | .callFree r =>
      if callFreeRouteAdmitted r then .admitted else .refusedCallFree

/-- Boolean admission predicate for one leaf operand. -/
def leafAdmitted (op : OperandKind) : Bool :=
  decideLeaf op == .admitted

theorem leafAdmitted_callFree_refused :
    leafAdmitted (.callFree .refused) = false := rfl

theorem leafAdmitted_modeledCall_true :
    leafAdmitted (.modeledCall true) = true := rfl

theorem leafAdmitted_callFree_iff (r : CallFreeRoute) :
    leafAdmitted (.callFree r) = true ↔ r ≠ .refused := by
  cases r <;> simp [leafAdmitted, decideLeaf, callFreeRouteAdmitted]

/-- Mirror of `Tree` in `crates/qcore-c-gateway/src/legacy_condition_desugar.rs`. -/
inductive CondTree (α : Type) where
  | leaf (op : α)
  | and_ (left right : CondTree α)
  | or_ (left right : CondTree α)
  | not_ (inner : CondTree α)
  | choose_ (cond yes no : CondTree α)
  deriving DecidableEq, Repr

/-- Textual-order leaf collection, mirroring `leaves(&tree, &mut spans)` in
    `legacy_condition_desugar.rs`. -/
def leaves {α : Type} : CondTree α → List α
  | .leaf op => [op]
  | .and_ l r => leaves l ++ leaves r
  | .or_ l r => leaves l ++ leaves r
  | .not_ inner => leaves inner
  | .choose_ c y n => leaves c ++ leaves y ++ leaves n

/-- Fail-closed sequential fold over leaf decisions, mirroring
    `for &(start, end) in &spans { self.leaf_plan(...)?; }`. The first
    refusal short-circuits the whole condition plan. -/
def foldLeafDecisions : List OperandKind → LeafDecision
  | [] => .admitted
  | op :: rest =>
      match decideLeaf op with
      | .admitted => foldLeafDecisions rest
      | refusal => refusal

/-- Whole-condition decision for a controlling expression tree. -/
def decideCondition (t : CondTree OperandKind) : LeafDecision :=
  foldLeafDecisions (leaves t)

/-- Boolean admission predicate for the whole controlling expression. -/
def conditionAdmitted (t : CondTree OperandKind) : Bool :=
  decideCondition t == .admitted

/-! ## 3. Whole-condition admission and fail-closed soundness theorems -/

theorem foldLeafDecisions_admitted_iff (ops : List OperandKind) :
    foldLeafDecisions ops = .admitted ↔ ∀ op ∈ ops, leafAdmitted op = true := by
  induction ops with
  | nil =>
      simp [foldLeafDecisions]
  | cons op rest ih =>
      constructor
      · intro h x hx
        unfold foldLeafDecisions at h
        cases hDec : decideLeaf op with
        | admitted =>
            rw [hDec] at h
            rcases List.mem_cons.mp hx with rfl | hMem
            · simp [leafAdmitted, hDec]
            · exact (ih.mp h) x hMem
        | refusedCallFree =>
            rw [hDec] at h
            cases h
        | refusedCall =>
            rw [hDec] at h
            cases h
      · intro h
        have hHead : leafAdmitted op = true := h op (List.mem_cons_self ..)
        have hDec : decideLeaf op = .admitted := by
          unfold leafAdmitted at hHead
          exact beq_iff_eq.mp hHead
        unfold foldLeafDecisions
        rw [hDec]
        apply ih.mpr
        intro x hx
        exact h x (List.mem_cons_of_mem op hx)

theorem conditionAdmitted_iff_all_leaves_admitted (t : CondTree OperandKind) :
    conditionAdmitted t = true ↔ ∀ op ∈ leaves t, leafAdmitted op = true := by
  unfold conditionAdmitted decideCondition
  rw [beq_iff_eq]
  exact foldLeafDecisions_admitted_iff (leaves t)

theorem refused_call_free_leaf_refuses_condition (t : CondTree OperandKind)
    (hMem : OperandKind.callFree .refused ∈ leaves t) :
    conditionAdmitted t = false := by
  cases hAdm : conditionAdmitted t with
  | false => rfl
  | true =>
      have hAll := (conditionAdmitted_iff_all_leaves_admitted t).mp hAdm
      have hRef := hAll (.callFree .refused) hMem
      simp [leafAdmitted_callFree_refused] at hRef

theorem foldLeafDecisions_append_admitted (xs ys : List OperandKind)
    (hx : foldLeafDecisions xs = .admitted) :
    foldLeafDecisions (xs ++ ys) = foldLeafDecisions ys := by
  induction xs with
  | nil => rfl
  | cons op rest ih =>
      unfold foldLeafDecisions at hx
      cases hDec : decideLeaf op with
      | admitted =>
          rw [hDec] at hx
          simp [foldLeafDecisions, hDec, ih hx]
      | refusedCallFree =>
          rw [hDec] at hx
          cases hx
      | refusedCall =>
          rw [hDec] at hx
          cases hx

/-! ## 4. Enclosing function verdict join (`legacy_c.rs`) -/

/-- Enclosing function verdict after lowering a call-bearing condition:
    an admitted plan discharges cleanly (joining `.safe`), while any refused
    condition emits an unsupported-condition diagnostic (joining `.unknown`). -/
def analyzeCondition (t : CondTree OperandKind)
    (prefixStatus : AnalysisStatus) : AnalysisStatus :=
  if conditionAdmitted t then
    joinStatus prefixStatus .safe
  else
    joinStatus prefixStatus .unknown

theorem verdict_never_safe_when_any_call_free_refused (t : CondTree OperandKind)
    (prefixStatus : AnalysisStatus)
    (hMem : OperandKind.callFree .refused ∈ leaves t) :
    analyzeCondition t prefixStatus ≠ .safe := by
  unfold analyzeCondition
  rw [refused_call_free_leaf_refuses_condition t hMem]
  exact joinStatus_unknown_never_safe prefixStatus

theorem clean_verdict_is_unknown_when_any_call_free_refused (t : CondTree OperandKind)
    (hMem : OperandKind.callFree .refused ∈ leaves t) :
    analyzeCondition t .safe = .unknown := by
  unfold analyzeCondition
  rw [refused_call_free_leaf_refuses_condition t hMem]
  rfl

theorem all_admitted_clean_certifies_safe (t : CondTree OperandKind)
    (hAll : ∀ op ∈ leaves t, leafAdmitted op = true) :
    analyzeCondition t .safe = .safe := by
  unfold analyzeCondition
  rw [(conditionAdmitted_iff_all_leaves_admitted t).mpr hAll]
  rfl

/-! ## 5. Concrete negative and positive short-circuit controls -/

/-- `refused_operand && r_borrow_code(p) == 0` (left-of-call in `&&`). -/
def andLeftRefused : CondTree OperandKind :=
  .and_ (.leaf (.callFree .refused)) (.leaf (.modeledCall true))

/-- `r_borrow_code(p) == 0 && refused_operand` (right-of-call in `&&`). -/
def andRightRefused : CondTree OperandKind :=
  .and_ (.leaf (.modeledCall true)) (.leaf (.callFree .refused))

/-- `refused_operand || r_borrow_code(p) == 0` (left-of-call in `||`). -/
def orLeftRefused : CondTree OperandKind :=
  .or_ (.leaf (.callFree .refused)) (.leaf (.modeledCall true))

/-- `r_borrow_code(p) == 0 || refused_operand` (right-of-call in `||`). -/
def orRightRefused : CondTree OperandKind :=
  .or_ (.leaf (.modeledCall true)) (.leaf (.callFree .refused))

/-- `p != NULL && r_borrow_code(p) == 0` (admitted null-check left-of-call). -/
def andNullCheckPositive : CondTree OperandKind :=
  .and_ (.leaf (.callFree .nullTest)) (.leaf (.modeledCall true))

/-- `flag > 0 && r_borrow_code(p) == 0` (admitted scalar comparison left-of-call). -/
def andScalarLeftPositive : CondTree OperandKind :=
  .and_ (.leaf (.callFree .neutralScalar)) (.leaf (.modeledCall true))

/-- `r_borrow_code(p) == 0 && flag > 0` (admitted scalar comparison right-of-call). -/
def andScalarRightPositive : CondTree OperandKind :=
  .and_ (.leaf (.modeledCall true)) (.leaf (.callFree .neutralScalar))

/-- `flag == 0 || r_borrow_code(p) == 0` (admitted scalar comparison in `||`). -/
def orScalarLeftPositive : CondTree OperandKind :=
  .or_ (.leaf (.callFree .neutralScalar)) (.leaf (.modeledCall true))

theorem and_left_refused_call_free_is_unknown :
    decideCondition andLeftRefused = .refusedCallFree ∧
    analyzeCondition andLeftRefused .safe = .unknown := ⟨rfl, rfl⟩

theorem and_right_refused_call_free_is_unknown :
    decideCondition andRightRefused = .refusedCallFree ∧
    analyzeCondition andRightRefused .safe = .unknown := ⟨rfl, rfl⟩

theorem or_left_refused_call_free_is_unknown :
    decideCondition orLeftRefused = .refusedCallFree ∧
    analyzeCondition orLeftRefused .safe = .unknown := ⟨rfl, rfl⟩

theorem or_right_refused_call_free_is_unknown :
    decideCondition orRightRefused = .refusedCallFree ∧
    analyzeCondition orRightRefused .safe = .unknown := ⟨rfl, rfl⟩

theorem and_null_check_left_of_call_certifies_safe :
    decideCondition andNullCheckPositive = .admitted ∧
    analyzeCondition andNullCheckPositive .safe = .safe := ⟨rfl, rfl⟩

theorem and_scalar_cmp_left_of_call_certifies_safe :
    decideCondition andScalarLeftPositive = .admitted ∧
    analyzeCondition andScalarLeftPositive .safe = .safe := ⟨rfl, rfl⟩

theorem and_scalar_cmp_right_of_call_certifies_safe :
    decideCondition andScalarRightPositive = .admitted ∧
    analyzeCondition andScalarRightPositive .safe = .safe := ⟨rfl, rfl⟩

theorem or_scalar_cmp_left_of_call_certifies_safe :
    decideCondition orScalarLeftPositive = .admitted ∧
    analyzeCondition orScalarLeftPositive .safe = .safe := ⟨rfl, rfl⟩

/-- End-to-end conformance witness combining all four fail-closed negative
    positions (`&&`/`||` × left/right) and all four admitted positive controls. -/
theorem concrete_condition_call_free_operand_witness :
    analyzeCondition andLeftRefused .safe = .unknown ∧
    analyzeCondition andRightRefused .safe = .unknown ∧
    analyzeCondition orLeftRefused .safe = .unknown ∧
    analyzeCondition orRightRefused .safe = .unknown ∧
    analyzeCondition andNullCheckPositive .safe = .safe ∧
    analyzeCondition andScalarLeftPositive .safe = .safe ∧
    analyzeCondition andScalarRightPositive .safe = .safe ∧
    analyzeCondition orScalarLeftPositive .safe = .safe :=
  ⟨rfl, rfl, rfl, rfl, rfl, rfl, rfl, rfl⟩

end QCore.ConditionCallFreeOperand
