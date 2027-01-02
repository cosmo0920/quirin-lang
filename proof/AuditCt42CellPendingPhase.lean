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

import QCore.Ct42CellPendingPhase

/-! Audited parity for card `CT42-CELL-PENDING-PHASE`. -/

#print axioms QCore.Ct42CellPendingPhase.surviving_pending_connect_refused
#print axioms QCore.Ct42CellPendingPhase.admitted_derivation_has_no_surviving_pending
#print axioms QCore.Ct42CellPendingPhase.unaccepted_connect_program_refused
#print axioms QCore.Ct42CellPendingPhase.accepted_connect_program_admitted_and_shared_cell
#print axioms QCore.Ct42CellPendingPhase.uncontracted_connect_never_safe
#print axioms QCore.Ct42CellPendingPhase.surviving_pending_phase_never_safe
#print axioms QCore.Ct42CellPendingPhase.open_phase_never_safe
#print axioms QCore.Ct42CellPendingPhase.branch_join_safe_iff_both_safe
#print axioms QCore.Ct42CellPendingPhase.closed_connected_and_failed_phases_safe
#print axioms QCore.Ct42CellPendingPhase.pending_vs_closed_contrast
