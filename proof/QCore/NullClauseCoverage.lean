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

import QCore.NullDeref

/-!
# Null-clause coverage and translation-unit boundary
(card NULL-CLAUSE-COVERAGE, gateway rules 14o–14p, 14v)

Formalizes the fail-closed conformance boundary for `NULL-CLAUSE-COVERAGE`:
inferred `quant null-deref` clauses do not leave their translation unit, so
calling an external function with no declared null-deref / `nonnull` contract
on a possibly-NULL pointer (e.g., `ext_use(p)` where `p` is nullable) stays
fail-closed, while an in-unit helper or a declared `nonnull` contract enforces
NULL checks on callers.

Corresponds to:
* `crates/qcore-c-gateway/src/null_deref.rs` (`analyze_function`,
  `analyze_on_stack`, `DefinitionSummary`)
* `crates/qcore-c-gateway/src/null_deref/walk.rs` (`Walker::call`: declared
  bounds clauses, in-unit `env.summaries`, and uncontracted `external_calls`
  recording)
* `crates/qcore-c-gateway/src/legacy_c.rs` and
  `crates/qcore-c-gateway/src/legacy_transfer.rs` (uncontracted call refusal
  and `nonnull` releasing / owned-use contract enforcement)

Key invariants proved:
1. **Translation-unit locality of inferred clauses:** an in-unit helper's
   inferred `quant null-deref` clause is visible to callers in the same
   translation unit (`sameUnit = true`) and never leaves its translation unit
   (`sameUnit = false`).
2. **Declared clauses cross translation units:** a declared `quant null-deref`
   or `nonnull` contract enforces a call-site obligation regardless of whether
   the callee is defined in the caller's translation unit.
3. **Fail-closed uncontracted external calls:** in custody, calling an
   uncontracted external function on a pointer stays `Unknown` (never `Safe`);
   in the null-dereference property, calling an uncontracted external function
   never promotes a possibly-NULL actual to non-null and records an
   undischarged `ExternalCallRecord` for cross-unit travel.
4. **Fail-closed unchecked nullable actuals:** passing an unchecked nullable
   pointer (`q_nullable_alloc()`) to a declared `nonnull` releasing or
   owned-use contract stays `Unknown` (non-`Safe`) in custody and
   `Outcome.candidate` (not discharged) in the null-dereference property;
   passing it to a dereferencing in-unit helper likewise stays undischarged.
5. **Positive controls:** guarding `if (!p) return;` refines `p` to
   `nonNull [.tested]` on the surviving arm (and leaves no live site on the
   null arm), certifying `Safe` in custody and `Outcome.proved` (discharged)
   at both declared `nonnull` contracts and in-unit helpers.
6. **Concrete soundness witness:** a nullable allocation can concretely return
   `NULL`, so an unguarded call to a dereferencing callee faults at runtime,
   whereas a guarded call cannot pass `NULL`.
-/

namespace QCore.NullClauseCoverage

open QCore.NullDeref (Nullness Outcome Proof Source check discharged sound)

/-! ## Callee classification and translation-unit obligation visibility -/

/-- Classification of a direct callee from the caller's translation unit. -/
inductive CalleeKind where
  /-- External declaration with no declared null-deref / `nonnull` contract
      and no definition in the caller's translation unit. -/
  | externalUncontracted
  /-- Function defined in a translation unit; `infersNullDeref = true` iff
      every terminating path dereferences the formal before any NULL test. -/
  | inUnitHelper (infersNullDeref : Bool)
  /-- Callee with a declared `quant null-deref` / `nonnull` contract
      (releasing or owned-use). -/
  | declaredNonNull
  /-- Callee with a declared `nullable` contract (e.g., `resource_released(p, nullable)`). -/
  | declaredNullable
  deriving DecidableEq, Repr

/-- Source of a call-site null-deref obligation. -/
inductive ObligationSource where
  | declared
  | inferredInUnit
  deriving DecidableEq, Repr

