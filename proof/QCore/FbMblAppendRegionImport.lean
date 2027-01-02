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
# Card `FB-MBL-APPEND-REGION-IMPORT`: fail-closed region import, path bounds, and out-parameter reads

Formalizes the fail-closed conformance properties for Fluent Bit's
`input_chunk_append_raw` under route T's region reading (gateway rules 11l(7)
and 92):

1. **Four-value verdict lattice (§L21.2):** `safe < pending < unknown < unsafe_`,
   where `unknown` never degrades to `safe` and `unsafe_` dominates.
2. **Path-budget and region-node enforcement:**
   * Per-import path budgets must lie in `[64, 1024]` (`MAX_PATHS..=MAX_CONSUMER_PATHS`).
   * Base route T enumerates paths explicitly and fails closed (`unknown`) when
     the total path count exceeds the budget (e.g., `input_chunk_append_raw`
     exceeds `2^20` explicit paths).
   * Region import factors paths at top-level statement cuts without merging or
     truncating, failing closed (`unknown`) whenever any cut's node width exceeds
     the budget or the longest path exceeds `512` operations (`MAX_OPERATIONS`).
3. **Expression-form and out-parameter admission:**
   * Under `LEDGER_REGION_ADMISSION`, narrow lifts admit `>=`, floating/char
     literals, `IntegralToFloating`/`FloatingToIntegral` casts, and complete
     block-scope array compound literals; any unmodeled expression form stays
     `unknown`.
   * Address-taken out-parameter reads are admitted only when the local is
     defined on the path (written by the body or by a proved single-definition
     out-parameter writer). Indeterminate out-parameter reads (such as
     `c_data`/`c_size` after an unchecked `cio_chunk_get_content` call) fail
     closed to `unknown`, never `safe`.
4. **Custody preservation:** bounded, admitted append routines certify `safe`
   when custody obligations hold and preserve `unsafe_` on leaks.

Paired with:
* `crates/qcore-c-gateway/src/typed_source_region.rs` (`import_source_functions_regions`,
  `run_regions`, `out_parameter_read`, `written_out_parameters`),
* `crates/qcore-c-gateway/src/typed_source_budget.rs` (`PathBudget`, `MAX_CONSUMER_PATHS`),
* `crates/qcore-c-gateway/src/ledger_transition.rs` (`LEDGER_REGION_ADMISSION`,
  `import_ledger_regions`),
* `crates/qcore-c-gateway/tests/fb_mbl_append_region_import.rs`
  (LLP64-safe integration test).
-/

namespace QCore.FbMblAppendRegionImport

/-! ## 1. Four-value verdict lattice (§L21.2) -/

/-- Four-value analysis verdict ordered `safe < pending < unknown < unsafe_`. -/
inductive Verdict where
  | safe
  | pending
  | unknown
  | unsafe_
  deriving DecidableEq, Repr

def verdictRank : Verdict → Nat
  | .safe    => 0
  | .pending => 1
  | .unknown => 2
  | .unsafe_ => 3

/-- Lattice join of two verdicts (`Safe < Pending < Unknown < Unsafe`). -/
def joinVerdict (a b : Verdict) : Verdict :=
  if verdictRank a ≥ verdictRank b then a else b

theorem joinVerdict_unknown_never_safe (b : Verdict) :
    joinVerdict .unknown b ≠ .safe := by
  cases b <;> decide

theorem joinVerdict_right_unknown_never_safe (a : Verdict) :
    joinVerdict a .unknown ≠ .safe := by
  cases a <;> decide

theorem joinVerdict_unsafe_dominates_left (b : Verdict) :
    joinVerdict .unsafe_ b = .unsafe_ := by
  cases b <;> decide

theorem joinVerdict_unsafe_dominates_right (a : Verdict) :
    joinVerdict a .unsafe_ = .unsafe_ := by
  cases a <;> decide

theorem joinVerdict_safe_iff (a b : Verdict) :
    joinVerdict a b = .safe ↔ a = .safe ∧ b = .safe := by
  cases a <;> cases b <;> decide

/-! ## 2. Route T path-budget and region-cut bounds -/

/-- Route T's default path budget (`typed_source::MAX_PATHS`). -/
def defaultPathBudget : Nat := 64

/-- Maximum consumer path/node budget (`typed_source::budget::MAX_CONSUMER_PATHS`). -/
def maxConsumerPaths : Nat := 1024

/-- Per-path operation limit (`typed_source::MAX_OPERATIONS`). -/
def maxOperations : Nat := 512

/-- Explicit path explosion threshold cited for `input_chunk_append_raw` (`2^20`). -/
def explicitPathThreshold : Nat := 2 ^ 20

/-- `PathBudget::new`: budget must lie in `[64, 1024]`. -/
def validPathBudget (b : Nat) : Bool :=
  decide (defaultPathBudget ≤ b ∧ b ≤ maxConsumerPaths)

/-- Measured structural bounds of a function's factored region graph. -/
structure RegionMetrics where
  /-- Maximum number of canonical-key nodes at any top-level statement cut. -/
  maxCutWidth : Nat
  /-- Length (in operations) of the longest whole path chain. -/
  longestPathOps : Nat
  /-- Exact number of whole paths (chains) without expansion. -/
  totalPaths : Nat
  deriving DecidableEq, Repr

