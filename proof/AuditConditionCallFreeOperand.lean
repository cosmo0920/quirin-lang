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

import QCore.ConditionCallFreeOperand

/-! Audited companion to `W44-CONDITION-CALL-FREE-OPERAND`. -/

-- Verdict lattice helpers.
#print axioms QCore.ConditionCallFreeOperand.joinStatus_safe_left
#print axioms QCore.ConditionCallFreeOperand.joinStatus_safe_right
#print axioms QCore.ConditionCallFreeOperand.joinStatus_unknown_never_safe
#print axioms QCore.ConditionCallFreeOperand.joinStatus_safe_unknown

-- Leaf and whole-condition admission soundness theorems.
#print axioms QCore.ConditionCallFreeOperand.leafAdmitted_callFree_refused
#print axioms QCore.ConditionCallFreeOperand.leafAdmitted_modeledCall_true
#print axioms QCore.ConditionCallFreeOperand.leafAdmitted_callFree_iff
#print axioms QCore.ConditionCallFreeOperand.foldLeafDecisions_admitted_iff
#print axioms QCore.ConditionCallFreeOperand.conditionAdmitted_iff_all_leaves_admitted
#print axioms QCore.ConditionCallFreeOperand.refused_call_free_leaf_refuses_condition
#print axioms QCore.ConditionCallFreeOperand.foldLeafDecisions_append_admitted

-- Enclosing function verdict join theorems.
#print axioms QCore.ConditionCallFreeOperand.verdict_never_safe_when_any_call_free_refused
#print axioms QCore.ConditionCallFreeOperand.clean_verdict_is_unknown_when_any_call_free_refused
#print axioms QCore.ConditionCallFreeOperand.all_admitted_clean_certifies_safe

-- Concrete negative and positive short-circuit control theorems.
#print axioms QCore.ConditionCallFreeOperand.and_left_refused_call_free_is_unknown
#print axioms QCore.ConditionCallFreeOperand.and_right_refused_call_free_is_unknown
#print axioms QCore.ConditionCallFreeOperand.or_left_refused_call_free_is_unknown
#print axioms QCore.ConditionCallFreeOperand.or_right_refused_call_free_is_unknown
#print axioms QCore.ConditionCallFreeOperand.and_null_check_left_of_call_certifies_safe
#print axioms QCore.ConditionCallFreeOperand.and_scalar_cmp_left_of_call_certifies_safe
#print axioms QCore.ConditionCallFreeOperand.and_scalar_cmp_right_of_call_certifies_safe
#print axioms QCore.ConditionCallFreeOperand.or_scalar_cmp_left_of_call_certifies_safe

-- Concrete conformance witness.
#print axioms QCore.ConditionCallFreeOperand.concrete_condition_call_free_operand_witness
