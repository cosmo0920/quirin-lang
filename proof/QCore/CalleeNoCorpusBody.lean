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
# Bodyless external callees stay fail-closed unless explicitly declared
(card `W44-CALLEE-NO-CORPUS-BODY`)

Formalizes the fail-closed conformance boundary for
`W44-CALLEE-NO-CORPUS-BODY`: a callee with no definition body in the calling
translation unit or in any pinned corpus unit (an `extern` prototype-only
declaration) can never receive a derived `InferredValidated` custody summary
and can be decided **only** by an explicit `.qv` resource contract.

Without an explicit declared `.qv` contract, calling a bodyless external callee
— regardless of return type (`void`, scalar, or pointer), regardless of call
position (statement, controlling condition, or `return`), and regardless of
whether the caller holds tracked allocations — must stay refused
(`AnalysisStatus.unknown`, never `.safe`). Adding an explicit `.qv` contract
for that same bodyless external callee admits the call in statement, condition,
and admissible `return` positions and certifies `.safe` in an otherwise clean
function.

Corresponds to:
* `crates/qcore-c-gateway/src/legacy_summary.rs` (`derive_custody_summaries`)
* `crates/qcore-c-gateway/src/legacy_callee_scope.rs`
* `crates/qcore-c-gateway/src/legacy_classify.rs` (`classify_simple`)
* `crates/qcore-c-gateway/src/legacy_condition_routes.rs`
  (`supported_expression`, `condition_call_instruction`)
* `crates/qcore-c-gateway/src/legacy_condition_leaf_reads.rs`
* `crates/qcore-c-gateway/src/legacy_return_routes.rs`
  (`return_call_instruction`)
* `crates/qcore-c-gateway/src/neutral_position.rs`
* `crates/qcore-c-gateway/tests/callee_no_corpus_body.rs`

Key invariants proved:
1. **No summary without a body:**
   `deriveSummary .noCorpusBody candidate = none` — a prototype-only external
   callee can never publish a derived custody summary.
2. **Declaration-only standing for bodyless callees:**
   `effectiveContract .noCorpusBody declared candidate = declared`, so when
   `declared = none`, no contract is in force regardless of any hypothetical
   summary candidate.
3. **Fail-closed across every return kind and call position:**
   an undeclared bodyless external callee (returning `void`, scalar, or
   pointer; in statement, condition, or return position) is never admitted by
   `classifyCall`, always contributes `.unknown`, and no enclosing function can
   certify `.safe` (with or without tracked allocations in the caller).
4. **Explicit `.qv` declaration admission (positive boundary):**
   attaching an explicit `.qv` contract to the same bodyless external callee
   admits statement calls, all-`Borrowed`/`None` condition calls, and `None`/
   `Owned` return-position calls, certifying `.safe` in an otherwise clean
   function.
5. **Declared contract precedence and return-mode discipline:**
   an explicit `.qv` contract governs call sites even when no body exists, and
   non-fresh return modes (`derived`, `reallocated`) stay refused in ordinary
   `return` position.
-/

namespace QCore.CalleeNoCorpusBody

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

/-! ## 2. Body presence, return kinds, call positions, and contracts -/

/-- Whether a callee has a definition body in the calling translation unit
    (or any pinned corpus unit) eligible for summary derivation. -/
inductive BodyPresence where
  /-- Prototype-only `extern` declaration with no definition body in any pinned
      unit (`find_function_body = none`). -/
  | noCorpusBody
  /-- Internal-linkage definition body present in the calling translation unit
      and eligible for validated summary derivation. -/
  | definedInUnit
  deriving DecidableEq, Repr

/-- Return type category of the external callee. -/
inductive ReturnKind where
  | void_
  | scalar
  | pointer
  deriving DecidableEq, Repr

/-- Syntactic call position within the caller. -/
inductive CallPosition where
  | statement
  | condition
  | return_
  deriving DecidableEq, Repr