/-- Whether the region graph fits within the validated node and operation budgets. -/
def withinRegionBudget (budget : Nat) (m : RegionMetrics) : Bool :=
  validPathBudget budget &&
    decide (m.maxCutWidth ≤ budget) &&
    decide (m.longestPathOps ≤ maxOperations)

/-! ## 3. Import mode, expression forms, and out-parameter definedness -/

/-- Route T import mode: explicit enumeration vs. factored region consumer. -/
inductive ImportMode where
  | baseRouteT
  | regionConsumer
  deriving DecidableEq, Repr

/-- Expression forms encountered in `input_chunk_append_raw`. -/
inductive ExprForm where
  /-- Core integer/pointer expressions admitted by base route T. -/
  | boundedCore
  /-- `IntegralToFloating` cast from a promoted integer type (value-neutral). -/
  | integralToFloating
  /-- `FloatingToIntegral` cast (obligation-bearing). -/
  | floatingToIntegral
  /-- Binary `>=` comparison (obligation-bearing under `LEDGER_REGION_ADMISSION`). -/
  | binaryGe
  /-- Floating or character literal (custody-neutral under `LEDGER_REGION_ADMISSION`). -/
  | floatingOrCharLiteral
  /-- Block-scope complete array compound literal `T[N]` with exact `N` elements. -/
  | completeArrayCompoundLiteral
  /-- Any unmodeled expression form (e.g., partial array filler, unsupported cast). -/
  | unmodeledExpr
  deriving DecidableEq, Repr

/-- Definedness state of an address-taken out-parameter local on a path. -/
inductive OutParamState where
  /-- Written by an initializer or direct assignment in the append body. -/
  | writtenByBody
  /-- Written unconditionally by a proved single-definition out-parameter writer. -/
  | provedWriter
  /-- Uninitialized local passed to an opaque or conditional writer
      (e.g. `c_data`/`c_size` via unchecked `cio_chunk_get_content`). -/
  | indeterminateOutParam
  deriving DecidableEq, Repr

/-- Whether `e` is admitted under `mode`. -/
def exprAdmitted : ImportMode → ExprForm → Bool
  | .baseRouteT, .boundedCore => true
  | .baseRouteT, _ => false
  | .regionConsumer, .unmodeledExpr => false
  | .regionConsumer, _ => true

/-- Whether an address-taken out-parameter read in state `o` is admitted under `mode`. -/
def outParamAdmitted : ImportMode → OutParamState → Bool
  | .baseRouteT, .writtenByBody => true
  | .baseRouteT, _ => false
  | .regionConsumer, .writtenByBody => true
  | .regionConsumer, .provedWriter => true
  | .regionConsumer, .indeterminateOutParam => false

/-- End-to-end fail-closed verdict for an append routine import + custody check. -/
def appendImportOutcome
    (mode : ImportMode)
    (budget : Nat)
    (m : RegionMetrics)
    (e : ExprForm)
    (o : OutParamState)
    (custodyOk : Bool) : Verdict :=
  if !withinRegionBudget budget m then
    .unknown
  else if mode == .baseRouteT && decide (m.totalPaths > budget) then
    .unknown
  else if !exprAdmitted mode e then
    .unknown
  else if !outParamAdmitted mode o then
    .unknown
  else if custodyOk then
    .safe
  else
    .unsafe_

/-! ## 4. Fail-closed conformance theorems -/

theorem invalid_budget_stays_unknown
    (mode : ImportMode) (budget : Nat) (m : RegionMetrics)
    (e : ExprForm) (o : OutParamState) (custodyOk : Bool)
    (h : validPathBudget budget = false) :
    appendImportOutcome mode budget m e o custodyOk = .unknown := by
  unfold appendImportOutcome withinRegionBudget
  simp [h]

theorem exceeding_node_budget_stays_unknown
    (mode : ImportMode) (budget : Nat) (m : RegionMetrics)
    (e : ExprForm) (o : OutParamState) (custodyOk : Bool)
    (h : budget < m.maxCutWidth) :
    appendImportOutcome mode budget m e o custodyOk = .unknown := by
  have hle : decide (m.maxCutWidth ≤ budget) = false := by
    simp [Nat.not_le.mpr h]
  unfold appendImportOutcome withinRegionBudget
  simp [hle]

theorem exceeding_operation_budget_stays_unknown
    (mode : ImportMode) (budget : Nat) (m : RegionMetrics)
    (e : ExprForm) (o : OutParamState) (custodyOk : Bool)
    (h : maxOperations < m.longestPathOps) :
    appendImportOutcome mode budget m e o custodyOk = .unknown := by
  have hle : decide (m.longestPathOps ≤ maxOperations) = false := by
    simp [Nat.not_le.mpr h]
  unfold appendImportOutcome withinRegionBudget
  simp [hle]

