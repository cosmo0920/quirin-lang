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
# Rule 11r(4) `int` + literal-return admission boundary (card `OUT-PARAMETER-ENUM-RESULT-CLASSES`)

Formalizes the fail-closed admission boundary of gateway rule 11r(4)
(`crates/qcore-c-gateway/src/legacy_relational_summary.rs`,
`infer_exit_specific`, `int_result`, `literal_returns`, and
`crates/qcore-c-gateway/src/relational_post.rs`, `integer_constant`).

Rule 11r(4) publishes an exit-specific relational out-parameter summary for a
unit-defined function **only** when:
1. The definition's return type is plain `int` (with at most storage-class
   specifiers `static`, `inline`, `extern`, `__inline`, `__inline__`);
   enumeration return types (`enum tag`, `rd_kafka_resp_err_t`), unsigned
   integers (`unsigned int`), pointer types (`rd_kafka_error_t *`), and all
   other non-`int` types are refused fail-closed.
2. Every `return` statement in the body returns a plain decimal integer literal
   within signed 32-bit `int` range (or a null-comparison boolean return
   desugared to `1`/`0` after the `int` return-type check); enumerator
   identifiers (e.g. `RD_KAFKA_RESP_ERR_NO_ERROR`), local variables (`rc`),
   void returns, and arbitrary expressions are refused fail-closed.
3. The collected literal return values yield at least two distinct exit
   classes, and the per-class contracts do not all collapse to a single uniform
   contract.

When any of these conditions fails, no exit-specific relational summary is
published, and any caller relying on the uncontracted callee stays fail-closed
at `Unknown` (never `Safe`, never `ProvisionalUnsafe`).

This records the fail-closed boundary decision for card
`OUT-PARAMETER-ENUM-RESULT-CLASSES`: enumeration-typed results and enumerator
returns stay refused under rule 11r(4).
-/

namespace QCore.OutParameterEnumResultClasses

/-! ## 1. Return types, return expressions, and admission boundary -/

/-- Return type of a unit-defined C function definition inspected by rule 11r(4). -/
inductive ReturnType where
  /-- Plain `int` (with at most allowed storage-class specifiers). -/
  | int
  /-- Tagged enumeration return type (e.g. `enum status`). -/
  | enumTagged (tag : String)
  /-- Typedef enumeration return type (e.g. `rd_kafka_resp_err_t`). -/
  | enumTypedef (name : String)
  /-- `unsigned int`. -/
  | unsignedInt
  /-- `long` or `long int`. -/
  | longInt
  /-- `short` or `short int`. -/
  | shortInt
  /-- Pointer return type (e.g. `rd_kafka_error_t *` or `void *`). -/
  | pointer
  /-- `void`. -/
  | void
  /-- Any other non-`int` return type spelling. -/
  | other (spelling : String)
  deriving DecidableEq, Repr

/-- Mirrors `legacy_relational_summary::int_result`: admits only plain `int`. -/
def admittedReturnType : ReturnType → Bool
  | .int => true
  | _ => false

/-- Return expression appearing in a `return <expr>;` statement of the body. -/
inductive ReturnExpr where
  /-- Plain decimal integer literal (optionally negated/parenthesised). -/
  | intLiteral (value : Int)
  /-- Enumerator identifier (e.g. `STATUS_OK`, `RD_KAFKA_RESP_ERR_NO_ERROR`). -/
  | enumeratorIdent (name : String)
  /-- Local variable or parameter identifier (e.g. `rc`). -/
  | localVar (name : String)
  /-- Null-comparison boolean return (`p != NULL` or `p == NULL`), desugared to
      `1` and `0` under C11 6.5.9p3 only after `admittedReturnType` succeeds. -/
  | nullCmp (ident : String) (isNe : Bool)
  /-- Bare `return;`. -/
  | voidReturn
  /-- Any other expression (suffixed/hex/octal literal, arithmetic, call, etc.). -/
  | otherExpr
  deriving DecidableEq, Repr

/-- Mirrors `i32::try_from(value)` in `relational_post::integer`. -/
def isPlainInt32 (v : Int) : Bool :=
  decide (-2147483648 ≤ v ∧ v ≤ 2147483647)

/-- Values extracted from a single `return` statement after null-comparison
    desugaring, mirroring `desugar_null_cmp_returns` + `literal_returns`. -/
def extractLiteralValues : ReturnExpr → Option (List Int)
  | .intLiteral v => if isPlainInt32 v then some [v] else none
  | .nullCmp _ _ => some [1, 0]
  | .enumeratorIdent _ => none
  | .localVar _ => none
  | .voidReturn => none
  | .otherExpr => none

