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

import QCore.ValueConnectiveResiduals

/-! Audited companion to CG06-VALUE-CONNECTIVE-RESIDUALS (gateway rules 10z, 11m). -/

#print axioms QCore.ValueConnectiveResiduals.joinVerdict_safe_iff
#print axioms QCore.ValueConnectiveResiduals.joinVerdict_comm
#print axioms QCore.ValueConnectiveResiduals.joinVerdict_non_safe_left
#print axioms QCore.ValueConnectiveResiduals.joinVerdict_non_safe_right
#print axioms QCore.ValueConnectiveResiduals.functionVerdict_non_safe_if_any_non_safe
#print axioms QCore.ValueConnectiveResiduals.loweringDecision_safe_iff
#print axioms QCore.ValueConnectiveResiduals.uncontracted_arm_refused
#print axioms QCore.ValueConnectiveResiduals.refused_condition_is_unknown
#print axioms QCore.ValueConnectiveResiduals.omitted_middle_impure_always_unknown
#print axioms QCore.ValueConnectiveResiduals.non_transparent_position_refused
#print axioms QCore.ValueConnectiveResiduals.leaf_budget_exceeded_refused
#print axioms QCore.ValueConnectiveResiduals.sibling_effect_without_composition_refused
#print axioms QCore.ValueConnectiveResiduals.partial_release_or_one_arm_leak_never_safe
#print axioms QCore.ValueConnectiveResiduals.merged_identities_release_refused
#print axioms QCore.ValueConnectiveResiduals.pure_scalar_conditional_safe
#print axioms QCore.ValueConnectiveResiduals.pure_scalar_conjunction_safe
