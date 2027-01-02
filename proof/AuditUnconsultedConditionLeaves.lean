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

import QCore.UnconsultedConditionLeaves

/-! Audited companion to CG04-UNCONSULTED-CONDITION-LEAVES. -/

#print axioms QCore.UnconsultedConditionLeaves.unconsulted_fallback_is_unknown
#print axioms QCore.UnconsultedConditionLeaves.indirect_call_in_condition_refused
#print axioms QCore.UnconsultedConditionLeaves.uncontracted_call_in_condition_refused
#print axioms QCore.UnconsultedConditionLeaves.braced_or_stmt_expr_in_condition_refused
#print axioms QCore.UnconsultedConditionLeaves.pointer_arith_deref_in_condition_refused
#print axioms QCore.UnconsultedConditionLeaves.unsplit_custody_call_in_condition_refused
#print axioms QCore.UnconsultedConditionLeaves.unmodeled_other_leaf_refused
#print axioms QCore.UnconsultedConditionLeaves.split_acquisition_with_leak_is_unsafe
#print axioms QCore.UnconsultedConditionLeaves.split_acquisition_in_switch_refused
#print axioms QCore.UnconsultedConditionLeaves.split_acquisition_discharged_non_switch_safe
#print axioms QCore.UnconsultedConditionLeaves.contracted_borrowed_call_certifies_safe
#print axioms QCore.UnconsultedConditionLeaves.null_test_certifies_safe
#print axioms QCore.UnconsultedConditionLeaves.safe_only_for_admitted_leaves
#print axioms QCore.UnconsultedConditionLeaves.alignment_with_condition_acquisition_unsplit_refused
#print axioms QCore.UnconsultedConditionLeaves.alignment_with_condition_acquisition_leaf_route
