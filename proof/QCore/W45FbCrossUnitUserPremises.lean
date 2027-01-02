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

import QCore.CountedUsers
import QCore.RefutedContractWithdrawal

/-!
# Cross-unit counted-user premises, ABI-drift withdrawal, and refuted-caller holding

Formalizes card **W45-FB-CROSS-UNIT-USER-PREMISES** (contract spec §§C04.7,
C06.4; gateway constraints 10e, 10g, and LOADER-ABI):

1. **Cross-unit neutral premise accounting.** When a function declared
   `resource_user_neutral()` (such as `flb_task_retry_destroy`) has no body in
   the caller's translation unit, its ABI agrees, and it is not refuted by its
   defining unit, the pass applies it explicitly as an **unchecked cross-unit
   premise** (`CalleePremiseKind.uncheckedCrossUnitPremise`). When the body
   *is* defined in the unit (such as `flb_task_retry_destroy` in `flb_task.c`),
   it is checked rather than assumed: reaching an uncontracted callee
   (`flb_sched_request_invalidate`) leaves its neutral clause `Undecided`
   (never `Refuted`, so it does not enter the refutation table) and makes any
   same-unit caller see `.opaque` (`Unknown`, never `Safe`).
2. **ABI-drift withdrawal is fail-closed.** When a declared contract's ABI
   drifts against the translation unit's C prototype (such as
   `flb_output_thread_pool_flush` declared with 3 formals while the C source
   takes 1 `struct flb_output_dispatch *` formal), the ABI gate withdraws the
   declaration for the unit (`CalleePremiseKind.abiWithdrawn`). Every call site
   becomes `.opaque`, so any counted-user clause resting on that call cannot be
   `.held` (movement only towards `Unknown`).
3. **Refuted callers stay held `Unknown`.** When an analysed body refutes its
   own counted-user declaration (such as OR-1 / OR-7), its refutation enters
   the cross-unit refutation table (`QCore.RefutedContractWithdrawal`), holding
   every caller in the defining unit and every other unit at `Unknown`
   (`contract-refuted-by-body`, never `Safe` and never `Pending`), while the
   defining row retains its own refutation.

Corresponds to:
* `crates/qcore-c-gateway/src/legacy_counted_users.rs`
  (`Unit::evaluate`, `Unit::call_effect`, `Unit::derive_body`, `Unit::verify_declared`)
* `crates/qcore-c-gateway/src/legacy_refuted_contract.rs`
  (`refutations_against`, `hold_call_sites`, `settle`)
* `crates/qcore-c-gateway/src/legacy_declared_abi.rs`
  (`AbiAgreement::read`)
* `crates/qcore-c-gateway/tests/w45_fb_cross_unit_user_premises.rs`
-/

namespace QCore.W45FbCrossUnitUserPremises

open QCore.CountedUsers
open QCore.RefutedContractWithdrawal
open QCore.VerdictSemigroup

/-! ## 1. Cross-unit premise and ABI-drift model -/

/-- Whether the callee's C prototype in the translation unit agrees with the
    declared contract's ABI signature (`legacy_declared_abi.rs`). -/
inductive AbiStatus where
  | agreed
  | drifted
  deriving DecidableEq, Repr

/-- Whether the callee's body is defined in the current translation unit, and
    if so whether its neutrality derivation reaches an uncontracted/opaque step. -/
inductive BodyPresence where
  /-- Body defined in this unit; `reachesOpaque = true` when it reaches an
      uncontracted callee (e.g. `flb_sched_request_invalidate`), counter write,
      or indirect call. -/
  | definedInUnit (reachesOpaque : Bool)
  /-- No body defined in this unit (cross-unit declaration). -/
  | externalCrossUnit
  deriving DecidableEq, Repr

/-- Explicit accounting of how a declared `resource_user_neutral()` callee is
    resolved at a call site in a translation unit. -/
