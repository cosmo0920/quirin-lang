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

import QCore.CtLegacyCRefusalCompleteness

-- Card `PR-BOUNDARY`: audit of legacy-C fail-closed refusal completeness for
-- CT40, CT43, and CT45 (four-value verdict join, all-paths fail-closed closure,
-- and per-unit completeness theorems).

-- Four-value verdict join
#print axioms QCore.CtLegacyCRefusalCompleteness.joinVerdict_rank_left
#print axioms QCore.CtLegacyCRefusalCompleteness.joinVerdict_rank_right
#print axioms QCore.CtLegacyCRefusalCompleteness.foldl_joinVerdict_monotone
#print axioms QCore.CtLegacyCRefusalCompleteness.foldl_joinVerdict_mem_le
#print axioms QCore.CtLegacyCRefusalCompleteness.foldl_joinVerdict_le_of_all_le
#print axioms QCore.CtLegacyCRefusalCompleteness.joinAll_never_safe_of_mem_unknown
#print axioms QCore.CtLegacyCRefusalCompleteness.joinAll_eq_unknown_of_mem_unknown_no_unsafe

-- All-paths fail-closed closure
#print axioms QCore.CtLegacyCRefusalCompleteness.transfer_preserves_imprecision
#print axioms QCore.CtLegacyCRefusalCompleteness.foldl_transfer_preserves_imprecision
#print axioms QCore.CtLegacyCRefusalCompleteness.close_preserves_precise
#print axioms QCore.CtLegacyCRefusalCompleteness.unsupported_anywhere_in_path_never_certifies

-- CT40
#print axioms QCore.CtLegacyCRefusalCompleteness.ct40_publication_never_certifies_any_base
#print axioms QCore.CtLegacyCRefusalCompleteness.ct40_any_path_containing_publication_never_certifies
#print axioms QCore.CtLegacyCRefusalCompleteness.ct40_unit_joins_to_unknown
#print axioms QCore.CtLegacyCRefusalCompleteness.ct40_qualifier_invariance

-- CT43
#print axioms QCore.CtLegacyCRefusalCompleteness.ct43_unit_joins_to_unknown
#print axioms QCore.CtLegacyCRefusalCompleteness.ct43_safe_sibling_never_rescues_unit
#print axioms QCore.CtLegacyCRefusalCompleteness.ct43_owned_local_control_never_certifies

-- CT45
#print axioms QCore.CtLegacyCRefusalCompleteness.ct45_contract_required_or_unknown
#print axioms QCore.CtLegacyCRefusalCompleteness.ct45_uncontracted_path_never_certifies
