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

import QCore.PointerStoreSelfOrNeutral

/-! Audited companion to K3-SELF-OR-LITERAL-ERRMSG-STORE (gateway rule 10v amended). -/

#print axioms QCore.PointerStoreSelfOrNeutral.not_a_conditional_refuses
#print axioms QCore.PointerStoreSelfOrNeutral.another_condition_refuses
#print axioms QCore.PointerStoreSelfOrNeutral.no_own_arm_refuses
#print axioms QCore.PointerStoreSelfOrNeutral.a_non_neutral_other_arm_refuses
#print axioms QCore.PointerStoreSelfOrNeutral.admitted_only_when
#print axioms QCore.PointerStoreSelfOrNeutral.a_refused_reading_keeps_the_refusal
#print axioms QCore.PointerStoreSelfOrNeutral.an_admitted_reading_is_decided_by_the_owner
#print axioms QCore.PointerStoreSelfOrNeutral.decision_rows_hold
#print axioms QCore.PointerStoreSelfOrNeutral.reading_vectors_hold
#print axioms QCore.PointerStoreSelfOrNeutral.offset_zero
#print axioms QCore.PointerStoreSelfOrNeutral.a_self_store_adds_no_reference
#print axioms QCore.PointerStoreSelfOrNeutral.a_neutral_store_adds_only_static
#print axioms QCore.PointerStoreSelfOrNeutral.a_self_or_neutral_store_adds_no_reference
#print axioms QCore.PointerStoreSelfOrNeutral.the_return_comma_is_read_exactly_when
#print axioms QCore.PointerStoreSelfOrNeutral.a_refused_store_keeps_the_return_refused
#print axioms QCore.PointerStoreSelfOrNeutral.a_non_constant_value_keeps_the_return_refused
#print axioms QCore.PointerStoreSelfOrNeutral.a_pointer_result_keeps_the_return_refused
#print axioms QCore.PointerStoreSelfOrNeutral.the_lowering_is_the_comma
#print axioms QCore.PointerStoreSelfOrNeutral.the_returned_value_is_the_constant
#print axioms QCore.PointerStore.decision_vectors_hold
#print axioms QCore.PointerStore.admitted_exactly_when