inductive CalleePremiseKind where
  /-- Body defined in this unit and neutrality verified (`Held`). -/
  | verifiedLocal
  /-- No body in this unit, ABI agreed, not refuted: applied explicitly as an
      unchecked cross-unit premise. -/
  | uncheckedCrossUnitPremise
  /-- Body defined in this unit, neutrality `Undecided` (e.g. reaches
      uncontracted `flb_sched_request_invalidate`): fail-closed opaque. -/
  | undecidedLocalBody
  /-- ABI signature drift withdrew the declaration for this unit: fail-closed
      opaque, never applied. -/
  | abiWithdrawn
  /-- Callee's own body refuted its declaration in the refutation table:
      call site held `Unknown` (`contract-refuted-by-body`). -/
  | refutedByBody
  deriving DecidableEq, Repr

/-- Resolve a declared `resource_user_neutral()` callee in a unit.
    ABI withdrawal takes precedence (the declaration is removed from the unit
    environment before counted-user evaluation), followed by refutation-table
    holding, followed by local body verification or explicit cross-unit premise. -/
def resolveNeutralPremise (abi : AbiStatus) (body : BodyPresence) (refuted : Bool) :
    CalleePremiseKind :=
  match abi with
  | .drifted => .abiWithdrawn
  | .agreed =>
    if refuted then
      .refutedByBody
    else
      match body with
      | .definedInUnit false => .verifiedLocal
      | .definedInUnit true => .undecidedLocalBody
      | .externalCrossUnit => .uncheckedCrossUnitPremise

/-- Counted-user operation contributed by a resolved callee. -/
def premiseToUOp : CalleePremiseKind → UOp
  | .verifiedLocal => .neutral
  | .uncheckedCrossUnitPremise => .neutral
  | .undecidedLocalBody => .opaque
  | .abiWithdrawn => .opaque
  | .refutedByBody => .opaque

/-- Whether a resolved callee relies on an unchecked cross-unit premise. -/
def usesUncheckedCrossUnitPremise : CalleePremiseKind → Bool
  | .uncheckedCrossUnitPremise => true
  | _ => false

/-- The defining unit's own neutral-clause verdict for a `resource_user_neutral()`
    declaration (`Unit::evaluate` in `legacy_counted_users.rs`). -/
def definingNeutralVerdict (reachesOpaque : Bool) : ClauseVerdict :=
  if reachesOpaque then .undecided else .held

/-- Whether a `ClauseVerdict` enters the cross-unit refutation table
    (`refutations_against` in `legacy_refuted_contract.rs`: only `.refuted`
    enters; `.undecided` is unchecked, never refuted). -/
def entersRefutationTable : ClauseVerdict → Bool
  | .refuted => true
  | .held => false
  | .undecided => false

/-! ## 2. Soundness theorems -/

/-- ABI signature drift always withdraws the declaration fail-closed to
    `.abiWithdrawn` / `.opaque`, regardless of body presence or refutation state. -/
theorem abi_drift_withdraws_fail_closed (body : BodyPresence) (refuted : Bool) :
    resolveNeutralPremise .drifted body refuted = .abiWithdrawn ∧
      premiseToUOp (resolveNeutralPremise .drifted body refuted) = .opaque ∧
      usesUncheckedCrossUnitPremise (resolveNeutralPremise .drifted body refuted) = false := by
  exact ⟨rfl, rfl, rfl⟩

/-- Any caller path invoking an ABI-withdrawn callee has unknown net count
    (`delta = none`), so its counted-user clause is never `.held`. -/
theorem abi_drift_caller_clause_never_held (body : BodyPresence) (refuted : Bool)
    (ret d : Int) (prefixOps suffixOps : List UOp) (rest : List Path) :
    let op := premiseToUOp (resolveNeutralPremise .drifted body refuted)
    clauseVerdict ret d (⟨prefixOps ++ op :: suffixOps, ret⟩ :: rest) ≠ .held := by
  simpa [resolveNeutralPremise, premiseToUOp] using
    an_opaque_call_is_never_held ret d prefixOps suffixOps rest

/-- When a defining unit's body for a `resource_user_neutral()` declaration
    reaches an uncontracted callee (such as `flb_sched_request_invalidate` in
    `flb_task_retry_destroy`):
    1. its own neutral clause is `.undecided` (not `.refuted`);
    2. it does not enter the cross-unit refutation table;
    3. any same-unit caller sees `.opaque` (fail-closed, never `.held`). -/
