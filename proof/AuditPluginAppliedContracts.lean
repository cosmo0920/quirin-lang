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

import QCore.PluginAppliedContracts

/-! Card **W45-PLUGIN-LINK-CFG-PREMISE**: audit of transfer-recorded
`applied_contracts` completeness across all contracted lowering routes and
verdict propagation in `user_plugins::fold_unit`.

Four directions are audited:
1. Every admitted lowering route (`ContractCall`, nested calls, `ElementStore`
   inner call, `ElementRelease`, `SubObjectStore` inner call, `SelfInitCall`,
   `TrackedSelfInit`, `CellProtocolStep` protocol hosts) enters
   `appliedContracts`.
2. Refused and uncontracted steps add nothing to `appliedContracts`.
3. `foldUnit` propagates every bound contract's non-`Safe` verdict to every
   caller that applied it, while leaving refused-only traces at the host
   verdict.
4. Witness separation showing `appliedContracts` catches an `ElementRelease`
   binding that the legacy `ContractCall`-only scanner missed. -/

-- 1. Lowering-route coverage.
#print axioms QCore.PluginAppliedContracts.mem_appliedContracts_iff
#print axioms QCore.PluginAppliedContracts.admitted_contractCall_recorded
#print axioms QCore.PluginAppliedContracts.admitted_nestedCall_recorded
#print axioms QCore.PluginAppliedContracts.admitted_elementStoreCall_recorded
#print axioms QCore.PluginAppliedContracts.admitted_elementRelease_recorded
#print axioms QCore.PluginAppliedContracts.admitted_subObjectStoreCall_recorded
#print axioms QCore.PluginAppliedContracts.admitted_selfInitCall_recorded
#print axioms QCore.PluginAppliedContracts.admitted_trackedSelfInit_recorded
#print axioms QCore.PluginAppliedContracts.admitted_cellProtocolStep_recorded

-- 2. Refused and uncontracted exclusion.
#print axioms QCore.PluginAppliedContracts.refused_contractCall_not_applied
#print axioms QCore.PluginAppliedContracts.refused_elementStoreCall_not_applied
#print axioms QCore.PluginAppliedContracts.refused_elementRelease_not_applied
#print axioms QCore.PluginAppliedContracts.refused_subObjectStoreCall_not_applied
#print axioms QCore.PluginAppliedContracts.refused_selfInitCall_not_applied
#print axioms QCore.PluginAppliedContracts.refused_trackedSelfInit_not_applied
#print axioms QCore.PluginAppliedContracts.refused_cellProtocolStep_not_applied
#print axioms QCore.PluginAppliedContracts.uncontracted_not_applied

-- 3. Verdict propagation in `foldUnit`.
#print axioms QCore.PluginAppliedContracts.foldUnit_ge_host
#print axioms QCore.PluginAppliedContracts.foldUnit_ge_bound_verdict
#print axioms QCore.PluginAppliedContracts.foldUnit_non_safe_of_non_safe_binding
#print axioms QCore.PluginAppliedContracts.foldUnit_empty_eq_host
#print axioms QCore.PluginAppliedContracts.foldUnit_refused_trace_eq_host

-- 4. Witness separation from legacy `ContractCall`-only scanner.
#print axioms QCore.PluginAppliedContracts.legacy_scanner_misses_elementRelease
#print axioms QCore.PluginAppliedContracts.appliedContracts_catches_elementRelease