/-- Collect literal values across every `return` statement in the body.
    Fails closed (`none`) if any `return` is non-literal. -/
def collectLiteralValues : List ReturnExpr → Option (List Int)
  | [] => some []
  | r :: rs =>
    match extractLiteralValues r, collectLiteralValues rs with
    | some vs, some rest => some (vs ++ rest)
    | _, _ => none

/-- Distinct values in a list (preserving order of first appearance). -/
def distinctValues : List Int → List Int
  | [] => []
  | x :: xs =>
    let rest := distinctValues xs
    if x ∈ rest then rest else x :: rest

/-- Rule 11r(4) requires at least two distinct returned literal values
    (`values.len() >= 2`). -/
def hasAtLeastTwoClasses (vs : List Int) : Bool :=
  decide (2 ≤ (distinctValues vs).length)

/-- Reason rule 11r(4) refused to publish an exit-specific summary. -/
inductive RefusalReason where
  | nonIntReturnType
  | nonLiteralReturnExpr
  | fewerThanTwoClasses
  | uniformClasses
  deriving DecidableEq, Repr

/-- Outcome of rule 11r(4)'s exit-specific admission check. -/
inductive AdmissionResult where
  | admitted (classes : List Int)
  | refused (reason : RefusalReason)
  deriving DecidableEq, Repr

/-- Mirrors `legacy_relational_summary::infer_exit_specific` together with
    `legacy_summary.rs`'s `summary.join().is_none()` publication gate. -/
def admitExitSpecific
    (retTy : ReturnType)
    (returns : List ReturnExpr)
    (classesAgree : Bool) : AdmissionResult :=
  if !admittedReturnType retTy then
    .refused .nonIntReturnType
  else
    match collectLiteralValues returns with
    | none => .refused .nonLiteralReturnExpr
    | some vs =>
      if !hasAtLeastTwoClasses vs then
        .refused .fewerThanTwoClasses
      else if classesAgree then
        .refused .uniformClasses
      else
        .admitted (distinctValues vs)

/-! ## 2. Caller verdict under fail-closed rule 11r(4) -/

/-- Four-value verdict (§L21.2). -/
inductive Verdict where
  | safe
  | pending
  | unknown
  | provisionalUnsafe
  deriving DecidableEq, Repr

/-- Non-`Safe` predicate: every verdict other than `Safe` remains in the
    non-Safe denominator. -/
def Verdict.isNonSafe : Verdict → Bool
  | .safe => false
  | .pending => true
  | .unknown => true
  | .provisionalUnsafe => true

/-- Caller verdict when invoking a unit-defined out-parameter helper whose
    exit-specific summary admission yielded `adm`. When refused, no summary is
    published so the caller stays fail-closed at `Unknown`. -/
def callerVerdict
    (adm : AdmissionResult)
    (callerDischarges : Bool)
    (callerHasViolation : Bool) : Verdict :=
  match adm with
  | .refused _ => .unknown
  | .admitted _ =>
    if callerHasViolation then .provisionalUnsafe
    else if callerDischarges then .safe
    else .unknown

/-! ## 3. Helper lemmas on `collectLiteralValues` -/

theorem collectLiteralValues_none_of_mem_none
    {returns : List ReturnExpr} {r : ReturnExpr}
    (hmem : r ∈ returns) (hnone : extractLiteralValues r = none) :
    collectLiteralValues returns = none := by
  induction returns with
  | nil => cases hmem
  | cons hd tl ih =>
    simp only [List.mem_cons] at hmem
    unfold collectLiteralValues
    rcases hmem with rfl | htl
    · simp [hnone]
    · have htl_none := ih htl
      cases extractLiteralValues hd <;> simp [htl_none]

theorem collectLiteralValues_some_implies_all_some
    {returns : List ReturnExpr} {vs : List Int}
    (h : collectLiteralValues returns = some vs) :
    ∀ r ∈ returns, (extractLiteralValues r).isSome = true := by
  induction returns generalizing vs with
  | nil =>
    intro r hr
    cases hr
  | cons hd tl ih =>
    unfold collectLiteralValues at h
    cases hhd : extractLiteralValues hd with
    | none => simp [hhd] at h
    | some vhd =>
      cases htl : collectLiteralValues tl with
      | none => simp [hhd, htl] at h
      | some vtl =>
        intro r hr
        simp only [List.mem_cons] at hr
        rcases hr with rfl | hmem
        · simp [hhd]
        · exact ih htl r hmem

/-! ## 4. Fail-closed refusal theorems for non-`int` return types -/