theorem undecided_local_body_is_opaque_and_not_refuted :
    definingNeutralVerdict true = .undecided ∧
      entersRefutationTable (definingNeutralVerdict true) = false ∧
      resolveNeutralPremise .agreed (.definedInUnit true) false = .undecidedLocalBody ∧
      premiseToUOp (resolveNeutralPremise .agreed (.definedInUnit true) false) = .opaque := by
  decide

/-- A same-unit caller invoking a locally-defined callee whose neutral clause
    is undecided cannot have its counted-user clause `.held`. -/
theorem undecided_local_body_caller_never_held
    (ret d : Int) (prefixOps suffixOps : List UOp) (rest : List Path) :
    let op := premiseToUOp (resolveNeutralPremise .agreed (.definedInUnit true) false)
    clauseVerdict ret d (⟨prefixOps ++ op :: suffixOps, ret⟩ :: rest) ≠ .held := by
  simpa [resolveNeutralPremise, premiseToUOp] using
    an_opaque_call_is_never_held ret d prefixOps suffixOps rest

/-- A cross-unit neutral declaration (ABI agreed, no body in this unit, not
    refuted) is explicitly accounted for as an unchecked cross-unit premise. -/
theorem cross_unit_neutral_premise_is_explicit :
    resolveNeutralPremise .agreed .externalCrossUnit false = .uncheckedCrossUnitPremise ∧
      usesUncheckedCrossUnitPremise
        (resolveNeutralPremise .agreed .externalCrossUnit false) = true ∧
      premiseToUOp (resolveNeutralPremise .agreed .externalCrossUnit false) = .neutral := by
  decide

/-- Once the defining unit's body verifies neutrality (all reached callees
    declared neutral), the callee resolves as `.verifiedLocal` with no
    unchecked cross-unit premise and `.neutral` effect. -/
theorem verified_local_body_eliminates_cross_unit_premise :
    definingNeutralVerdict false = .held ∧
      resolveNeutralPremise .agreed (.definedInUnit false) false = .verifiedLocal ∧
      usesUncheckedCrossUnitPremise
        (resolveNeutralPremise .agreed (.definedInUnit false) false) = false ∧
      premiseToUOp (resolveNeutralPremise .agreed (.definedInUnit false) false) = .neutral := by
  decide

/-- Any callee refuted by its own body is held fail-closed (`.refutedByBody` /
    `.opaque`) whenever its ABI agrees, regardless of whether its body is in
    this unit or another unit. -/
theorem refuted_callee_is_opaque_everywhere (body : BodyPresence) :
    resolveNeutralPremise .agreed body true = .refutedByBody ∧
      premiseToUOp (resolveNeutralPremise .agreed body true) = .opaque := by
  cases body <;> exact ⟨rfl, rfl⟩

/-- Cross-unit refutation holding (via `QCore.RefutedContractWithdrawal`):
    every caller calling a refuted callee `f ∈ R` is held at rank ≥ 2
    (`Unknown` or `Unsafe`, never `Safe` and never `Pending`). -/
theorem refuted_caller_stays_held_unknown_or_worse
    (R : List Nat) (items : List Item) (f : Nat) (v : V)
    (hcall : Item.call f v ∈ items) (href : f ∈ R) :
    verdict R items ≠ .safe ∧ verdict R items ≠ .pending := by
  have hrank := never_rests_on_a_refuted_specification R items f v hcall href
  constructor <;> intro h <;> rw [h] at hrank <;> exact absurd hrank (by decide)

/-- A single-call caller to a refuted callee has exact verdict `.unknown`
    (never `.safe`, never `.pending`). -/
theorem single_refuted_call_verdict_is_unknown (R : List Nat) (f : Nat) (v : V)
    (href : f ∈ R) :
    verdict R [.call f v] = .unknown := by
  simp [verdict, Item.value, href, a_held_call_is_unknown, fold, V.join, V.rank]

/-- A caller calling only an unchecked (non-refuted) callee is NOT held by the
    refutation table: its call keeps its declared contribution. -/