/-- Mirror of `ResourceParameterMode`. -/
inductive ParamMode where
  | borrowed
  | owned
  | consumed
  | released
  | out_
  | stored
  | removed
  deriving DecidableEq, Repr

/-- Mirror of `ResourceReturnMode`. -/
inductive ReturnMode where
  | none_
  | owned
  | derived
  | reallocated
  deriving DecidableEq, Repr

/-- Custody contract for a callee (either from an explicit `.qv` declaration
    or from a validated local summary). -/
structure CalleeContract where
  params : List ParamMode
  returnMode : ReturnMode
  deriving DecidableEq, Repr

/-- Whether every parameter in `params` is `Borrowed`. -/
def allBorrowed (params : List ParamMode) : Bool :=
  params.all (fun m => decide (m = .borrowed))

/-- Whether a contract is admissible in a controlling condition
    (all parameters `Borrowed`, result `None`, matching `neutral_position` F1
    and `condition_call_instruction` for neutral scalar/flag predicates). -/
def conditionAdmissible (c : CalleeContract) : Bool :=
  allBorrowed c.params && decide (c.returnMode = .none_)

/-- Whether a contract's return mode is admissible in an ordinary `return`
    position (`legacy_return_call.rs`: `None` and `Owned` only; `Derived` and
    `Reallocated` are refused on ordinary CFGs). -/
def ordinaryReturnAdmissible (c : CalleeContract) : Bool :=
  match c.returnMode with
  | .none_ => true
  | .owned => true
  | .derived => false
  | .reallocated => false

/-! ## 3. Summary derivation and effective contract resolution -/

/-- Mirror of `derive_custody_summaries`: a callee with no definition body in
    the unit (`noCorpusBody`) can never publish a derived summary. -/
def deriveSummary (body : BodyPresence) (validated : Option CalleeContract) :
    Option CalleeContract :=
  match body with
  | .noCorpusBody => none
  | .definedInUnit => validated

/-- Mirror of `CustodyDerivation::environment`: declared `.qv` contracts take
    precedence over derived summaries; bodyless callees fall back to `none`. -/
def effectiveContract
    (body : BodyPresence)
    (declared : Option CalleeContract)
    (validated : Option CalleeContract) : Option CalleeContract :=
  match declared with
  | some c => some c
  | none => deriveSummary body validated

theorem noCorpusBody_never_derives_summary (validated : Option CalleeContract) :
    deriveSummary .noCorpusBody validated = none := rfl

theorem effectiveContract_noCorpusBody_eq_declared
    (declared validated : Option CalleeContract) :
    effectiveContract .noCorpusBody declared validated = declared := by
  cases declared <;> rfl

theorem effectiveContract_noCorpusBody_undeclared_none
    (validated : Option CalleeContract) :
    effectiveContract .noCorpusBody none validated = none := rfl

theorem effectiveContract_declared_precedence
    (body : BodyPresence) (c : CalleeContract) (validated : Option CalleeContract) :
    effectiveContract body (some c) validated = some c := rfl

/-! ## 4. Call-site classification and function verdict -/

/-- Classification outcome for a direct call site. -/
inductive CallDecision where
  /-- Call admitted under an explicit `.qv` contract or validated summary. -/
  | admittedContractCall (contract : CalleeContract)
  /-- Fail-closed refusal: callee has no contract in force. -/
  | refusedUncontracted (pos : CallPosition)
  /-- Fail-closed refusal: contract exists, but its mode is not admissible
      at this syntactic position (e.g., `derived`/`reallocated` in ordinary
      `return` position, or effectful call in an unmodeled condition). -/
  | refusedPosition (pos : CallPosition)
  deriving DecidableEq, Repr

/-- Classify a direct call site given body presence, return kind, call
    position, explicit `.qv` declaration, and any local summary candidate. -/