/-- Whether a call in a translation unit carries a `quant null-deref`
    obligation on its pointer actual, mirroring `Walker::call` in
    `crates/qcore-c-gateway/src/null_deref/walk.rs`:
    * `declaredNonNull` always imposes a `declared` obligation.
    * `inUnitHelper true` imposes an `inferredInUnit` obligation ONLY when
      `sameUnit = true` (inferred clauses do not leave their translation unit).
    * `externalUncontracted`, `inUnitHelper false`, and `declaredNullable`
      impose no in-unit `quant null-deref` obligation. -/
def unitObligation (callee : CalleeKind) (sameUnit : Bool) : Option ObligationSource :=
  match callee with
  | .declaredNonNull => some .declared
  | .inUnitHelper true => if sameUnit then some .inferredInUnit else none
  | .inUnitHelper false => none
  | .externalUncontracted => none
  | .declaredNullable => none

/-! ## Null-property call-site check and external-call recording -/

/-- Record emitted by `Walker::call` (`self.external_calls`) for pointer
    actuals passed to an external function with neither an in-unit definition
    nor a declared clause (rule 14v). -/
structure ExternalCallRecord where
  actualOutcome : Outcome
  deriving DecidableEq, Repr

/-- Outcome of a single call site under `c.null.deref.v1`. -/
structure NullCallResult where
  /-- Call-precondition check outcome when an obligation is in force. -/
  preconditionCheck : Option Outcome
  /-- Recorded external call for cross-unit travel, if uncontracted external. -/
  externalRecord : Option ExternalCallRecord
  /-- Post-call abstract nullness of the local actual pointer. -/
  postActual : Nullness
  deriving DecidableEq, Repr

/-- Post-call nullness of a local actual pointer after a call:
    * When a `call-precondition` check is in force and succeeds or moves the
      question (dominating check), a `nonNull` actual stays `nonNull` and a
      `maybe` actual does NOT silently become `proved` (its check is a
      `candidate` that makes the function non-`Safe`).
    * When NO obligation is in force (e.g., `externalUncontracted`), the call
      never fabricates a non-null proof for the actual: `postActual = actual`. -/
def evalNullCall (callee : CalleeKind) (sameUnit : Bool) (actual : Nullness) :
    NullCallResult :=
  match unitObligation callee sameUnit with
  | some _ =>
    let o := check actual false
    { preconditionCheck := some o
      externalRecord := none
      postActual := actual }
  | none =>
    let ext :=
      match callee with
      | .externalUncontracted => some { actualOutcome := check actual false }
      | _ => none
    { preconditionCheck := none
      externalRecord := ext
      postActual := actual }

/-! ## Custody-layer verdict for a call on a tracked nullable pointer -/

/-- Three-valued custody verdict (`Safe < Unknown < Unsafe`). -/
inductive Verdict where
  | safe
  | unknown
  | unsafe_
  deriving DecidableEq, Repr

/-- Custody verdict join (`Safe < Unknown < Unsafe`). -/
def joinVerdict : Verdict → Verdict → Verdict
  | .unsafe_, _ => .unsafe_
  | _, .unsafe_ => .unsafe_
  | .unknown, _ => .unknown
  | _, .unknown => .unknown
  | .safe, .safe => .safe

/-- Abstract tracked-pointer state from a nullable allocator
    (`q_nullable_alloc()`), either unchecked or refined by `if (!p) return;`. -/
structure AllocPtrState where
  live : Bool
  mayBeNull : Bool
  nullness : Nullness
  deriving DecidableEq, Repr

/-- Initial state returned by `q_nullable_alloc()`. -/
def nullableAllocState : AllocPtrState :=
  { live := true
    mayBeNull := true
    nullness := .maybe [.allocation] }

/-- Surviving arm of `if (!p) return;`: `mayBeNull` cleared, nullness proved
    `.nonNull [.tested]`. -/
def refineNonNullArm (st : AllocPtrState) : AllocPtrState :=
  { st with mayBeNull := false, nullness := .nonNull [.tested] }

/-- Null arm of `if (!p) return;`: no live allocation remains on the return path. -/
def refineNullArm (st : AllocPtrState) : AllocPtrState :=
  { st with live := false, mayBeNull := true, nullness := .null }

