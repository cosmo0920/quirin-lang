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

import QCore.ConditionCallUncontracted

/-! Audited companion to `W44-CONDITION-CALL-UNCONTRACTED`. -/

-- Verdict lattice helpers.
#print axioms QCore.ConditionCallUncontracted.joinStatus_safe_left
#print axioms QCore.ConditionCallUncontracted.joinStatus_safe_right
#print axioms QCore.ConditionCallUncontracted.joinStatus_unknown_never_safe
#print axioms QCore.ConditionCallUncontracted.joinStatus_safe_unknown

-- Rule 63 (2) attribution formatting.
#print axioms QCore.ConditionCallUncontracted.attributedDescription_branch
#print axioms QCore.ConditionCallUncontracted.attributedDescription_loop
#print axioms QCore.ConditionCallUncontracted.attributedDescription_forLoop
#print axioms QCore.ConditionCallUncontracted.attributedDescription_doWhile
#print axioms QCore.ConditionCallUncontracted.attributedDescription_switch_none

-- Core fail-closed soundness theorems.
#print axioms QCore.ConditionCallUncontracted.uncontracted_call_never_admitted
#print axioms QCore.ConditionCallUncontracted.uncontracted_condition_never_admitted
#print axioms QCore.ConditionCallUncontracted.uncontracted_condition_status_unknown
#print axioms QCore.ConditionCallUncontracted.uncontracted_condition_function_never_safe
#print axioms QCore.ConditionCallUncontracted.clean_function_with_uncontracted_condition_is_unknown
#print axioms QCore.ConditionCallUncontracted.named_attribution_preserves_unknown

-- Position-, connective-, and function-pointer controls.
#print axioms QCore.ConditionCallUncontracted.if_uncontracted_is_named_refusal
#print axioms QCore.ConditionCallUncontracted.while_uncontracted_is_named_refusal
#print axioms QCore.ConditionCallUncontracted.for_uncontracted_is_named_refusal
#print axioms QCore.ConditionCallUncontracted.doWhile_uncontracted_is_named_refusal
#print axioms QCore.ConditionCallUncontracted.short_circuit_and_rhs_uncontracted_never_safe
#print axioms QCore.ConditionCallUncontracted.short_circuit_or_rhs_uncontracted_never_safe
#print axioms QCore.ConditionCallUncontracted.ternary_else_uncontracted_never_safe
#print axioms QCore.ConditionCallUncontracted.function_pointer_keeps_generic_refusal
#print axioms QCore.ConditionCallUncontracted.function_pointer_never_safe

-- Positive controls.
#print axioms QCore.ConditionCallUncontracted.contracted_borrowed_condition_admits
#print axioms QCore.ConditionCallUncontracted.contracted_borrowed_condition_certifies_safe
#print axioms QCore.ConditionCallUncontracted.summarised_local_condition_admits
#print axioms QCore.ConditionCallUncontracted.summarised_local_condition_certifies_safe
#print axioms QCore.ConditionCallUncontracted.contracted_short_circuit_and_certifies_safe
#print axioms QCore.ConditionCallUncontracted.contracted_short_circuit_or_certifies_safe

-- Concrete conformance witness.
#print axioms QCore.ConditionCallUncontracted.concrete_condition_call_uncontracted_witness
