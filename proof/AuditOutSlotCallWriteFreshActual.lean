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

import QCore.OutSlotCallWriteFreshActual

/-! Audited companion to OUT-SLOT-CALL-WRITE-FRESH-ACTUAL (gateway rules 11r(8)/11r(9)). -/

#print axioms QCore.OutSlotCallWriteFreshActual.callTransfer_agrees_when_contracted
#print axioms QCore.OutSlotCallWriteFreshActual.callTransfer_uncontracted_poisons
#print axioms QCore.OutSlotCallWriteFreshActual.callTransfer_sound
#print axioms QCore.OutSlotCallWriteFreshActual.uncontracted_fresh_actual_poisons
#print axioms QCore.OutSlotCallWriteFreshActual.borrowed_write_fresh_actual_poisons
#print axioms QCore.OutSlotCallWriteFreshActual.clean_fresh_non_releasing_poisons
#print axioms QCore.OutSlotCallWriteFreshActual.unclean_fresh_actual_poisons
#print axioms QCore.OutSlotCallWriteFreshActual.stored_fresh_local_is_not_clean
#print axioms QCore.OutSlotCallWriteFreshActual.poisoned_publishes_no_summary
#print axioms QCore.OutSlotCallWriteFreshActual.step_sound
#print axioms QCore.OutSlotCallWriteFreshActual.sequence_sound
#print axioms QCore.OutSlotCallWriteFreshActual.borrowed_init_before_store_delivers_bound
#print axioms QCore.OutSlotCallWriteFreshActual.borrowed_init_before_store_publishes_summary
#print axioms QCore.OutSlotCallWriteFreshActual.clean_fresh_release_after_store_keeps_bound
#print axioms QCore.OutSlotCallWriteFreshActual.uncontracted_call_after_store_poisons
#print axioms QCore.OutSlotCallWriteFreshActual.borrowed_write_after_store_poisons
#print axioms QCore.OutSlotCallWriteFreshActual.unclean_local_after_store_poisons
#print axioms QCore.OutSlotCallWriteFreshActual.optimistic_unframed_fresh_actual_is_unsound
#print axioms QCore.OutSlotCallWriteFreshActual.conformance_vectors_hold