theorem non_int_return_type_refused
    (retTy : ReturnType) (hne : retTy ≠ .int)
    (returns : List ReturnExpr) (classesAgree : Bool) :
    admitExitSpecific retTy returns classesAgree = .refused .nonIntReturnType := by
  cases retTy with
  | int => exact absurd rfl hne
  | enumTagged _ => rfl
  | enumTypedef _ => rfl
  | unsignedInt => rfl
  | longInt => rfl
  | shortInt => rfl
  | pointer => rfl
  | void => rfl
  | other _ => rfl

theorem enum_tagged_return_refused
    (tag : String) (returns : List ReturnExpr) (classesAgree : Bool) :
    admitExitSpecific (.enumTagged tag) returns classesAgree =
      .refused .nonIntReturnType := rfl

theorem enum_typedef_return_refused
    (name : String) (returns : List ReturnExpr) (classesAgree : Bool) :
    admitExitSpecific (.enumTypedef name) returns classesAgree =
      .refused .nonIntReturnType := rfl

theorem unsigned_int_return_refused
    (returns : List ReturnExpr) (classesAgree : Bool) :
    admitExitSpecific .unsignedInt returns classesAgree =
      .refused .nonIntReturnType := rfl

theorem pointer_return_refused
    (returns : List ReturnExpr) (classesAgree : Bool) :
    admitExitSpecific .pointer returns classesAgree =
      .refused .nonIntReturnType := rfl

/-! ## 5. Fail-closed refusal theorems for non-literal / enumerator returns -/

theorem enumerator_return_refused_even_for_int
    (returns : List ReturnExpr) (name : String)
    (hmem : .enumeratorIdent name ∈ returns) (classesAgree : Bool) :
    admitExitSpecific .int returns classesAgree = .refused .nonLiteralReturnExpr := by
  unfold admitExitSpecific
  have hnone : collectLiteralValues returns = none :=
    collectLiteralValues_none_of_mem_none hmem rfl
  simp [admittedReturnType, hnone]

theorem local_var_return_refused_even_for_int
    (returns : List ReturnExpr) (name : String)
    (hmem : .localVar name ∈ returns) (classesAgree : Bool) :
    admitExitSpecific .int returns classesAgree = .refused .nonLiteralReturnExpr := by
  unfold admitExitSpecific
  have hnone : collectLiteralValues returns = none :=
    collectLiteralValues_none_of_mem_none hmem rfl
  simp [admittedReturnType, hnone]

theorem void_return_refused_even_for_int
    (returns : List ReturnExpr)
    (hmem : .voidReturn ∈ returns) (classesAgree : Bool) :
    admitExitSpecific .int returns classesAgree = .refused .nonLiteralReturnExpr := by
  unfold admitExitSpecific
  have hnone : collectLiteralValues returns = none :=
    collectLiteralValues_none_of_mem_none hmem rfl
  simp [admittedReturnType, hnone]

theorem out_of_range_literal_refused
    (returns : List ReturnExpr) (v : Int)
    (hmem : .intLiteral v ∈ returns) (hoor : isPlainInt32 v = false)
    (classesAgree : Bool) :
    admitExitSpecific .int returns classesAgree = .refused .nonLiteralReturnExpr := by
  unfold admitExitSpecific
  have hnone : collectLiteralValues returns = none :=
    collectLiteralValues_none_of_mem_none hmem (by simp [extractLiteralValues, hoor])
  simp [admittedReturnType, hnone]

theorem single_literal_return_refused (v : Int) (hv : isPlainInt32 v = true)
    (classesAgree : Bool) :
    admitExitSpecific .int [.intLiteral v] classesAgree =
      .refused .fewerThanTwoClasses := by
  simp [admitExitSpecific, admittedReturnType, collectLiteralValues,
    extractLiteralValues, hv, hasAtLeastTwoClasses, distinctValues]

theorem uniform_classes_refused
    (v1 v2 : Int) (hv1 : isPlainInt32 v1 = true) (hv2 : isPlainInt32 v2 = true)
    (hne : v1 ≠ v2) :
    admitExitSpecific .int [.intLiteral v1, .intLiteral v2] true =
      .refused .uniformClasses := by
  simp [admitExitSpecific, admittedReturnType, collectLiteralValues,
    extractLiteralValues, hv1, hv2, hasAtLeastTwoClasses, distinctValues, hne]

/-! ## 6. Fail-closed caller verdict theorems -/

theorem refused_never_certifies_caller_safe
    (reason : RefusalReason) (callerDischarges callerHasViolation : Bool) :
    callerVerdict (.refused reason) callerDischarges callerHasViolation = .unknown ∧
    (callerVerdict (.refused reason) callerDischarges callerHasViolation).isNonSafe = true := by
  simp [callerVerdict, Verdict.isNonSafe]

