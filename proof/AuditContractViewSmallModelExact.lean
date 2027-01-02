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

import QCore.ContractViewSmallModelExact

-- Card `CONTRACT-VIEW-SMALL-MODEL-UNPROVED`: exactness (soundness and
-- completeness / small-model property) of the view-entailment decision
-- procedure `qcore_contract::contract_views::entails`.

-- Fragment semantics and preservation under per-component compression.
#print axioms QCore.ContractViewSmallModelExact.eval_congr
#print axioms QCore.ContractViewSmallModelExact.nonName_eval_mem_literals
#print axioms QCore.ContractViewSmallModelExact.nameComparisons_mem_names
#print axioms QCore.ContractViewSmallModelExact.eval_preserved_of_compression
#print axioms QCore.ContractViewSmallModelExact.compressEnv_mem_domain
#print axioms QCore.ContractViewSmallModelExact.compressEnv_eq_of_mem
#print axioms QCore.ContractViewSmallModelExact.compressEnv_not_mem_of_not_mem
#print axioms QCore.ContractViewSmallModelExact.compressEnv_eq_iff

-- Small-model soundness, completeness, and exactness over unbounded integers.
#print axioms QCore.ContractViewSmallModelExact.smallModel_preserves_holds
#print axioms QCore.ContractViewSmallModelExact.smallModel_sound
#print axioms QCore.ContractViewSmallModelExact.smallModel_complete
#print axioms QCore.ContractViewSmallModelExact.smallModel_exact

-- Computable finite-domain enumerator exactness.
#print axioms QCore.ContractViewSmallModelExact.checkAllAssignments_eq_true_iff
#print axioms QCore.ContractViewSmallModelExact.enumerator_decides_boundedEntails
#print axioms QCore.ContractViewSmallModelExact.decision_procedure_exact

-- Cone of influence, dropped premises, and load-bearing fresh-value lower bound.
#print axioms QCore.ContractViewSmallModelExact.dropping_premises_sound
#print axioms QCore.ContractViewSmallModelExact.cone_of_influence_exact_of_sat
#print axioms QCore.ContractViewSmallModelExact.unsatisfiable_disjoint_premise_fails_closed
#print axioms QCore.ContractViewSmallModelExact.fresh_value_count_is_load_bearing

-- Fail-closed budgeted decision wrapper.
#print axioms QCore.ContractViewSmallModelExact.decideWithBudget_proved_sound
#print axioms QCore.ContractViewSmallModelExact.decideWithBudget_refuted_sound
#print axioms QCore.ContractViewSmallModelExact.decideWithBudget_fails_closed_over_budget