theorem unchecked_non_refuted_callee_not_held_by_table (R : List Nat) (f : Nat) (v : V)
    (hnotref : f ∉ R) :
    Item.value R (.call f v) = v :=
  an_unrefuted_contract_still_serves R f v hnotref

/-! ## 3. Concrete Fluent Bit conformance witnesses -/

/-- Abstract caller path: acquires a user, invokes a callee with effect `op`,
    rolls back on failure and returns `-1`. -/
def failRollbackPath (op : UOp) : Path :=
  ⟨[.add, op, .drop], -1⟩

/-- Abstract caller path: acquires a user, invokes a callee with effect `op`,
    succeeds and returns `0`. -/
def okAcquirePath (op : UOp) : Path :=
  ⟨[.add, op], 0⟩

/-- Abstract N2-buggy caller path: acquires a user, invokes a callee with
    effect `op`, rolls back, and erroneously returns `0`. -/
def n2BugPath (op : UOp) : Path :=
  ⟨[.add, op, .drop], 0⟩

/-- Concrete witness for all four regimes of card `W45-FB-CROSS-UNIT-USER-PREMISES`:
    1. `flb_task_retry_destroy` in output unit (cross-unit premise): explicit
       unchecked premise, balanced caller holds, N2-buggy caller refutes `0` clause.
    2. `flb_task_retry_destroy` in `flb_task.c` (uncontracted
       `flb_sched_request_invalidate`): neutral clause `Undecided`, not in
       refutation table, same-unit caller `Undecided`.
    3. `flb_output_thread_pool_flush` under ABI signature drift (3 formals vs
       1 `struct flb_output_dispatch *`): ABI-withdrawn fail-closed, caller
       clauses `Undecided` (never `Held`).
    4. Refuted caller (e.g. caller of refuted OR-7 `flb_output_task_flush`,
       callee ID `7 ∈ [7]`): held `Unknown` cross-unit via refutation table. -/
theorem concrete_w45_fb_cross_unit_user_premises_witness :
    let crossUnitOp := premiseToUOp (resolveNeutralPremise .agreed .externalCrossUnit false)
    let localUndecidedOp := premiseToUOp (resolveNeutralPremise .agreed (.definedInUnit true) false)
    let localVerifiedOp := premiseToUOp (resolveNeutralPremise .agreed (.definedInUnit false) false)
    let abiDriftedOp := premiseToUOp (resolveNeutralPremise .drifted .externalCrossUnit false)
    -- 1. Cross-unit premise (`flb_task_retry_destroy` in output unit):
    usesUncheckedCrossUnitPremise (resolveNeutralPremise .agreed .externalCrossUnit false) = true ∧
      clauseVerdict (-1) 0 [failRollbackPath crossUnitOp, okAcquirePath crossUnitOp] = .held ∧
      clauseVerdict 0 1 [failRollbackPath crossUnitOp, n2BugPath crossUnitOp] = .refuted ∧
    -- 2. Defining unit undecided body (`flb_task_retry_destroy` reaching `flb_sched_request_invalidate`):
      definingNeutralVerdict true = .undecided ∧
      entersRefutationTable (definingNeutralVerdict true) = false ∧
      clauseVerdict (-1) 0 [failRollbackPath localUndecidedOp, okAcquirePath localUndecidedOp] = .undecided ∧
    -- 3. Defining unit verified once `flb_sched_request_invalidate` is declared neutral:
      definingNeutralVerdict false = .held ∧
      clauseVerdict (-1) 0 [failRollbackPath localVerifiedOp, okAcquirePath localVerifiedOp] = .held ∧
    -- 4. ABI-withdrawn signature drift (`flb_output_thread_pool_flush`):
      resolveNeutralPremise .drifted .externalCrossUnit false = .abiWithdrawn ∧
      clauseVerdict (-1) 0 [failRollbackPath abiDriftedOp, okAcquirePath abiDriftedOp] = .undecided ∧
      clauseVerdict 0 1 [failRollbackPath abiDriftedOp, okAcquirePath abiDriftedOp] = .undecided ∧
    -- 5. Refuted caller held `Unknown` cross-unit via refutation table:
      verdict [7] [.call 7 .safe] = .unknown := by
  decide

end QCore.W45FbCrossUnitUserPremises