theorem enum_callee_caller_never_safe
    (tag : String) (returns : List ReturnExpr) (classesAgree : Bool)
    (callerDischarges callerHasViolation : Bool) :
    callerVerdict (admitExitSpecific (.enumTagged tag) returns classesAgree)
      callerDischarges callerHasViolation = .unknown := by
  rw [enum_tagged_return_refused]
  rfl

theorem enum_typedef_callee_caller_never_safe
    (name : String) (returns : List ReturnExpr) (classesAgree : Bool)
    (callerDischarges callerHasViolation : Bool) :
    callerVerdict (admitExitSpecific (.enumTypedef name) returns classesAgree)
      callerDischarges callerHasViolation = .unknown := by
  rw [enum_typedef_return_refused]
  rfl

theorem enumerator_return_caller_never_safe
    (returns : List ReturnExpr) (name : String)
    (hmem : .enumeratorIdent name ∈ returns) (classesAgree : Bool)
    (callerDischarges callerHasViolation : Bool) :
    callerVerdict (admitExitSpecific .int returns classesAgree)
      callerDischarges callerHasViolation = .unknown := by
  rw [enumerator_return_refused_even_for_int returns name hmem classesAgree]
  rfl

/-! ## 7. Positive admission and soundness inversion theorems -/

theorem int_two_distinct_literals_admitted
    (v1 v2 : Int) (hv1 : isPlainInt32 v1 = true) (hv2 : isPlainInt32 v2 = true)
    (hne : v1 ≠ v2) :
    admitExitSpecific .int [.intLiteral v1, .intLiteral v2] false =
      .admitted [v1, v2] := by
  simp [admitExitSpecific, admittedReturnType, collectLiteralValues,
    extractLiteralValues, hv1, hv2, hasAtLeastTwoClasses, distinctValues, hne]

theorem admitted_discharging_caller_certifies_safe
    (classes : List Int) :
    callerVerdict (.admitted classes) true false = .safe := rfl

theorem admitted_violating_caller_is_provisional_unsafe
    (classes : List Int) (callerDischarges : Bool) :
    callerVerdict (.admitted classes) callerDischarges true = .provisionalUnsafe := rfl

/-- Soundness inversion: any admitted exit-specific summary comes strictly from
    a plain `int` function with at least two distinct non-uniform classes where
    no return statement is an enumerator identifier, local variable, or void
    return. -/
theorem admitted_implies_int_and_no_enumerator_or_var_returns
    (retTy : ReturnType) (returns : List ReturnExpr) (classesAgree : Bool)
    (classes : List Int)
    (hadm : admitExitSpecific retTy returns classesAgree = .admitted classes) :
    retTy = .int ∧
    classesAgree = false ∧
    2 ≤ classes.length ∧
    (∀ name, .enumeratorIdent name ∉ returns) ∧
    (∀ name, .localVar name ∉ returns) ∧
    (.voidReturn ∉ returns) := by
  unfold admitExitSpecific at hadm
  cases retTy with
  | int =>
    simp only [admittedReturnType, Bool.not_true, Bool.false_eq_true, ite_false] at hadm
    cases hcol : collectLiteralValues returns with
    | none => simp [hcol] at hadm
    | some vs =>
      simp only [hcol] at hadm
      by_cases htwo : hasAtLeastTwoClasses vs = true
      · simp only [htwo, Bool.not_true, Bool.false_eq_true, ite_false] at hadm
        cases classesAgree with
        | true => simp at hadm
        | false =>
          simp only [Bool.false_eq_true, ite_false] at hadm
          cases hadm
          have hlen : 2 ≤ (distinctValues vs).length := by
            unfold hasAtLeastTwoClasses at htwo
            exact of_decide_eq_true htwo
          have hall := collectLiteralValues_some_implies_all_some hcol
          refine ⟨rfl, rfl, hlen, ?_, ?_, ?_⟩
          · intro name hmem
            have := hall _ hmem
            simp [extractLiteralValues] at this
          · intro name hmem
            have := hall _ hmem
            simp [extractLiteralValues] at this
          · intro hmem
            have := hall _ hmem
            simp [extractLiteralValues] at this
      · simp [htwo] at hadm
  | enumTagged _ => simp [admittedReturnType] at hadm
  | enumTypedef _ => simp [admittedReturnType] at hadm
  | unsignedInt => simp [admittedReturnType] at hadm
  | longInt => simp [admittedReturnType] at hadm
  | shortInt => simp [admittedReturnType] at hadm
  | pointer => simp [admittedReturnType] at hadm
  | void => simp [admittedReturnType] at hadm
  | other _ => simp [admittedReturnType] at hadm

end QCore.OutParameterEnumResultClasses
