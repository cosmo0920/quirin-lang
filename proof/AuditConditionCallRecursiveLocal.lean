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

import QCore.ConditionCallRecursiveLocal

/-! Audited companion to `W44-CONDITION-CALL-RECURSIVE-LOCAL`. -/

-- Verdict lattice helpers.
#print axioms QCore.ConditionCallRecursiveLocal.joinStatus_safe_left
#print axioms QCore.ConditionCallRecursiveLocal.joinStatus_safe_right
#print axioms QCore.ConditionCallRecursiveLocal.joinStatus_unknown_never_safe
#print axioms QCore.ConditionCallRecursiveLocal.joinStatus_safe_unknown

-- Call-graph classification theorems.
#print axioms QCore.ConditionCallRecursiveLocal.empty_enclosing_is_recursive_local
#print axioms QCore.ConditionCallRecursiveLocal.empty_enclosing_classifies_recursive
#print axioms QCore.ConditionCallRecursiveLocal.external_callee_not_recursive_local
#print axioms QCore.ConditionCallRecursiveLocal.external_callee_classifies_declared
#print axioms QCore.ConditionCallRecursiveLocal.direct_self_recursion_is_recursive_local
#print axioms QCore.ConditionCallRecursiveLocal.direct_self_recursion_classifies_recursive
#print axioms QCore.ConditionCallRecursiveLocal.mutual_recursion_one_hop_is_recursive_local
#print axioms QCore.ConditionCallRecursiveLocal.mutual_recursion_one_hop_classifies_recursive
#print axioms QCore.ConditionCallRecursiveLocal.acyclic_local_helper_classifies_validated

-- Condition-call desugaring boundary theorems.
#print axioms QCore.ConditionCallRecursiveLocal.recursive_local_always_refuses
#print axioms QCore.ConditionCallRecursiveLocal.provisional_neutral_never_admits_recursive_local
#print axioms QCore.ConditionCallRecursiveLocal.recursive_local_condition_never_safe
#print axioms QCore.ConditionCallRecursiveLocal.clean_body_with_recursive_local_condition_is_unknown
#print axioms QCore.ConditionCallRecursiveLocal.admitted_iff
#print axioms QCore.ConditionCallRecursiveLocal.validated_local_helper_admitted_and_safe

-- Concrete negative and positive control theorems.
#print axioms QCore.ConditionCallRecursiveLocal.direct_self_recursion_if_refuses
#print axioms QCore.ConditionCallRecursiveLocal.direct_self_recursion_while_refuses
#print axioms QCore.ConditionCallRecursiveLocal.mutual_recursion_if_refuses
#print axioms QCore.ConditionCallRecursiveLocal.recursive_tracked_pointer_helper_refuses
#print axioms QCore.ConditionCallRecursiveLocal.acyclic_local_helper_admitted_if_and_while

-- Concrete conformance witness.
#print axioms QCore.ConditionCallRecursiveLocal.concrete_condition_call_recursive_local_witness