/-- Custody verdict for calling `callee` on `st` (assuming proper release on
    exit when the call itself does not release).
    * `externalUncontracted` always refuses fail-closed (`Verdict.unknown`).
    * `declaredNonNull` refuses (`Verdict.unknown`) whenever `st.mayBeNull` is
      true; when `!st.mayBeNull` and `st.live`, it certifies `Verdict.safe`.
    * `declaredNullable` accepts both nullable and non-null live pointers.
    * `inUnitHelper` outside the unit (`sameUnit = false`) behaves as
      uncontracted (`Verdict.unknown`); inside the unit it requires a NULL
      check when `infersNullDeref = true`. -/
def custodyCallVerdict (callee : CalleeKind) (sameUnit : Bool) (st : AllocPtrState) :
    Verdict :=
  match callee with
  | .externalUncontracted => .unknown
  | .declaredNonNull =>
    if st.live && !st.mayBeNull then .safe else .unknown
  | .declaredNullable =>
    if st.live then .safe else .unknown
  | .inUnitHelper infers =>
    if !sameUnit then
      .unknown
    else if infers && st.mayBeNull then
      .unknown
    else if st.live then
      .safe
    else
      .unknown

/-- End-to-end custody verdict for the guarded pattern
    `p = q_nullable_alloc(); if (!p) return; callee(p);`. -/
def guardedCallVerdict (callee : CalleeKind) (sameUnit : Bool) : Verdict :=
  let nullArm := if (refineNullArm nullableAllocState).live then Verdict.unsafe_ else Verdict.safe
  let nonNullArm := custodyCallVerdict callee sameUnit (refineNonNullArm nullableAllocState)
  joinVerdict nullArm nonNullArm

/-! ## Theorems: translation-unit locality and fail-closed negative controls -/

/-- 1. Inferred null-deref clauses never leave their translation unit:
    a caller in another unit (`sameUnit = false`) sees no inferred obligation. -/
theorem inferred_clause_never_leaves_unit (infers : Bool) :
    unitObligation (.inUnitHelper infers) false = none := by
  cases infers <;> rfl

/-- 2. Inside the same translation unit, an in-unit helper that dereferences its
    formal before any test imposes an inferred call-site obligation. -/
theorem in_unit_helper_enforces_obligation :
    unitObligation (.inUnitHelper true) true = some .inferredInUnit := rfl

/-- 3. A declared `quant null-deref` / `nonnull` contract enforces its
    obligation both inside and across translation units. -/
theorem declared_clause_enforces_across_units (sameUnit : Bool) :
    unitObligation .declaredNonNull sameUnit = some .declared := rfl

/-- 4. Calling an uncontracted external function in custody ALWAYS stays
    fail-closed `Unknown` (never `Safe`), regardless of pointer state or unit. -/
theorem uncontracted_external_never_safe_in_custody
    (sameUnit : Bool) (st : AllocPtrState) :
    custodyCallVerdict .externalUncontracted sameUnit st = .unknown := rfl

theorem uncontracted_external_not_safe_even_when_checked (sameUnit : Bool) :
    guardedCallVerdict .externalUncontracted sameUnit = .unknown := rfl

/-- 5. Passing an unchecked nullable allocator pointer to a declared `nonnull`
    contract (releasing or owned-use) stays `Unknown` (never `Safe`) in custody. -/
theorem unchecked_nullable_to_nonnull_contract_is_unknown (sameUnit : Bool) :
    custodyCallVerdict .declaredNonNull sameUnit nullableAllocState = .unknown := rfl

theorem unchecked_nullable_to_nonnull_contract_never_safe (sameUnit : Bool) :
    custodyCallVerdict .declaredNonNull sameUnit nullableAllocState ≠ .safe := by
  cases sameUnit <;> decide

/-- 6. Under `c.null.deref.v1`, passing an unchecked nullable pointer to a
    declared `nonnull` / `quant null-deref` contract yields an undischarged
    `Outcome.candidate`. -/
theorem unchecked_nullable_to_declared_clause_is_candidate (sameUnit : Bool) :
    (evalNullCall .declaredNonNull sameUnit nullableAllocState.nullness).preconditionCheck =
      some .candidate := rfl