theorem base_route_t_exceeding_paths_stays_unknown
    (budget : Nat) (m : RegionMetrics)
    (e : ExprForm) (o : OutParamState) (custodyOk : Bool)
    (h : budget < m.totalPaths) :
    appendImportOutcome .baseRouteT budget m e o custodyOk = .unknown := by
  unfold appendImportOutcome
  cases hw : withinRegionBudget budget m with
  | false => simp
  | true =>
    have hgt : decide (m.totalPaths > budget) = true := by
      simp [h]
    simp [hgt]

theorem unmodeled_expr_stays_unknown
    (mode : ImportMode) (budget : Nat) (m : RegionMetrics)
    (o : OutParamState) (custodyOk : Bool) :
    appendImportOutcome mode budget m .unmodeledExpr o custodyOk = .unknown := by
  unfold appendImportOutcome
  cases hw : withinRegionBudget budget m with
  | false => simp
  | true =>
    cases mode <;> simp [exprAdmitted]

theorem indeterminate_out_param_stays_unknown
    (mode : ImportMode) (budget : Nat) (m : RegionMetrics)
    (e : ExprForm) (custodyOk : Bool) :
    appendImportOutcome mode budget m e .indeterminateOutParam custodyOk = .unknown := by
  unfold appendImportOutcome
  cases hw : withinRegionBudget budget m with
  | false => simp
  | true =>
    cases mode <;> cases e <;> simp [exprAdmitted, outParamAdmitted]

theorem region_import_bounded_proved_writer_safe
    (budget : Nat) (m : RegionMetrics) (e : ExprForm)
    (hw : withinRegionBudget budget m = true)
    (he : e ≠ .unmodeledExpr) :
    appendImportOutcome .regionConsumer budget m e .provedWriter true = .safe := by
  unfold appendImportOutcome
  cases e with
  | unmodeledExpr => exact absurd rfl he
  | boundedCore | integralToFloating | floatingToIntegral | binaryGe
  | floatingOrCharLiteral | completeArrayCompoundLiteral =>
    simp [hw, exprAdmitted, outParamAdmitted]

theorem region_import_bounded_body_written_safe
    (budget : Nat) (m : RegionMetrics) (e : ExprForm)
    (hw : withinRegionBudget budget m = true)
    (he : e ≠ .unmodeledExpr) :
    appendImportOutcome .regionConsumer budget m e .writtenByBody true = .safe := by
  unfold appendImportOutcome
  cases e with
  | unmodeledExpr => exact absurd rfl he
  | boundedCore | integralToFloating | floatingToIntegral | binaryGe
  | floatingOrCharLiteral | completeArrayCompoundLiteral =>
    simp [hw, exprAdmitted, outParamAdmitted]

theorem region_import_custody_leak_preserved
    (budget : Nat) (m : RegionMetrics) (e : ExprForm) (o : OutParamState)
    (hw : withinRegionBudget budget m = true)
    (he : exprAdmitted .regionConsumer e = true)
    (ho : outParamAdmitted .regionConsumer o = true) :
    appendImportOutcome .regionConsumer budget m e o false = .unsafe_ := by
  unfold appendImportOutcome
  simp [hw, he, ho]

theorem safe_implies_all_obligations
    (mode : ImportMode) (budget : Nat) (m : RegionMetrics)
    (e : ExprForm) (o : OutParamState) (custodyOk : Bool)
    (hsafe : appendImportOutcome mode budget m e o custodyOk = .safe) :
    withinRegionBudget budget m = true ∧
      exprAdmitted mode e = true ∧
      outParamAdmitted mode o = true ∧
      custodyOk = true := by
  unfold appendImportOutcome at hsafe
  split at hsafe
  · cases hsafe
  · split at hsafe
    · cases hsafe
    · split at hsafe
      · cases hsafe
      · split at hsafe
        · cases hsafe
        · split at hsafe
          · rename_i hw _ he ho hc
            exact ⟨by simpa using hw, by simpa using he, by simpa using ho, hc⟩
          · cases hsafe

/-! ## 5. Pinned Fluent Bit `input_chunk_append_raw` conformance witness -/

/-- Measured metrics of Fluent Bit `046accf6`'s `input_chunk_append_raw`:
    1,590,868,483 total paths (> 2^20), widest cut 256 (≤ 1024), longest path 223 (≤ 512). -/
def pinnedAppendMetrics : RegionMetrics :=
  { maxCutWidth := 256
    longestPathOps := 223
    totalPaths := 1590868483 }

theorem pinned_append_exceeds_explicit_threshold :
    explicitPathThreshold < pinnedAppendMetrics.totalPaths := by
  decide

theorem pinned_append_base_route_t_refuses :
    appendImportOutcome .baseRouteT maxConsumerPaths pinnedAppendMetrics
      .boundedCore .writtenByBody true = .unknown := by
  decide

theorem pinned_append_verbatim_indeterminate_refuses :
    appendImportOutcome .regionConsumer maxConsumerPaths pinnedAppendMetrics
      .binaryGe .indeterminateOutParam true = .unknown := by
  decide

theorem pinned_append_initialized_region_safe :
    appendImportOutcome .regionConsumer maxConsumerPaths pinnedAppendMetrics
      .binaryGe .provedWriter true = .safe := by
  decide

end QCore.FbMblAppendRegionImport