def classifyCall
    (body : BodyPresence)
    (_ret : ReturnKind)
    (pos : CallPosition)
    (declared : Option CalleeContract)
    (validated : Option CalleeContract) : CallDecision :=
  match effectiveContract body declared validated with
  | none => .refusedUncontracted pos
  | some c =>
      match pos with
      | .statement => .admittedContractCall c
      | .condition =>
          if conditionAdmissible c then .admittedContractCall c
          else .refusedPosition .condition
      | .return_ =>
          if ordinaryReturnAdmissible c then .admittedContractCall c
          else .refusedPosition .return_

/-- Verdict contribution of a single call-site decision. -/
def decisionStatus : CallDecision → AnalysisStatus
  | .admittedContractCall _ => .safe
  | .refusedUncontracted _ => .unknown
  | .refusedPosition _ => .unknown

/-- Whole-function verdict when joining the caller's prior status with a call
    decision. `hasTrackedAlloc` records whether the caller holds live tracked
    allocations across the call; fail-closed refusal holds in both cases. -/
def functionVerdict
    (prior : AnalysisStatus)
    (_hasTrackedAlloc : Bool)
    (decision : CallDecision) : AnalysisStatus :=
  joinStatus prior (decisionStatus decision)

/-! ## 5. Core fail-closed soundness theorems -/

theorem noCorpusBody_undeclared_refused
    (ret : ReturnKind) (pos : CallPosition) (validated : Option CalleeContract) :
    classifyCall .noCorpusBody ret pos none validated = .refusedUncontracted pos := by
  simp [classifyCall, effectiveContract, deriveSummary]

theorem noCorpusBody_undeclared_never_admitted
    (ret : ReturnKind) (pos : CallPosition) (validated : Option CalleeContract)
    (c : CalleeContract) :
    classifyCall .noCorpusBody ret pos none validated ≠ .admittedContractCall c := by
  rw [noCorpusBody_undeclared_refused]
  intro h
  cases h

theorem noCorpusBody_undeclared_status_unknown
    (ret : ReturnKind) (pos : CallPosition) (validated : Option CalleeContract) :
    decisionStatus (classifyCall .noCorpusBody ret pos none validated) = .unknown := by
  rw [noCorpusBody_undeclared_refused]
  rfl

theorem noCorpusBody_undeclared_function_never_safe
    (prior : AnalysisStatus) (hasTrackedAlloc : Bool)
    (ret : ReturnKind) (pos : CallPosition) (validated : Option CalleeContract) :
    functionVerdict prior hasTrackedAlloc
      (classifyCall .noCorpusBody ret pos none validated) ≠ .safe := by
  unfold functionVerdict
  rw [noCorpusBody_undeclared_status_unknown]
  exact joinStatus_unknown_never_safe prior

theorem clean_function_noCorpusBody_undeclared_is_unknown
    (hasTrackedAlloc : Bool) (ret : ReturnKind) (pos : CallPosition)
    (validated : Option CalleeContract) :
    functionVerdict .safe hasTrackedAlloc
      (classifyCall .noCorpusBody ret pos none validated) = .unknown := by
  unfold functionVerdict
  rw [noCorpusBody_undeclared_status_unknown]
  exact joinStatus_safe_unknown

/-! ## 6. Position-specific and return-kind-specific negative controls -/

theorem statement_void_noCorpusBody_never_safe
    (prior : AnalysisStatus) (hasTrackedAlloc : Bool) (validated : Option CalleeContract) :
    functionVerdict prior hasTrackedAlloc
      (classifyCall .noCorpusBody .void_ .statement none validated) ≠ .safe :=
  noCorpusBody_undeclared_function_never_safe prior hasTrackedAlloc .void_ .statement validated

theorem statement_scalar_noCorpusBody_never_safe
    (prior : AnalysisStatus) (hasTrackedAlloc : Bool) (validated : Option CalleeContract) :
    functionVerdict prior hasTrackedAlloc
      (classifyCall .noCorpusBody .scalar .statement none validated) ≠ .safe :=
  noCorpusBody_undeclared_function_never_safe prior hasTrackedAlloc .scalar .statement validated

