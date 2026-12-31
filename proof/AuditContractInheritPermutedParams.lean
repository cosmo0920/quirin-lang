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

import QCore.ContractInheritPermutedParams

#print axioms QCore.ContractInheritPermutedParams.hasPermutedParamName_eq_false_iff
#print axioms QCore.ContractInheritPermutedParams.renameWord_at_parent_index
#print axioms QCore.ContractInheritPermutedParams.renameWord_injective_on_parent_params
#print axioms QCore.ContractInheritPermutedParams.renameWord_never_maps_to_other_parent_index
#print axioms QCore.ContractInheritPermutedParams.renameWord_never_maps_to_other_parent_param
#print axioms QCore.ContractInheritPermutedParams.map_renameWord_injective_on_parent_params
#print axioms QCore.ContractInheritPermutedParams.renameClauses_injective_on_parent_param_clauses
#print axioms QCore.ContractInheritPermutedParams.renameClauses_never_maps_parent_param_to_other_index
#print axioms QCore.ContractInheritPermutedParams.guardedRenameClauses_sound
#print axioms QCore.ContractInheritPermutedParams.same_names_admitted
#print axioms QCore.ContractInheritPermutedParams.fresh_names_admitted
#print axioms QCore.ContractInheritPermutedParams.swap_refused
#print axioms QCore.ContractInheritPermutedParams.cyclic3_refused
