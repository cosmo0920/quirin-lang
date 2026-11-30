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

import QCore.SlotPointeeStoredBack

/-! Audited companion to SLOT-POINTEE-RESULT-STORED-BACK: a slot pointee result stored back into its own slot (gateway rule 12x, amended). -/

#print axioms QCore.SlotPointeeStoredBack.a_no_op_needs_a_live_non_null_pointee_of_the_one_identity
#print axioms QCore.SlotPointeeStoredBack.everything_else_is_ordinary
#print axioms QCore.SlotPointeeStoredBack.the_forms_events_are_unchanged
#print axioms QCore.SlotPointeeStoredBack.the_store_back_ends_the_stored_borrow
#print axioms QCore.SlotPointeeStoredBack.the_store_back_keeps_every_other_borrow
#print axioms QCore.SlotPointeeStoredBack.the_store_back_keeps_the_ended_names
#print axioms QCore.SlotPointeeStoredBack.the_store_back_adds_no_refusal
#print axioms QCore.SlotPointeeStoredBack.a_use_of_the_stored_back_name_is_refused
#print axioms QCore.SlotPointeeStoredBack.a_possibly_null_store_back_is_undecided
#print axioms QCore.SlotPointeeStoredBack.a_store_back_of_a_non_borrow_is_undecided
#print axioms QCore.SlotPointeeStoredBack.a_store_back_after_a_change_is_undecided
#print axioms QCore.SlotPointeeStoredBack.a_refusal_stands
#print axioms QCore.SlotPointeeStoredBack.stored_back_vectors_hold
#print axioms QCore.SlotPointeeStoredBack.stored_back_trace_vectors_hold
