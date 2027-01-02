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
# Reference-family withdrawal on non-callee breakers (`REFCOUNT-FAMILY-NON-CALLEE-BREAKERS`)

Formalizes the fail-closed boundary for card **REFCOUNT-FAMILY-NON-CALLEE-BREAKERS**
(gateway rules 13b, 13c, 13d; contract specification §C04.17):

1. **Non-callee breakers (`NonCalleeBreaker`)**:
   A declared reference-family member (`keep`, `drop`, or reference-returning
   constructor `new`) whose body is defined in the translation unit is
   structurally validated before its contract stands for callers. Any
   non-callee breaker in the body — inline assembly (`asm`/`__asm__`/`__asm`,
   `asm goto`), structured exception handling, `__attribute__((cleanup(...)))`,
   computed-goto label address (`&&label`), undeclarable non-local exit
   (`setjmp`/`longjmp`/`siglongjmp`/`pthread_exit`), declared
   `resource_non_local_exit()` callee, unmodeled indirect call (`(*fp)(...)`,
   `(expr)(...)`, `arr[i](...)`, `get_fn()(...)`, `p->cb(...)`, `s.cb(...)`),
   or `goto` — invalidates the body check fail-closed.

2. **Fail-closed withdrawal (`settleClause`)**:
   Whenever a reference-family body hits any `NonCalleeBreaker`, rule 13c / 13d
   withdraws the declaration (`ContractStanding.withdrawn`, setting
   `references_withdrawn = true`), regardless of whether the formal parameter
   would otherwise satisfy the structural member-access / return-shape check.

3. **Caller-side fail-closed preservation (`evaluateCaller`)**:
   Every caller invoking a withdrawn reference-family member (`new`, `keep`,
   or `drop`) refuses with `reference-withdrawn` (`Verdict.unknown`, never
   `Verdict.safe`).

4. **Clean validated / extern family certification**:
   When all invoked family members stand (either declared `extern` without a
   local body, or defined locally with a structurally valid body and no
   non-callee breaker), balanced callers certify `Verdict.safe`, while
   unbalanced callers (omitted drop or double drop) remain non-`Safe`
   (`Verdict.provisionalUnsafe`).

Corresponds to:
* `crates/qcore-c-gateway/src/legacy_reference_count.rs` (`has_non_callee_breaker`,
  `validated_with_types`, `settle_clauses`, `reference_operands`)
* `crates/qcore-c-gateway/src/legacy_reference_result.rs` (`validated_with_types`,
  `settle`)
* `crates/qcore-c-gateway/src/reference_count.rs` (`WITHDRAWN`, `RefEvent::Withdrawn`)
* `crates/qcore-c-gateway/tests/refcount_family_non_callee_breakers.rs`
-/

namespace QCore.RefcountFamilyNonCalleeBreakers

/-! ## 1. Non-callee breakers and reference-family clauses -/

/-- Non-callee breakers that prevent structural validation of a reference-family
    body (`legacy_reference_count::has_non_callee_breaker` and `goto`). -/
inductive NonCalleeBreaker where
  /-- Inline assembly (`asm`, `__asm__`, `__asm`, `asm goto`). -/
  | inlineAsm
  /-- Structured exception handling (`__try`/`__except`/`__finally`/`__leave`). -/
  | structuredExceptions
  /-- Scope-exit cleanup attribute (`__attribute__((cleanup(...)))`). -/
  | cleanupAttribute
  /-- GNU label address (`&&label`) for computed goto. -/
  | labelAddress
  /-- Undeclarable C non-local exit / returns-twice (`setjmp`/`longjmp`/`pthread_exit`). -/
  | undeclarableNonLocalExit
  /-- Callee declared `resource_non_local_exit()`. -/
  | declaredNonLocalExit
  /-- Indirect parenthesised, subscripted, or chained call (`(*fp)(...)`, `arr[i](...)`). -/
  | indirectParenthesisedCall
  /-- Indirect member function-pointer call (`p->cb(...)`, `s.cb(...)`). -/
  | indirectMemberCall
  /-- Unstructured jump (`goto`). -/
  | gotoControlFlow
  deriving DecidableEq, Repr

