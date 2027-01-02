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

import QCore.CellHoldingReachNarrowing

/-! Audited companion to `CELL-PROTOCOL-HOLDING-REACH-NARROWING`
(cell-protocol holding-reach narrowing fail-closed conformance boundary). -/

-- Negative fail-closed control theorems.
#print axioms QCore.CellHoldingReachNarrowing.record_to_nonframed_between_guard_and_release_is_unknown
#print axioms QCore.CellHoldingReachNarrowing.unread_actual_between_guard_and_release_is_unknown
#print axioms QCore.CellHoldingReachNarrowing.uncontracted_in_release_window_is_unknown
#print axioms QCore.CellHoldingReachNarrowing.disjoint_nonframed_in_release_window_is_unknown

-- Positive control theorems.
#print axioms QCore.CellHoldingReachNarrowing.disjoint_borrowed_before_guard_is_safe
#print axioms QCore.CellHoldingReachNarrowing.disjoint_borrowed_while_holding_is_safe

-- Master fail-closed soundness theorems.
#print axioms QCore.CellHoldingReachNarrowing.soundness_fail_closed
#print axioms QCore.CellHoldingReachNarrowing.invalidated_fact_is_never_safe
#print axioms QCore.CellHoldingReachNarrowing.uncontracted_in_window_is_never_safe
#print axioms QCore.CellHoldingReachNarrowing.window_broken_is_never_safe

-- Structural parity theorems for `touchContractCall`.
#print axioms QCore.CellHoldingReachNarrowing.touch_holding_disjoint_preserves_fact
#print axioms QCore.CellHoldingReachNarrowing.touch_holding_naming_record_forgets_fact
#print axioms QCore.CellHoldingReachNarrowing.touch_window_disjoint_absent_frame_refuses
#print axioms QCore.CellHoldingReachNarrowing.touch_window_disjoint_declared_frame_is_held
#print axioms QCore.CellHoldingReachNarrowing.touch_window_disjoint_refuted_frame_refuses
#print axioms QCore.CellHoldingReachNarrowing.touch_window_cell_numbers_only_preserves_fact

-- Bridge theorems to `QCore.DescriptorCellProtocol`.
#print axioms QCore.CellHoldingReachNarrowing.bridge_forgotten_fact_then_release_refuses_undecided
#print axioms QCore.CellHoldingReachNarrowing.bridge_holding_call_invalidates_and_blocks_release
#print axioms QCore.CellHoldingReachNarrowing.bridge_release_window_unframed_call_refuses_broken
#print axioms QCore.CellHoldingReachNarrowing.bridge_preserved_protocol_teardown_holds
