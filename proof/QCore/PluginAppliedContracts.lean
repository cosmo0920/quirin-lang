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

import QCore.VerdictSemigroup

/-!
# Plugin link callee-chain completeness over CFG transfer

Card **W45-PLUGIN-LINK-CFG-PREMISE**: formal model of
`LegacyFunctionSummary::applied_contracts` (recorded during CFG transfer in
`crates/qcore-c-gateway/src/legacy_transfer.rs`) and `user_plugins::fold_unit`
(`crates/qcore-audit/src/user_plugins.rs`).

## What is proved

1. **Lowering-route coverage.** Every admitted transfer step across all
   contracted lowering routes (`ContractCall`, admitted nested calls,
   `ElementStore`'s inner call, `ElementRelease`, `SubObjectStore`'s inner call,
   `SelfInitCall`, `TrackedSelfInit`, and `CellProtocolStep` protocol hosts)
   records its applied contract name(s) in `appliedContracts`.
2. **Fail-closed exclusion of unapplied calls.** Refused and uncontracted steps
   record no contract name in `appliedContracts`.
3. **Verdict propagation across every route.** `foldUnit` joins the checker
   verdict of every bound contract in `appliedContracts` into the caller's own
   verdict. Whenever a caller applies a bound contract through *any* admitted
   lowering route, the bound contract's verdict is below the folded verdict,
   and a non-`Safe` binding keeps the caller non-`Safe`.
4. **Separation from the old CFG-`ContractCall`-only scanner.** A witness CFG
   containing an admitted `ElementRelease` shows that scanning only
   `ContractCall` nodes misses the bound contract and publishes `Safe`, whereas
   transfer-recorded `appliedContracts` links it and publishes `Pending`.
-/

namespace QCore.PluginAppliedContracts

open QCore.VerdictSemigroup
open QCore.VerdictSemigroup.V

/-- A contract lowering route encountered during CFG transfer. -/
inductive TransferStep where
  /-- Direct `LegacyInstruction::ContractCall` (with admitted nested calls). -/
  | contractCall (callee : String) (nested : List String) (admitted : Bool)
  /-- `LegacyInstruction::ElementStore` carrying an inner `ContractCall`. -/
  | elementStoreCall (callee : String) (nested : List String) (admitted : Bool)
  /-- `LegacyInstruction::ElementRelease` (collection or formal array). -/
  | elementRelease (callee : String) (admitted : Bool)
  /-- `LegacyInstruction::SubObjectStore` carrying an inner `ContractCall`. -/
  | subObjectStoreCall (callee : String) (nested : List String) (admitted : Bool)
  /-- `LegacyInstruction::SelfInitCall`. -/
  | selfInitCall (callee : String) (admitted : Bool)
  /-- `LegacyInstruction::TrackedSelfInit`. -/
  | trackedSelfInit (callee : String) (admitted : Bool)
  /-- `LegacyInstruction::CellProtocolStep` consulting protocol host contracts. -/
  | cellProtocolStep (hosts : List String) (admitted : Bool)
  /-- Uncontracted call or non-contract instruction (applies no contract). -/
  | uncontracted
  deriving DecidableEq, Repr

/-- The contract names actually applied by a single transfer step. -/
def stepApplied : TransferStep → List String
  | .contractCall c nested true => c :: nested
  | .elementStoreCall c nested true => c :: nested
  | .elementRelease c true => [c]
  | .subObjectStoreCall c nested true => c :: nested
  | .selfInitCall c true => [c]
  | .trackedSelfInit c true => [c]
  | .cellProtocolStep hosts true => hosts
  | _ => []

/-- The contracts recorded in `LegacyFunctionSummary::applied_contracts` across
a function's executed CFG transfer trace. -/
def appliedContracts (trace : List TransferStep) : List String :=
  trace.flatMap stepApplied

/-- The pre-card CFG scanner that inspected only `LegacyInstruction::ContractCall`
nodes (ignoring `ElementRelease`, `ElementStore`, `SubObjectStore`,
`SelfInitCall`, `TrackedSelfInit`, and `CellProtocolStep`). -/
def legacyCfgContractCalls (trace : List TransferStep) : List String :=
  trace.flatMap fun
    | .contractCall c nested _ => c :: nested
    | _ => []

/-- A plugin binding maps a contract name to the verdicts of all checker
bindings attached to it (empty if unbound). -/
abbrev PluginBindings := String → List V