/-- Which member of a reference family is being validated. -/
inductive RefFamilyClause where
  /-- `resource_reference_kept(p)` (rule 13c). -/
  | keep
  /-- `resource_reference_dropped(p)` (rule 13c). -/
  | drop
  /-- `resource_return_owned(...)` + `resource_return_kind(reference)` (rule 13d). -/
  | returnReference
  deriving DecidableEq, Repr

/-- Inputs to the structural body check of a defined reference-family member. -/
structure BodyCheck where
  clause : RefFamilyClause
  /-- Whether the formal/return structural check alone succeeds. -/
  structuralValid : Bool
  /-- Non-callee breaker present in the body, if any. -/
  breaker : Option NonCalleeBreaker
  deriving DecidableEq, Repr

/-- Whether the body contains a non-callee breaker. -/
def hasNonCalleeBreaker (c : BodyCheck) : Bool :=
  c.breaker.isSome

/-- Rule 13c / 13d body validation: no non-callee breaker AND structural check holds. -/
def bodyValidates (c : BodyCheck) : Bool :=
  !hasNonCalleeBreaker c && c.structuralValid

/-! ## 2. Contract standing and settlement -/

/-- Whether a reference-family declaration stands in the unit or was withdrawn. -/
inductive ContractStanding where
  | standing
  | withdrawn
  deriving DecidableEq, Repr

/-- Rule 13c / 13d settlement of a locally defined reference-family body. -/
def settleClause (c : BodyCheck) : ContractStanding :=
  if bodyValidates c then .standing else .withdrawn

/-! ## 3. Caller-side verdicts (§L21.2) -/

/-- Verdict slice relevant to reference-family callers (§L21.2). -/
inductive Verdict where
  | safe
  | unknown
  | provisionalUnsafe
  deriving DecidableEq, Repr

/-- Whether a verdict is non-`Safe`. -/
def Verdict.isNonSafe : Verdict → Bool
  | .safe => false
  | .unknown => true
  | .provisionalUnsafe => true

/-- Representative caller patterns over a reference family `(obj_new, obj_keep, obj_put)`. -/
inductive CallerPattern where
  /-- `p = obj_new(); obj_put(p);` (uses `new` and `drop`). -/
  | acquireAndDrop
  /-- `p = obj_new(); obj_keep(p); obj_put(p); obj_put(p);` (uses `new`, `keep`, `drop`). -/
  | acquireKeepDoubleDrop
  /-- `obj_keep(p); obj_put(p);` on a borrowed formal (uses `keep` and `drop`). -/
  | borrowedKeepAndDrop
  /-- `p = obj_new();` with omitted drop (uses `new`). -/
  | acquireOmittedDrop
  /-- `p = obj_new(); obj_put(p); obj_put(p);` (uses `new` and `drop`). -/
  | acquireDoubleDrop
  deriving DecidableEq, Repr

/-- Whether a caller pattern invokes `obj_new`. -/
def CallerPattern.usesNew : CallerPattern → Bool
  | .acquireAndDrop => true
  | .acquireKeepDoubleDrop => true
  | .borrowedKeepAndDrop => false
  | .acquireOmittedDrop => true
  | .acquireDoubleDrop => true

/-- Whether a caller pattern invokes `obj_keep`. -/
def CallerPattern.usesKeep : CallerPattern → Bool
  | .acquireAndDrop => false
  | .acquireKeepDoubleDrop => true
  | .borrowedKeepAndDrop => true
  | .acquireOmittedDrop => false
  | .acquireDoubleDrop => false

/-- Whether a caller pattern invokes `obj_put`. -/
def CallerPattern.usesDrop : CallerPattern → Bool
  | .acquireAndDrop => true
  | .acquireKeepDoubleDrop => true
  | .borrowedKeepAndDrop => true
  | .acquireOmittedDrop => false
  | .acquireDoubleDrop => true

/-- Caller evaluation given the settled standing of `(new, keep, drop)`.
    Any invoked withdrawn family member refuses fail-closed (`Verdict.unknown`,
    `reference-withdrawn`). -/
