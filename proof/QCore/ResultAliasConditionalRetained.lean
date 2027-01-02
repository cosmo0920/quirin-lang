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
# Conditional-alias-or-fresh and retained-storage result boundaries
(card `W43-RESULT-ALIAS-CONDITIONAL-AND-RETAINED`)

Formalizes the fail-closed conformance boundary for
`W43-RESULT-ALIAS-CONDITIONAL-AND-RETAINED`:

* **Unconditional borrowed result-alias contracts** (`resource_return_alias`,
  e.g. `memcpy`/`strcpy`, and `resource_return_interior`, e.g. `strchr`) bind
  the result to a non-owning derived pointer targeting the base argument.
  Borrowing/reading that derived result while freeing the owned base certifies
  `Safe`, whereas freeing the derived result directly never certifies `Safe`
  (`Unknown` refusal for an exact alias; `Unsafe` invalid-release accusation
  for an interior pointer).
* **Value-conditional alias-or-fresh-allocation shapes** (`realpath(path,
  resolved)` — returning `resolved` when non-null and a fresh `malloc`
  allocation when `resolved` is `NULL`) cannot be expressed by any
  unconditional result-alias mode in `resource_contract_v1` (contract spec
  §C04.4, no value-dependent result modes). Uncontracted calls stay refused
  fail-closed (`Unknown`), whether called with `NULL` or with a buffer
  argument.
* **Retained-storage getter shapes** (`pthread_getspecific(key)` — returning a
  pointer retained by an earlier `pthread_setspecific`, aliasing no argument of
  the call) cannot be expressed as a result-alias of any call argument. An
  uncontracted retained getter stays refused fail-closed (`Unknown`), and a
  `resource_return_none()` declaration binds no custody identity so freeing its
  result is refused fail-closed (`Unknown`, never `Safe`).

Corresponds to:
* `crates/qcore-c-gateway/src/legacy_transfer.rs`
  (`ResourceReturnMode::Derived`, `derive_pointer`, `derived_custody_refusal`,
  `derived_release_is_accusable`)
* `crates/qcore-c-gateway/src/legacy_classify.rs`
  (uncontracted call refusal: `call to uncontracted function`)
* `crates/qcore-c-gateway/tests/result_alias_conditional_retained.rs`
-/

namespace QCore.ResultAliasConditionalRetained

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

theorem joinStatus_safe_unknown :
    joinStatus .safe .unknown = .unknown := rfl

theorem joinStatus_safe_unsafe :
    joinStatus .safe .unsafe_ = .unsafe_ := rfl

/-! ## 2. Result-alias call shapes and contract admission -/

/-- Semantic return-value shape of a C library call. -/
inductive ResultAliasShape where
  /-- Unconditional exact alias of a borrowed parameter (e.g. `memcpy`). -/
  | unconditionalExactAlias
  /-- Unconditional interior pointer into a borrowed parameter (e.g. `strchr`). -/
  | unconditionalInteriorAlias
  /-- Value-conditional alias of `resolved` (when `resolvedIsNull = false`)
      or fresh heap allocation (when `resolvedIsNull = true`), e.g. `realpath`. -/
  | conditionalAliasOrFresh (resolvedIsNull : Bool)
  /-- Pointer retrieved from retained storage (e.g. `pthread_getspecific`),
      aliasing no argument of the call. -/
  | retainedStorage
  deriving DecidableEq, Repr

/-- Contract mode attached to the callee in `resource_contract_v1`. -/
inductive ContractMode where
  /-- No contract in scope (`call to uncontracted function`). -/
  | uncontracted
  /-- `resource_return_alias(p, nullable|nonnull)`. -/
  | returnAlias (nullable : Bool)
  /-- `resource_return_interior(p, nullable|nonnull)`. -/
  | returnInterior (nullable : Bool)
  /-- `resource_return_none()` (result carries no custody identity). -/
  | returnNone
  deriving DecidableEq, Repr

/-- Whether an unconditional result-alias contract mode in `resource_contract_v1`
    can soundly describe `shape`. Conditional-alias-or-fresh (`realpath`) and
    retained-storage (`pthread_getspecific`) shapes are never admitted as
    unconditional result-alias contracts. -/
def contractAdmitsUnconditionalAlias : ResultAliasShape → ContractMode → Bool
  | .unconditionalExactAlias, .returnAlias _ => true
  | .unconditionalInteriorAlias, .returnInterior _ => true
  | _, _ => false

theorem conditional_never_admitted_as_unconditional_alias
    (resolvedIsNull : Bool) (m : ContractMode) :
    contractAdmitsUnconditionalAlias (.conditionalAliasOrFresh resolvedIsNull) m = false := by
  cases m <;> rfl