/-- `user_plugins::fold_unit`: join the host's own function verdict with the
verdicts of every checker binding attached to every contract in `applied`. -/
def foldUnit (bindings : PluginBindings) (host : V) (applied : List String) : V :=
  (applied.flatMap bindings).foldl V.join host

-- ==========================================================================
-- 1. Lowering-route coverage
-- ==========================================================================

theorem mem_appliedContracts_iff {trace : List TransferStep} {name : String} :
    name ∈ appliedContracts trace ↔ ∃ s ∈ trace, name ∈ stepApplied s := by
  simp [appliedContracts]

theorem admitted_contractCall_recorded {trace : List TransferStep}
    {c : String} {nested : List String}
    (h : TransferStep.contractCall c nested true ∈ trace) :
    c ∈ appliedContracts trace := by
  rw [mem_appliedContracts_iff]
  exact ⟨.contractCall c nested true, h, by simp [stepApplied]⟩

theorem admitted_nestedCall_recorded {trace : List TransferStep}
    {c n : String} {nested : List String}
    (h : TransferStep.contractCall c nested true ∈ trace)
    (hn : n ∈ nested) :
    n ∈ appliedContracts trace := by
  rw [mem_appliedContracts_iff]
  exact ⟨.contractCall c nested true, h, by simp [stepApplied, hn]⟩

theorem admitted_elementStoreCall_recorded {trace : List TransferStep}
    {c : String} {nested : List String}
    (h : TransferStep.elementStoreCall c nested true ∈ trace) :
    c ∈ appliedContracts trace := by
  rw [mem_appliedContracts_iff]
  exact ⟨.elementStoreCall c nested true, h, by simp [stepApplied]⟩

theorem admitted_elementRelease_recorded {trace : List TransferStep} {c : String}
    (h : TransferStep.elementRelease c true ∈ trace) :
    c ∈ appliedContracts trace := by
  rw [mem_appliedContracts_iff]
  exact ⟨.elementRelease c true, h, by simp [stepApplied]⟩

theorem admitted_subObjectStoreCall_recorded {trace : List TransferStep}
    {c : String} {nested : List String}
    (h : TransferStep.subObjectStoreCall c nested true ∈ trace) :
    c ∈ appliedContracts trace := by
  rw [mem_appliedContracts_iff]
  exact ⟨.subObjectStoreCall c nested true, h, by simp [stepApplied]⟩

theorem admitted_selfInitCall_recorded {trace : List TransferStep} {c : String}
    (h : TransferStep.selfInitCall c true ∈ trace) :
    c ∈ appliedContracts trace := by
  rw [mem_appliedContracts_iff]
  exact ⟨.selfInitCall c true, h, by simp [stepApplied]⟩

theorem admitted_trackedSelfInit_recorded {trace : List TransferStep} {c : String}
    (h : TransferStep.trackedSelfInit c true ∈ trace) :
    c ∈ appliedContracts trace := by
  rw [mem_appliedContracts_iff]
  exact ⟨.trackedSelfInit c true, h, by simp [stepApplied]⟩

theorem admitted_cellProtocolStep_recorded {trace : List TransferStep}
    {hosts : List String} {hName : String}
    (h : TransferStep.cellProtocolStep hosts true ∈ trace)
    (hh : hName ∈ hosts) :
    hName ∈ appliedContracts trace := by
  rw [mem_appliedContracts_iff]
  exact ⟨.cellProtocolStep hosts true, h, by simp [stepApplied, hh]⟩

-- ==========================================================================
-- 2. Refused and uncontracted steps add nothing
-- ==========================================================================

theorem refused_contractCall_not_applied (c : String) (nested : List String) :
    stepApplied (.contractCall c nested false) = [] := rfl

theorem refused_elementStoreCall_not_applied (c : String) (nested : List String) :
    stepApplied (.elementStoreCall c nested false) = [] := rfl

theorem refused_elementRelease_not_applied (c : String) :
    stepApplied (.elementRelease c false) = [] := rfl

theorem refused_subObjectStoreCall_not_applied (c : String) (nested : List String) :
    stepApplied (.subObjectStoreCall c nested false) = [] := rfl

theorem refused_selfInitCall_not_applied (c : String) :
    stepApplied (.selfInitCall c false) = [] := rfl

