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

import QCore.ContractInheritFlbStringBodies

/-! Audited companion to card `CONTRACT-INHERIT-FLB-STRING-ASSUMPTIONS`. -/

#print axioms QCore.ContractInheritFlbStringBodies.static_inline_is_eligible
#print axioms QCore.ContractInheritFlbStringBodies.external_inline_never_publishes_summary
#print axioms QCore.ContractInheritFlbStringBodies.strndup_shape_discharges_inherited_contract
#print axioms QCore.ContractInheritFlbStringBodies.strdup_shape_discharges_inherited_contract
#print axioms QCore.ContractInheritFlbStringBodies.w4_and_inherited_agree_on_valid_flb_strings
#print axioms QCore.ContractInheritFlbStringBodies.leaking_body_never_safe
#print axioms QCore.ContractInheritFlbStringBodies.leaking_body_fails_closed_for_callers_when_body_checked
#print axioms QCore.ContractInheritFlbStringBodies.borrowing_return_mismatch_withdrawn
#print axioms QCore.ContractInheritFlbStringBodies.releasing_param_mismatch_withdrawn
#print axioms QCore.ContractInheritFlbStringBodies.null_only_mismatch_withdrawn
#print axioms QCore.ContractInheritFlbStringBodies.unmodeled_body_fails_closed_when_body_checked
#print axioms QCore.ContractInheritFlbStringBodies.external_inline_never_discharges_w4
#print axioms QCore.ContractInheritFlbStringBodies.body_checked_soundness
