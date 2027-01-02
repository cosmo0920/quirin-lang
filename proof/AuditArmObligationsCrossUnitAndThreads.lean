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

import QCore.ArmObligationsCrossUnitAndThreads

/-! Audited companion to `ARM-OBLIGATIONS-CROSS-UNIT-AND-THREADS`. -/

-- Spawned-thread frame boundary.
#print axioms QCore.ArmObligationsCrossUnitAndThreads.spawned_thread_refuses_obligation_bearing_admission
#print axioms QCore.ArmObligationsCrossUnitAndThreads.spawned_thread_allows_obligation_free_admission
#print axioms QCore.ArmObligationsCrossUnitAndThreads.spawned_thread_admission_implies_no_obligations
#print axioms QCore.ArmObligationsCrossUnitAndThreads.parent_frame_preserved_across_worker_spawn
#print axioms QCore.ArmObligationsCrossUnitAndThreads.spawnWorkerConsult_refuses_obligation

-- Attribution grain and open-obligation fail-closed closure.
#print axioms QCore.ArmObligationsCrossUnitAndThreads.unit_grain_reaches_every_row
#print axioms QCore.ArmObligationsCrossUnitAndThreads.declaration_grain_reaches_reaching_rows
#print axioms QCore.ArmObligationsCrossUnitAndThreads.hasOpen_of_mem_open
#print axioms QCore.ArmObligationsCrossUnitAndThreads.unit_grain_open_obligation_never_safe
#print axioms QCore.ArmObligationsCrossUnitAndThreads.declaration_grain_open_obligation_never_safe
#print axioms QCore.ArmObligationsCrossUnitAndThreads.open_obligation_never_pending_or_safe

-- Cross-unit export and one-hop import boundary.
#print axioms QCore.ArmObligationsCrossUnitAndThreads.multi_hop_home_is_refused
#print axioms QCore.ArmObligationsCrossUnitAndThreads.open_obligation_home_is_refused
#print axioms QCore.ArmObligationsCrossUnitAndThreads.non_safe_or_unclean_home_is_refused
#print axioms QCore.ArmObligationsCrossUnitAndThreads.exported_home_is_one_hop_safe_clean_closed_and_complete
#print axioms QCore.ArmObligationsCrossUnitAndThreads.multi_hop_import_check_refused
#print axioms QCore.ArmObligationsCrossUnitAndThreads.tampered_slot_import_check_refused
#print axioms QCore.ArmObligationsCrossUnitAndThreads.accepted_cross_unit_import_carries_every_premise

-- Concrete conformance witness.
#print axioms QCore.ArmObligationsCrossUnitAndThreads.concrete_arm_obligations_cross_unit_and_threads_witness