theorem refused_trackedSelfInit_not_applied (c : String) :
    stepApplied (.trackedSelfInit c false) = [] := rfl

theorem refused_cellProtocolStep_not_applied (hosts : List String) :
    stepApplied (.cellProtocolStep hosts false) = [] := rfl

theorem uncontracted_not_applied :
    stepApplied .uncontracted = [] := rfl

-- ==========================================================================
-- 3. Verdict propagation in `foldUnit`
-- ==========================================================================

private theorem foldl_join_init_le (xs : List V) (init : V) :
    init.rank ≤ (xs.foldl V.join init).rank := by
  induction xs generalizing init with
  | nil => exact Nat.le_refl _
  | cons x xs ih =>
    simp only [List.foldl]
    exact Nat.le_trans (le_join_left init x) (ih (V.join init x))

private theorem foldl_join_mem_le {xs : List V} {v : V} (init : V) (hv : v ∈ xs) :
    v.rank ≤ (xs.foldl V.join init).rank := by
  induction xs generalizing init with
  | nil => cases hv
  | cons x xs ih =>
    simp only [List.foldl]
    cases hv with
    | head =>
      exact Nat.le_trans (le_join_right init v) (foldl_join_init_le xs (V.join init v))
    | tail _ hmem =>
      exact ih (V.join init x) hmem

theorem foldUnit_ge_host (bindings : PluginBindings) (host : V) (applied : List String) :
    host.rank ≤ (foldUnit bindings host applied).rank :=
  foldl_join_init_le (applied.flatMap bindings) host

theorem foldUnit_ge_bound_verdict {bindings : PluginBindings} {host : V}
    {applied : List String} {c : String} {v : V}
    (hc : c ∈ applied) (hv : v ∈ bindings c) :
    v.rank ≤ (foldUnit bindings host applied).rank := by
  apply foldl_join_mem_le
  exact List.mem_flatMap.mpr ⟨c, hc, hv⟩

theorem foldUnit_non_safe_of_non_safe_binding {bindings : PluginBindings} {host : V}
    {trace : List TransferStep} {s : TransferStep} {c : String} {v : V}
    (hs : s ∈ trace) (hc : c ∈ stepApplied s) (hv : v ∈ bindings c) (hne : v ≠ .safe) :
    foldUnit bindings host (appliedContracts trace) ≠ .safe := by
  intro hsafe
  have hmem : c ∈ appliedContracts trace :=
    mem_appliedContracts_iff.mpr ⟨s, hs, hc⟩
  have hle : v.rank ≤ (foldUnit bindings host (appliedContracts trace)).rank :=
    foldUnit_ge_bound_verdict hmem hv
  rw [hsafe] at hle
  cases v with
  | safe => exact hne rfl
  | pending => simp [V.rank] at hle
  | unknown => simp [V.rank] at hle
  | provisionalUnsafe => simp [V.rank] at hle

theorem foldUnit_empty_eq_host (bindings : PluginBindings) (host : V) :
    foldUnit bindings host [] = host := rfl

theorem foldUnit_refused_trace_eq_host (bindings : PluginBindings) (host : V)
    {trace : List TransferStep}
    (href : ∀ s ∈ trace, stepApplied s = []) :
    foldUnit bindings host (appliedContracts trace) = host := by
  have hempty : appliedContracts trace = [] := by
    unfold appliedContracts
    induction trace with
    | nil => rfl
    | cons s rest ih =>
      simp [href s List.mem_cons_self, ih (fun x hx => href x (List.mem_cons_of_mem s hx))]
  rw [hempty]
  rfl

-- ==========================================================================
-- 4. Witness: non-`ContractCall` route (`ElementRelease`) caught by
--    `appliedContracts` and missed by the old `ContractCall`-only scanner
-- ==========================================================================

private def elemReleaseTrace : List TransferStep :=
  [.elementRelease "acme_elem_free" true]

private def pendingBinding : PluginBindings :=
  fun name => if name == "acme_elem_free" then [.pending] else []

theorem legacy_scanner_misses_elementRelease :
    foldUnit pendingBinding .safe (legacyCfgContractCalls elemReleaseTrace) = .safe := by
  decide

theorem appliedContracts_catches_elementRelease :
    foldUnit pendingBinding .safe (appliedContracts elemReleaseTrace) = .pending := by
  decide

end QCore.PluginAppliedContracts
