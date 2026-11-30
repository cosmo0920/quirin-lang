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

import QCore.SlotMoveForms

/-! Audited companion to CFL-SDS-PRINTF-SLOT-MOVE-FORMS: a slot mover's pointee result and borrowed tail (gateway rule 12x, amended). -/

#print axioms QCore.SlotMoveForms.the_result_never_admits_what_the_table_refused
#print axioms QCore.SlotMoveForms.a_borrow_needs_a_move
#print axioms QCore.SlotMoveForms.a_borrow_needs_one_unshared_identity_and_no_aliased_actual
#print axioms QCore.SlotMoveForms.the_result_never_binds_the_slot
#print axioms QCore.SlotMoveForms.a_result_used_elsewhere_is_refused
#print axioms QCore.SlotMoveForms.a_discarded_result_is_the_table
#print axioms QCore.SlotMoveForms.a_use_of_an_ended_name_is_refused
#print axioms QCore.SlotMoveForms.a_use_after_a_change_is_refused
#print axioms QCore.SlotMoveForms.a_borrow_read_by_the_moving_call_is_refused
#print axioms QCore.SlotMoveForms.the_slot_read_at_its_own_call_is_refused
#print axioms QCore.SlotMoveForms.a_consumed_borrow_is_refused
#print axioms QCore.SlotMoveForms.the_result_bound_to_the_slot_is_refused
#print axioms QCore.SlotMoveForms.a_refusal_stands
#print axioms QCore.SlotMoveForms.result_vectors_hold
#print axioms QCore.SlotMoveForms.forms_trace_vectors_hold