theorem retained_never_admitted_as_unconditional_alias (m : ContractMode) :
    contractAdmitsUnconditionalAlias .retainedStorage m = false := by
  cases m <;> rfl

theorem exact_alias_admitted_by_returnAlias (nullable : Bool) :
    contractAdmitsUnconditionalAlias .unconditionalExactAlias (.returnAlias nullable) = true := rfl

theorem interior_alias_admitted_by_returnInterior (nullable : Bool) :
    contractAdmitsUnconditionalAlias .unconditionalInteriorAlias (.returnInterior nullable) = true := rfl

/-! ## 3. Abstract result binding and post-call custody transfer -/

/-- Abstract binding assigned to the call's return value. -/
inductive ResultBinding where
  /-- Non-owning exact alias of a tracked base (`Derivation::Derived { Exact }`). -/
  | derivedExact
  /-- Non-owning interior pointer into a tracked base (`Derivation::Derived { Interior }`). -/
  | derivedInterior
  /-- Custody-free / unbound result (`resource_return_none()`). -/
  | unbound
  /-- Call refused fail-closed (uncontracted or unadmitted conditional/retained shape). -/
  | refused
  deriving DecidableEq, Repr

/-- Post-call custody operation performed on the call's result and base. -/
inductive PostCallUse where
  /-- Borrow/read the returned pointer and release the owned base argument. -/
  | borrowAndFreeBase
  /-- Pass the returned pointer directly to a release API (`free(r)`). -/
  | freeResult
  deriving DecidableEq, Repr

/-- Call-site classification: determines the result binding and call-site
    verdict status for `(shape, contract)`. -/
def classifyCall (shape : ResultAliasShape) (contract : ContractMode) :
    ResultBinding × AnalysisStatus :=
  match shape, contract with
  | _, .uncontracted => (.refused, .unknown)
  | .unconditionalExactAlias, .returnAlias _ => (.derivedExact, .safe)
  | .unconditionalInteriorAlias, .returnInterior _ => (.derivedInterior, .safe)
  | .retainedStorage, .returnNone => (.unbound, .safe)
  | _, _ => (.refused, .unknown)

/-- Post-call custody verdict for `(binding, use)`.
    Mirrors `derived_custody_refusal` and `derived_release_is_accusable` in
    `crates/qcore-c-gateway/src/legacy_transfer.rs`:
    * freeing a `derivedExact` alias is refused (`Unknown` / `UnknownAlias`),
    * freeing a `derivedInterior` pointer is accused (`Unsafe` / `InvalidRelease`),
    * freeing an `unbound` (`return_none`) result is refused (`Unknown` / `UnknownAlias`),
    * any use after a refused call remains `Unknown`. -/
def evaluatePostCall : ResultBinding → PostCallUse → AnalysisStatus
  | .refused, _ => .unknown
  | .derivedExact, .borrowAndFreeBase => .safe
  | .derivedInterior, .borrowAndFreeBase => .safe
  | .derivedExact, .freeResult => .unknown
  | .derivedInterior, .freeResult => .unsafe_
  | .unbound, .borrowAndFreeBase => .safe
  | .unbound, .freeResult => .unknown

/-- Whole-function verdict contribution of analyzing a result-alias call site
    followed by `use`, joined onto `prefixStatus`. -/
def analyzeResultAliasCall
    (shape : ResultAliasShape)
    (contract : ContractMode)
    (use : PostCallUse)
    (prefixStatus : AnalysisStatus) : AnalysisStatus :=
  let (binding, callStatus) := classifyCall shape contract
  joinStatus (joinStatus prefixStatus callStatus) (evaluatePostCall binding use)

/-! ## 4. Fail-closed soundness theorems -/

theorem uncontracted_never_safe
    (shape : ResultAliasShape) (use : PostCallUse) (prefixStatus : AnalysisStatus) :
    analyzeResultAliasCall shape .uncontracted use prefixStatus ≠ .safe := by
  cases shape <;> cases use <;> cases prefixStatus <;>
    simp [analyzeResultAliasCall, classifyCall, evaluatePostCall, joinStatus, statusRank]

theorem uncontracted_clean_is_unknown
    (shape : ResultAliasShape) (use : PostCallUse) :
    analyzeResultAliasCall shape .uncontracted use .safe = .unknown := by
  cases shape <;> cases use <;> rfl

theorem conditional_never_safe_under_any_v1_contract
    (resolvedIsNull : Bool) (contract : ContractMode)
    (use : PostCallUse) (prefixStatus : AnalysisStatus) :
    analyzeResultAliasCall (.conditionalAliasOrFresh resolvedIsNull) contract use prefixStatus ≠ .safe := by
  cases resolvedIsNull <;> cases contract <;> cases use <;> cases prefixStatus <;>
    simp [analyzeResultAliasCall, classifyCall, evaluatePostCall, joinStatus, statusRank]

