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

import QCore.W45FbBacklogCioResidencyState

/-! Audited companion to `W45-FB-BACKLOG-CIO-RESIDENCY-STATE`. -/

-- Verdict lattice helpers.
#print axioms QCore.W45FbBacklogCioResidencyState.joinStatus_safe_left
#print axioms QCore.W45FbBacklogCioResidencyState.joinStatus_safe_right
#print axioms QCore.W45FbBacklogCioResidencyState.joinStatus_unknown_never_safe
#print axioms QCore.W45FbBacklogCioResidencyState.joinStatus_unsafe_absorbs_left
#print axioms QCore.W45FbBacklogCioResidencyState.joinStatus_unsafe_absorbs_right

-- ChunkIO residency state machine by return code and store kind.
#print axioms QCore.W45FbBacklogCioResidencyState.cio_chunk_up_force_ok_always_up
#print axioms QCore.W45FbBacklogCioResidencyState.cio_chunk_up_force_error_indeterminate
#print axioms QCore.W45FbBacklogCioResidencyState.cio_chunk_up_force_corrupted_depends_on_syscalls
#print axioms QCore.W45FbBacklogCioResidencyState.cio_chunk_down_ok_depends_on_store
#print axioms QCore.W45FbBacklogCioResidencyState.cio_chunk_up_force_error_n_exact

-- C04.13 invariant 5 and return-code-conditioned custody separation.
#print axioms QCore.W45FbBacklogCioResidencyState.cioClasses_total
#print axioms QCore.W45FbBacklogCioResidencyState.cioClasses_disjoint
#print axioms QCore.W45FbBacklogCioResidencyState.c04_13_rejects_uniform_borrowed_cio_up_force
#print axioms QCore.W45FbBacklogCioResidencyState.corrupted_release_classes_selection

-- OB-9 fail-closed soundness in resource_contract_v1.
#print axioms QCore.W45FbBacklogCioResidencyState.v1_never_discharges_ob9_safe
#print axioms QCore.W45FbBacklogCioResidencyState.v1_custody_clean_ob9_stays_unknown
#print axioms QCore.W45FbBacklogCioResidencyState.custody_violation_always_unsafe
#print axioms QCore.W45FbBacklogCioResidencyState.indeterminate_residency_never_safe
#print axioms QCore.W45FbBacklogCioResidencyState.definite_residency_with_clauses_discharges_safe

-- Concrete conformance witness.
#print axioms QCore.W45FbBacklogCioResidencyState.concrete_w45_fb_backlog_cio_residency_state_witness
