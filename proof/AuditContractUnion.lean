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

import QCore.ContractUnion

-- Contract Union for same-named custody contracts: algebraic & fail-closed audit.

#print axioms QCore.ContractUnion.unionOption_idem
#print axioms QCore.ContractUnion.unionOption_comm
#print axioms QCore.ContractUnion.unionOption_none_left
#print axioms QCore.ContractUnion.unionOption_none_right
#print axioms QCore.ContractUnion.unionOption_conflict_distinct
#print axioms QCore.ContractUnion.unionCountedUsers_idem
#print axioms QCore.ContractUnion.unionCountedUsers_comm
#print axioms QCore.ContractUnion.unionCountedUsers_empty_left
#print axioms QCore.ContractUnion.unionCountedUsers_empty_right
#print axioms QCore.ContractUnion.unionCountedUsers_neutral_active_conflict
#print axioms QCore.ContractUnion.unionCountedUsers_active_neutral_conflict
#print axioms QCore.ContractUnion.unionCountedUsers_distinct_active_conflict
#print axioms QCore.ContractUnion.unionSet_idem
#print axioms QCore.ContractUnion.unionSet_comm
#print axioms QCore.ContractUnion.unionSet_assoc
#print axioms QCore.ContractUnion.unionSet_monotone_left
#print axioms QCore.ContractUnion.unionSet_monotone_right
#print axioms QCore.ContractUnion.eventRegCompatible_refl
#print axioms QCore.ContractUnion.eventRegCompatible_symm
#print axioms QCore.ContractUnion.unionEventReg_idem
#print axioms QCore.ContractUnion.unionEventReg_comm_on_compatible
#print axioms QCore.ContractUnion.unionEventReg_preserves_left
#print axioms QCore.ContractUnion.unionEventReg_preserves_right
#print axioms QCore.ContractUnion.tryUnion_idem
#print axioms QCore.ContractUnion.tryUnion_paramModes_conflict
#print axioms QCore.ContractUnion.tryUnion_returnMode_conflict
#print axioms QCore.ContractUnion.tryUnion_paramKinds_conflict
#print axioms QCore.ContractUnion.tryUnion_resultKind_conflict
#print axioms QCore.ContractUnion.tryUnion_eventReg_conflict
#print axioms QCore.ContractUnion.tryUnion_preserves_custody
#print axioms QCore.ContractUnion.tryUnion_preserves_facets
#print axioms QCore.ContractUnion.tryUnion_conflict_symm
