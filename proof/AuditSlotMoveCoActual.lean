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

import QCore.SlotMoveCoActual

/-! Audited companion to W46-SDS-CAT-SAFE-IN-PLACE-REALLOC: the old object handed to the moving call (gateway rule 12x, amended). -/

#print axioms QCore.SlotMoveCoActual.an_aliased_call_never_moves
#print axioms QCore.SlotMoveCoActual.no_aliased_actual_changes_nothing
#print axioms QCore.SlotMoveCoActual.the_amendment_never_admits_more
#print axioms QCore.SlotMoveCoActual.a_move_needs_one_unshared_identity_and_no_aliased_actual
#print axioms QCore.SlotMoveCoActual.a_call_handing_the_callee_an_alias_is_refused
#print axioms QCore.SlotMoveCoActual.the_slot_read_at_its_own_call_is_refused
#print axioms QCore.SlotMoveCoActual.a_safe_call_hands_the_callee_no_alias
#print axioms QCore.SlotMoveCoActual.an_unaliased_call_is_the_move
#print axioms QCore.SlotMoveCoActual.a_safe_call_keeps_the_slot_and_its_obligation
#print axioms QCore.SlotMoveCoActual.co_actual_vectors_hold
#print axioms QCore.SlotMoveCoActual.co_actual_trace_vectors_hold