theorem unchecked_nullable_to_declared_clause_not_discharged :
    discharged (check nullableAllocState.nullness false) = false := rfl

/-- 7. Under `c.null.deref.v1`, passing an unchecked nullable pointer to an
    in-unit dereferencing helper (`sameUnit = true`) yields an undischarged
    `Outcome.candidate`. -/
theorem unchecked_nullable_to_in_unit_helper_is_candidate :
    (evalNullCall (.inUnitHelper true) true nullableAllocState.nullness).preconditionCheck =
      some .candidate := rfl

/-- 8. Calling an uncontracted external function on a possibly-NULL pointer
    never promotes the pointer to `nonNull` and records an undischarged
    `ExternalCallRecord` (`Outcome.candidate`) for cross-unit travel. -/
theorem uncontracted_external_never_promotes_nullable
    (sameUnit : Bool) (srcs : List Source) :
    (evalNullCall .externalUncontracted sameUnit (.maybe srcs)).postActual = .maybe srcs := rfl

theorem uncontracted_external_records_candidate_for_nullable
    (sameUnit : Bool) (srcs : List Source) :
    (evalNullCall .externalUncontracted sameUnit (.maybe srcs)).externalRecord =
      some { actualOutcome := .candidate } := rfl

theorem uncontracted_external_has_no_fabricated_in_unit_obligation
    (sameUnit : Bool) (actual : Nullness) :
    (evalNullCall .externalUncontracted sameUnit actual).preconditionCheck = none := rfl

/-! ## Theorems: positive controls -/

/-- 9. Guarding `if (!p) return;` before calling a declared `nonnull` contract
    certifies `Safe` in custody. -/
theorem null_checked_nullable_to_nonnull_contract_is_safe (sameUnit : Bool) :
    guardedCallVerdict .declaredNonNull sameUnit = .safe := rfl

/-- 10. Guarding `if (!p) return;` before calling a declared `quant null-deref`
    contract proves (`Outcome.proved`, `discharged = true`) the call-site
    obligation under `c.null.deref.v1`. -/
theorem null_checked_nullable_to_declared_clause_is_proved (sameUnit : Bool) :
    (evalNullCall .declaredNonNull sameUnit (refineNonNullArm nullableAllocState).nullness).preconditionCheck =
      some .proved := rfl

theorem null_checked_nullable_to_declared_clause_is_discharged :
    discharged (check (refineNonNullArm nullableAllocState).nullness false) = true := rfl

/-- 11. Guarding `if (!p) return;` before calling an in-unit dereferencing
    helper (`sameUnit = true`) proves the inferred obligation and certifies
    `Safe` in custody. -/
theorem null_checked_nullable_to_in_unit_helper_is_proved :
    (evalNullCall (.inUnitHelper true) true (refineNonNullArm nullableAllocState).nullness).preconditionCheck =
      some .proved := rfl

theorem null_checked_nullable_to_in_unit_helper_is_safe :
    guardedCallVerdict (.inUnitHelper true) true = .safe := rfl

/-! ## Concrete soundness witness -/

/-- Concrete dereference safety: passing `isNull = true` to a dereferencing
    callee faults; passing `isNull = false` does not. -/
def concreteCallFaults (calleeDerefs : Bool) (isNull : Bool) : Bool :=
  calleeDerefs && isNull

/-- Soundness witness:
    1. A nullable allocation (`nullableAllocState.nullness`) is sound for a
       concrete `NULL` return (`isNull = true`), on which calling a
       dereferencing callee faults (`concreteCallFaults true true = true`).
    2. After a NULL check (`refineNonNullArm nullableAllocState`), any concrete
       value sound for the surviving arm is non-null (`isNull = false`), so
       calling a dereferencing callee cannot fault. -/
theorem concrete_nullable_call_witness :
    sound nullableAllocState.nullness true ∧
    concreteCallFaults true true = true ∧
    ∀ isNull, sound (refineNonNullArm nullableAllocState).nullness isNull →
      concreteCallFaults true isNull = false := by
  refine ⟨trivial, rfl, ?_⟩
  intro isNull h
  simp [refineNonNullArm, sound] at h
  simp [concreteCallFaults, h]

end QCore.NullClauseCoverage
