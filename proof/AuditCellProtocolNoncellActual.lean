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

import QCore.CellProtocolNoncellActual

/-! Audited companion to `CELL-PROTOCOL-NONCELL-ACTUAL-REACHES-RECORD`
(cell-protocol non-cell actual fail-closed conformance boundary). -/

-- Negative fail-closed control theorems.
#print axioms QCore.CellProtocolNoncellActual.noncell_member_to_uncontracted_is_unknown
#print axioms QCore.CellProtocolNoncellActual.noncell_member_to_cell_call_is_unknown
#print axioms QCore.CellProtocolNoncellActual.unmodeled_record_expr_is_unknown
#print axioms QCore.CellProtocolNoncellActual.unguarded_cell_release_is_unknown
#print axioms QCore.CellProtocolNoncellActual.unrestored_guard_after_release_is_unknown
#print axioms QCore.CellProtocolNoncellActual.noncell_member_in_release_window_is_unknown

-- Positive control theorem.
#print axioms QCore.CellProtocolNoncellActual.clean_protocol_teardown_is_safe

-- Master fail-closed soundness theorems.
#print axioms QCore.CellProtocolNoncellActual.soundness_fail_closed
#print axioms QCore.CellProtocolNoncellActual.unknown_effect_is_never_safe
#print axioms QCore.CellProtocolNoncellActual.unguarded_release_is_never_safe
#print axioms QCore.CellProtocolNoncellActual.protocol_broken_is_never_safe
#print axioms QCore.CellProtocolNoncellActual.reached_blocked_is_never_safe

-- Bridge theorems to `QCore.DescriptorCellProtocol`.
#print axioms QCore.CellProtocolNoncellActual.bridge_record_guard_noncell_actual_inserts_reached
#print axioms QCore.CellProtocolNoncellActual.bridge_reached_blocks_subsequent_guard_test
#print axioms QCore.CellProtocolNoncellActual.bridge_reached_never_holds_on_empty_table
#print axioms QCore.CellProtocolNoncellActual.bridge_reached_adopt_leaves_cell_unrecorded
#print axioms QCore.CellProtocolNoncellActual.bridge_per_end_noncell_actual_preserves_none
#print axioms QCore.CellProtocolNoncellActual.bridge_unguarded_release_refuses_undecided
#print axioms QCore.CellProtocolNoncellActual.bridge_unrestored_sentinel_refuses_broken
#print axioms QCore.CellProtocolNoncellActual.bridge_clean_protocol_holds