def evaluateCaller
    (newStanding keepStanding dropStanding : ContractStanding)
    (pattern : CallerPattern) : Verdict :=
  let refusedByNew := pattern.usesNew && (newStanding == .withdrawn)
  let refusedByKeep := pattern.usesKeep && (keepStanding == .withdrawn)
  let refusedByDrop := pattern.usesDrop && (dropStanding == .withdrawn)
  if refusedByNew || refusedByKeep || refusedByDrop then
    .unknown
  else
    match pattern with
    | .acquireAndDrop => .safe
    | .acquireKeepDoubleDrop => .safe
    | .borrowedKeepAndDrop => .safe
    | .acquireOmittedDrop => .provisionalUnsafe
    | .acquireDoubleDrop => .provisionalUnsafe

/-! ## 4. Fail-closed withdrawal theorems -/

/-- Any non-callee breaker causes `bodyValidates` to return `false`, even if
    the structural formal/return check would otherwise pass. -/
theorem any_breaker_prevents_validation (c : BodyCheck) (b : NonCalleeBreaker)
    (h : c.breaker = some b) :
    bodyValidates c = false := by
  simp [bodyValidates, hasNonCalleeBreaker, h]

/-- Any non-callee breaker withdraws the reference-family declaration. -/
theorem any_breaker_withdraws_family_clause (c : BodyCheck) (b : NonCalleeBreaker)
    (h : c.breaker = some b) :
    settleClause c = .withdrawn := by
  simp [settleClause, any_breaker_prevents_validation c b h]

/-- Inline assembly in a `keep`, `drop`, or `new` body always withdraws the clause. -/
theorem inline_asm_withdraws_all_clauses (cl : RefFamilyClause) (sv : Bool) :
    settleClause { clause := cl, structuralValid := sv, breaker := some .inlineAsm } =
      .withdrawn := by
  exact any_breaker_withdraws_family_clause _ .inlineAsm rfl

/-- Indirect function-pointer calls (parenthesised or member) always withdraw the clause. -/
theorem indirect_call_withdraws_all_clauses (cl : RefFamilyClause) (sv : Bool) :
    settleClause
      { clause := cl, structuralValid := sv, breaker := some .indirectParenthesisedCall } =
        .withdrawn ∧
    settleClause
      { clause := cl, structuralValid := sv, breaker := some .indirectMemberCall } =
        .withdrawn := by
  exact ⟨any_breaker_withdraws_family_clause _ .indirectParenthesisedCall rfl,
         any_breaker_withdraws_family_clause _ .indirectMemberCall rfl⟩

/-- Non-local exits (undeclarable C names or declared `resource_non_local_exit`)
    always withdraw the clause. -/
theorem non_local_exit_withdraws_all_clauses (cl : RefFamilyClause) (sv : Bool) :
    settleClause
      { clause := cl, structuralValid := sv, breaker := some .undeclarableNonLocalExit } =
        .withdrawn ∧
    settleClause
      { clause := cl, structuralValid := sv, breaker := some .declaredNonLocalExit } =
        .withdrawn := by
  exact ⟨any_breaker_withdraws_family_clause _ .undeclarableNonLocalExit rfl,
         any_breaker_withdraws_family_clause _ .declaredNonLocalExit rfl⟩

/-! ## 5. Caller-side fail-closed theorems -/

/-- Whenever `keep` is withdrawn, every caller invoking `keep` evaluates to `Unknown`. -/
theorem withdrawn_keep_caller_always_unknown
    (ns ds : ContractStanding) (p : CallerPattern) (h : p.usesKeep = true) :
    evaluateCaller ns .withdrawn ds p = .unknown := by
  simp [evaluateCaller, h]

/-- Whenever `drop` is withdrawn, every caller invoking `drop` evaluates to `Unknown`. -/
theorem withdrawn_drop_caller_always_unknown
    (ns ks : ContractStanding) (p : CallerPattern) (h : p.usesDrop = true) :
    evaluateCaller ns ks .withdrawn p = .unknown := by
  simp [evaluateCaller, h]

/-- Whenever `new` is withdrawn, every caller invoking `new` evaluates to `Unknown`. -/
theorem withdrawn_new_caller_always_unknown
    (ks ds : ContractStanding) (p : CallerPattern) (h : p.usesNew = true) :
    evaluateCaller .withdrawn ks ds p = .unknown := by
  simp [evaluateCaller, h]