theorem conditional_clean_is_unknown_under_any_v1_contract
    (resolvedIsNull : Bool) (contract : ContractMode) (use : PostCallUse) :
    analyzeResultAliasCall (.conditionalAliasOrFresh resolvedIsNull) contract use .safe = .unknown := by
  cases resolvedIsNull <;> cases contract <;> cases use <;> rfl

theorem retained_uncontracted_never_safe
    (use : PostCallUse) (prefixStatus : AnalysisStatus) :
    analyzeResultAliasCall .retainedStorage .uncontracted use prefixStatus ≠ .safe := by
  exact uncontracted_never_safe .retainedStorage use prefixStatus

theorem retained_return_none_free_never_safe (prefixStatus : AnalysisStatus) :
    analyzeResultAliasCall .retainedStorage .returnNone .freeResult prefixStatus ≠ .safe := by
  cases prefixStatus <;> decide

theorem retained_return_none_free_clean_is_unknown :
    analyzeResultAliasCall .retainedStorage .returnNone .freeResult .safe = .unknown := rfl

theorem free_derived_exact_alias_never_safe
    (nullable : Bool) (prefixStatus : AnalysisStatus) :
    analyzeResultAliasCall .unconditionalExactAlias (.returnAlias nullable) .freeResult prefixStatus ≠ .safe := by
  cases nullable <;> cases prefixStatus <;> decide

theorem free_derived_exact_alias_clean_is_unknown (nullable : Bool) :
    analyzeResultAliasCall .unconditionalExactAlias (.returnAlias nullable) .freeResult .safe = .unknown := by
  cases nullable <;> rfl

theorem free_derived_interior_alias_never_safe
    (nullable : Bool) (prefixStatus : AnalysisStatus) :
    analyzeResultAliasCall .unconditionalInteriorAlias (.returnInterior nullable) .freeResult prefixStatus ≠ .safe := by
  cases nullable <;> cases prefixStatus <;> decide

theorem free_derived_interior_alias_clean_is_unsafe (nullable : Bool) :
    analyzeResultAliasCall .unconditionalInteriorAlias (.returnInterior nullable) .freeResult .safe = .unsafe_ := by
  cases nullable <;> rfl

/-! ## 5. Positive control theorems -/

theorem unconditional_exact_alias_borrow_certifies_safe (nullable : Bool) :
    analyzeResultAliasCall .unconditionalExactAlias (.returnAlias nullable) .borrowAndFreeBase .safe = .safe := by
  cases nullable <;> rfl

theorem unconditional_interior_alias_borrow_certifies_safe (nullable : Bool) :
    analyzeResultAliasCall .unconditionalInteriorAlias (.returnInterior nullable) .borrowAndFreeBase .safe = .safe := by
  cases nullable <;> rfl

/-! ## 6. Concrete conformance witness -/

/-- End-to-end conformance witness covering:
    1. Uncontracted `realpath(path, NULL)` -> `Unknown`
    2. Uncontracted `realpath(path, buf)` -> `Unknown`
    3. Uncontracted `pthread_getspecific(key)` -> `Unknown`
    4. Contracted `return_none` `pthread_getspecific(key)` freed directly -> `Unknown`
    5. Freeing a borrowed exact result-alias -> `Unknown`
    6. Freeing a borrowed interior (`strchr`-shaped) result-alias -> `Unsafe`
    7. Borrowing an unconditional exact result-alias and freeing base -> `Safe`
    8. Borrowing an unconditional interior (`strchr`-shaped) result-alias and freeing base -> `Safe` -/
theorem concrete_result_alias_conditional_retained_witness :
    analyzeResultAliasCall (.conditionalAliasOrFresh true) .uncontracted .freeResult .safe = .unknown ∧
    analyzeResultAliasCall (.conditionalAliasOrFresh false) .uncontracted .borrowAndFreeBase .safe = .unknown ∧
    analyzeResultAliasCall .retainedStorage .uncontracted .borrowAndFreeBase .safe = .unknown ∧
    analyzeResultAliasCall .retainedStorage .returnNone .freeResult .safe = .unknown ∧
    analyzeResultAliasCall .unconditionalExactAlias (.returnAlias false) .freeResult .safe = .unknown ∧
    analyzeResultAliasCall .unconditionalInteriorAlias (.returnInterior true) .freeResult .safe = .unsafe_ ∧
    analyzeResultAliasCall .unconditionalExactAlias (.returnAlias false) .borrowAndFreeBase .safe = .safe ∧
    analyzeResultAliasCall .unconditionalInteriorAlias (.returnInterior true) .borrowAndFreeBase .safe = .safe :=
  ⟨rfl, rfl, rfl, rfl, rfl, rfl, rfl, rfl⟩

end QCore.ResultAliasConditionalRetained
