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

import QCore.ResultHolderDestructorEffect

/-! Audited companion to CG10-RESULT-HOLDER-DESTRUCTOR-MEMBER-EFFECT
(gateway rules 13e, 38j, 74a, 74aa). -/

-- Negative fail-closed control theorems.
#print axioms QCore.ResultHolderDestructorEffect.plain_q_free_with_linked_member_is_not_safe
#print axioms QCore.ResultHolderDestructorEffect.raw_flat_free_with_linked_member_is_unsafe
#print axioms QCore.ResultHolderDestructorEffect.separate_member_free_then_member_releasing_destructor_is_not_safe
#print axioms QCore.ResultHolderDestructorEffect.separate_member_free_then_declared_destructor_is_not_safe
#print axioms QCore.ResultHolderDestructorEffect.uncontracted_destructor_always_unknown
#print axioms QCore.ResultHolderDestructorEffect.linked_fields_refuse_destructor_without_premise

-- Positive control theorems.
#print axioms QCore.ResultHolderDestructorEffect.independent_release_without_store_is_safe
#print axioms QCore.ResultHolderDestructorEffect.balanced_holder_without_member_retention_is_safe

-- Master fail-closed soundness and bridge to rule 74a.
#print axioms QCore.ResultHolderDestructorEffect.soundness_fail_closed
#print axioms QCore.ResultHolderDestructorEffect.leak_is_never_safe
#print axioms QCore.ResultHolderDestructorEffect.double_release_is_never_safe
#print axioms QCore.ResultHolderDestructorEffect.derived_result_holder_requires_destructor_premise