/-- End-to-end soundness: a `keep` body containing any `NonCalleeBreaker`
    withdraws `keep` and prevents any caller invoking `keep` from certifying `Safe`. -/
theorem breaker_in_keep_body_never_certifies_caller_safe
    (ns ds : ContractStanding) (sv : Bool) (b : NonCalleeBreaker)
    (p : CallerPattern) (h : p.usesKeep = true) :
    let ks := settleClause { clause := .keep, structuralValid := sv, breaker := some b }
    evaluateCaller ns ks ds p = .unknown ∧
    (evaluateCaller ns ks ds p).isNonSafe = true := by
  have hw : settleClause { clause := .keep, structuralValid := sv, breaker := some b } =
      .withdrawn := any_breaker_withdraws_family_clause _ b rfl
  simp [hw, evaluateCaller, h, Verdict.isNonSafe]

/-- End-to-end soundness: a `drop` body containing any `NonCalleeBreaker`
    withdraws `drop` and prevents any caller invoking `drop` from certifying `Safe`. -/
theorem breaker_in_drop_body_never_certifies_caller_safe
    (ns ks : ContractStanding) (sv : Bool) (b : NonCalleeBreaker)
    (p : CallerPattern) (h : p.usesDrop = true) :
    let ds := settleClause { clause := .drop, structuralValid := sv, breaker := some b }
    evaluateCaller ns ks ds p = .unknown ∧
    (evaluateCaller ns ks ds p).isNonSafe = true := by
  have hw : settleClause { clause := .drop, structuralValid := sv, breaker := some b } =
      .withdrawn := any_breaker_withdraws_family_clause _ b rfl
  simp [hw, evaluateCaller, h, Verdict.isNonSafe]

/-- End-to-end soundness: a `returnReference` (`new`) body containing any
    `NonCalleeBreaker` withdraws `new` and prevents any caller invoking `new`
    from certifying `Safe`. -/
theorem breaker_in_new_body_never_certifies_caller_safe
    (ks ds : ContractStanding) (sv : Bool) (b : NonCalleeBreaker)
    (p : CallerPattern) (h : p.usesNew = true) :
    let ns := settleClause { clause := .returnReference, structuralValid := sv, breaker := some b }
    evaluateCaller ns ks ds p = .unknown ∧
    (evaluateCaller ns ks ds p).isNonSafe = true := by
  have hw : settleClause
      { clause := .returnReference, structuralValid := sv, breaker := some b } =
      .withdrawn := any_breaker_withdraws_family_clause _ b rfl
  simp [hw, evaluateCaller, h, Verdict.isNonSafe]

/-! ## 6. Clean validated / standing family positive & negative controls -/

/-- A structurally valid body with no non-callee breaker stands. -/
theorem clean_validated_body_stands (cl : RefFamilyClause) :
    settleClause { clause := cl, structuralValid := true, breaker := none } = .standing := by
  rfl

/-- Under a clean standing family (`new`, `keep`, `drop` all standing),
    balanced callers certify `Safe`. -/
theorem clean_standing_family_certifies_balanced_callers_safe :
    evaluateCaller .standing .standing .standing .acquireAndDrop = .safe ∧
    evaluateCaller .standing .standing .standing .acquireKeepDoubleDrop = .safe ∧
    evaluateCaller .standing .standing .standing .borrowedKeepAndDrop = .safe := by
  exact ⟨rfl, rfl, rfl⟩

/-- Under a clean standing family, unbalanced callers (omitted drop or double drop)
    stay strictly non-`Safe` (`provisionalUnsafe`). -/
theorem clean_standing_family_rejects_unbalanced_callers :
    evaluateCaller .standing .standing .standing .acquireOmittedDrop = .provisionalUnsafe ∧
    evaluateCaller .standing .standing .standing .acquireDoubleDrop = .provisionalUnsafe ∧
    (evaluateCaller .standing .standing .standing .acquireOmittedDrop).isNonSafe = true ∧
    (evaluateCaller .standing .standing .standing .acquireDoubleDrop).isNonSafe = true := by
  exact ⟨rfl, rfl, rfl, rfl⟩

end QCore.RefcountFamilyNonCalleeBreakers