theorem statement_pointer_noCorpusBody_never_safe
    (prior : AnalysisStatus) (hasTrackedAlloc : Bool) (validated : Option CalleeContract) :
    functionVerdict prior hasTrackedAlloc
      (classifyCall .noCorpusBody .pointer .statement none validated) ≠ .safe :=
  noCorpusBody_undeclared_function_never_safe prior hasTrackedAlloc .pointer .statement validated

theorem condition_scalar_noCorpusBody_never_safe
    (prior : AnalysisStatus) (hasTrackedAlloc : Bool) (validated : Option CalleeContract) :
    functionVerdict prior hasTrackedAlloc
      (classifyCall .noCorpusBody .scalar .condition none validated) ≠ .safe :=
  noCorpusBody_undeclared_function_never_safe prior hasTrackedAlloc .scalar .condition validated

theorem condition_pointer_noCorpusBody_never_safe
    (prior : AnalysisStatus) (hasTrackedAlloc : Bool) (validated : Option CalleeContract) :
    functionVerdict prior hasTrackedAlloc
      (classifyCall .noCorpusBody .pointer .condition none validated) ≠ .safe :=
  noCorpusBody_undeclared_function_never_safe prior hasTrackedAlloc .pointer .condition validated

theorem return_scalar_noCorpusBody_never_safe
    (prior : AnalysisStatus) (hasTrackedAlloc : Bool) (validated : Option CalleeContract) :
    functionVerdict prior hasTrackedAlloc
      (classifyCall .noCorpusBody .scalar .return_ none validated) ≠ .safe :=
  noCorpusBody_undeclared_function_never_safe prior hasTrackedAlloc .scalar .return_ validated

theorem return_pointer_noCorpusBody_never_safe
    (prior : AnalysisStatus) (hasTrackedAlloc : Bool) (validated : Option CalleeContract) :
    functionVerdict prior hasTrackedAlloc
      (classifyCall .noCorpusBody .pointer .return_ none validated) ≠ .safe :=
  noCorpusBody_undeclared_function_never_safe prior hasTrackedAlloc .pointer .return_ validated

/-! ## 7. Explicit `.qv` declaration admission (positive boundary) -/

theorem declared_qv_contract_admits_statement
    (ret : ReturnKind) (c : CalleeContract) (validated : Option CalleeContract) :
    classifyCall .noCorpusBody ret .statement (some c) validated =
      .admittedContractCall c := rfl

theorem declared_qv_contract_statement_certifies_safe
    (hasTrackedAlloc : Bool) (ret : ReturnKind)
    (c : CalleeContract) (validated : Option CalleeContract) :
    functionVerdict .safe hasTrackedAlloc
      (classifyCall .noCorpusBody ret .statement (some c) validated) = .safe := rfl

theorem declared_qv_contract_admits_condition
    (ret : ReturnKind) (c : CalleeContract) (validated : Option CalleeContract)
    (hAdm : conditionAdmissible c = true) :
    classifyCall .noCorpusBody ret .condition (some c) validated =
      .admittedContractCall c := by
  simp [classifyCall, effectiveContract, hAdm]

theorem declared_qv_contract_condition_certifies_safe
    (hasTrackedAlloc : Bool) (ret : ReturnKind)
    (c : CalleeContract) (validated : Option CalleeContract)
    (hAdm : conditionAdmissible c = true) :
    functionVerdict .safe hasTrackedAlloc
      (classifyCall .noCorpusBody ret .condition (some c) validated) = .safe := by
  unfold functionVerdict
  rw [declared_qv_contract_admits_condition ret c validated hAdm]
  rfl

theorem declared_qv_contract_admits_return_none
    (ret : ReturnKind) (params : List ParamMode) (validated : Option CalleeContract) :
    classifyCall .noCorpusBody ret .return_
      (some { params := params, returnMode := .none_ }) validated =
      .admittedContractCall { params := params, returnMode := .none_ } := rfl

