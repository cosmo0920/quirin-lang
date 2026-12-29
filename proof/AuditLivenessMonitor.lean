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

import QCore.LivenessMonitor
import QCore.LivenessPhases

-- Cards LIVENESS-SOURCE-TRACE-FRAGMENT and LIVENESS-PHASES-CUSTODY-PROOF:
-- the prefix monitor decides what `GenerationLiveness.decideFacts` decides,
-- for every fact list (including moved buffers and worker allocations).
#print axioms QCore.LivenessMonitor.run_append
#print axioms QCore.LivenessMonitor.step_parts
#print axioms QCore.LivenessMonitor.mem_custody
#print axioms QCore.LivenessMonitor.mem_holders
#print axioms QCore.LivenessMonitor.back_iff
#print axioms QCore.LivenessMonitor.run_keeps_dead
#print axioms QCore.LivenessMonitor.run_dead_was_destroyed
#print axioms QCore.LivenessMonitor.dead_is_lent_no_more
#print axioms QCore.LivenessMonitor.scanned_created
#print axioms QCore.LivenessMonitor.scanned_lent
#print axioms QCore.LivenessMonitor.run_scans
#print axioms QCore.LivenessMonitor.monitored_iff_admitted
#print axioms QCore.LivenessMonitor.admitted_generation_has_its_destroy
#print axioms QCore.LivenessMonitor.admitted_worker_generation_has_its_destroy

-- The authority-phase program of every fact list inside the windows passes the
-- unedited `Concurrency.check` exactly when `decideFacts` admits the list.
#print axioms QCore.LivenessPhases.life_append
#print axioms QCore.LivenessPhases.scanned_tasks
#print axioms QCore.LivenessPhases.admitted_program_is_certified
#print axioms QCore.LivenessPhases.admitted_iff_scanned_and_certified
#print axioms QCore.LivenessPhases.admitted_iff_certified
#print axioms QCore.LivenessPhases.admitted_program_replays
#print axioms QCore.LivenessPhases.windows_are_not_implied
