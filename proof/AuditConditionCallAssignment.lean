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

import QCore.ConditionCallAssignment

/-! Audited companion to W44-CONDITION-CALL-ASSIGNMENT. -/

#print axioms QCore.ConditionCallAssignment.vectors_hold
#print axioms QCore.ConditionCallAssignment.reread_always_refuses
#print axioms QCore.ConditionCallAssignment.union_or_untyped_always_refuses
#print axioms QCore.ConditionCallAssignment.custody_formal_always_refuses
#print axioms QCore.ConditionCallAssignment.descriptor_refuses_resource_free
#print axioms QCore.ConditionCallAssignment.non_local_never_admits_custody_result
#print axioms QCore.ConditionCallAssignment.scalar_store_only_for_none_result
#print axioms QCore.ConditionCallAssignment.formal_admission_is_resource_free
#print axioms QCore.ConditionCallAssignment.pointer_scalar_store_catches_dead_or_null_base
#print axioms QCore.ConditionCallAssignment.pointer_scalar_store_admits_live_base
#print axioms QCore.ConditionCallAssignment.neutral_residual_preserves_both_edges
#print axioms QCore.ConditionCallAssignment.local_rule_preserved