theorem declared_qv_contract_return_none_certifies_safe
    (hasTrackedAlloc : Bool) (ret : ReturnKind)
    (params : List ParamMode) (validated : Option CalleeContract) :
    functionVerdict .safe hasTrackedAlloc
      (classifyCall .noCorpusBody ret .return_
        (some { params := params, returnMode := .none_ }) validated) = .safe := rfl

theorem declared_qv_contract_admits_return_owned
    (params : List ParamMode) (validated : Option CalleeContract) :
    classifyCall .noCorpusBody .pointer .return_
      (some { params := params, returnMode := .owned }) validated =
      .admittedContractCall { params := params, returnMode := .owned } := rfl

theorem declared_qv_contract_return_owned_certifies_safe
    (hasTrackedAlloc : Bool) (params : List ParamMode)
    (validated : Option CalleeContract) :
    functionVerdict .safe hasTrackedAlloc
      (classifyCall .noCorpusBody .pointer .return_
        (some { params := params, returnMode := .owned }) validated) = .safe := rfl

theorem declared_qv_contract_derived_return_stays_unknown
    (hasTrackedAlloc : Bool) (params : List ParamMode)
    (validated : Option CalleeContract) :
    functionVerdict .safe hasTrackedAlloc
      (classifyCall .noCorpusBody .pointer .return_
        (some { params := params, returnMode := .derived }) validated) = .unknown := rfl

theorem declared_qv_contract_reallocated_return_stays_unknown
    (hasTrackedAlloc : Bool) (params : List ParamMode)
    (validated : Option CalleeContract) :
    functionVerdict .safe hasTrackedAlloc
      (classifyCall .noCorpusBody .pointer .return_
        (some { params := params, returnMode := .reallocated }) validated) = .unknown := rfl

/-! ## 8. Concrete conformance witness -/

/-- Synthetic `.qv` contracts mirroring `callee_no_corpus_body.rs`. -/
def borrowedNoneContract : CalleeContract :=
  { params := [.borrowed], returnMode := .none_ }

def allocOwnedContract : CalleeContract :=
  { params := [], returnMode := .owned }

/-- Concrete witness covering negative fail-closed controls (no `.qv` contract,
    no body) across statement, condition, and return positions (with and without
    tracked allocations) and positive `.qv`-declared controls certifying `.safe`. -/
theorem concrete_callee_no_corpus_body_witness :
    -- Negative controls: undeclared bodyless external callees stay `.unknown`.
    functionVerdict .safe false
      (classifyCall .noCorpusBody .void_ .statement none none) = .unknown ∧
    functionVerdict .safe true
      (classifyCall .noCorpusBody .void_ .statement none none) = .unknown ∧
    functionVerdict .safe false
      (classifyCall .noCorpusBody .scalar .statement none none) = .unknown ∧
    functionVerdict .safe true
      (classifyCall .noCorpusBody .pointer .statement none none) = .unknown ∧
    functionVerdict .safe false
      (classifyCall .noCorpusBody .scalar .condition none none) = .unknown ∧
    functionVerdict .safe true
      (classifyCall .noCorpusBody .scalar .condition none none) = .unknown ∧
    functionVerdict .safe false
      (classifyCall .noCorpusBody .scalar .return_ none none) = .unknown ∧
    functionVerdict .safe true
      (classifyCall .noCorpusBody .pointer .return_ none none) = .unknown ∧
    -- Positive controls: explicit `.qv` contracts for the same bodyless callees
    -- certify `.safe`.
    functionVerdict .safe true
      (classifyCall .noCorpusBody .void_ .statement (some borrowedNoneContract) none) = .safe ∧
    functionVerdict .safe true
      (classifyCall .noCorpusBody .scalar .condition (some borrowedNoneContract) none) = .safe ∧
    functionVerdict .safe false
      (classifyCall .noCorpusBody .scalar .return_ (some borrowedNoneContract) none) = .safe ∧
    functionVerdict .safe true
      (classifyCall .noCorpusBody .pointer .return_ (some allocOwnedContract) none) = .safe := by
  decide

end QCore.CalleeNoCorpusBody
