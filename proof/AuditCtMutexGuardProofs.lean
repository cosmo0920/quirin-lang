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

import QCore.CtMutexGuardProofs

-- Card `CTP-3`: case-bound proof legs for all eleven `mutex_guard` CT cases
-- (`CT26`–`CT34`, `CT46`, `CT48`), bound through the checked mutex event list
-- (`source.mutex.guard.v1`) to `QCore.Concurrency.MutexInvariant` and
-- `QCore.MutexShareCross`.

-- General bridge lemmas
#print axioms QCore.CtMutexGuardProofs.runProgram_append
#print axioms QCore.CtMutexGuardProofs.runProgram_refused_step
#print axioms QCore.CtMutexGuardProofs.run_refused_step
#print axioms QCore.CtMutexGuardProofs.runRanked_append
#print axioms QCore.CtMutexGuardProofs.runRanked_refused_step
#print axioms QCore.CtMutexGuardProofs.run_preserves_authority

-- CT26 (Accept)
#print axioms QCore.CtMutexGuardProofs.ct26_events_digest
#print axioms QCore.CtMutexGuardProofs.ct26_run_admitted
#print axioms QCore.CtMutexGuardProofs.ct26_conserves_authority
#print axioms QCore.CtMutexGuardProofs.ct26_finishes_quiescent
#print axioms QCore.CtMutexGuardProofs.ct26_unguarded_read_refused

-- CT27 (Reject)
#print axioms QCore.CtMutexGuardProofs.ct27_events_digest
#print axioms QCore.CtMutexGuardProofs.ct27_prefix_admitted
#print axioms QCore.CtMutexGuardProofs.ct27_second_mutex_refused
#print axioms QCore.CtMutexGuardProofs.ct27_run_refused
#print axioms QCore.CtMutexGuardProofs.ct27_disjoint_control_admitted

-- CT28 (Reject)
#print axioms QCore.CtMutexGuardProofs.ct28_events_digest
#print axioms QCore.CtMutexGuardProofs.ct28_prefix_admitted
#print axioms QCore.CtMutexGuardProofs.ct28_child_access_refused
#print axioms QCore.CtMutexGuardProofs.ct28_run_refused
#print axioms QCore.CtMutexGuardProofs.ct28_child_unlock_refused
#print axioms QCore.CtMutexGuardProofs.ct28_own_acquisition_control_admitted

-- CT29 (Reject)
#print axioms QCore.CtMutexGuardProofs.ct29_events_digest
#print axioms QCore.CtMutexGuardProofs.ct29_prefix_admitted
#print axioms QCore.CtMutexGuardProofs.ct29_error_exit_refused
#print axioms QCore.CtMutexGuardProofs.ct29_run_refused
#print axioms QCore.CtMutexGuardProofs.ct29_restored_control_admitted

-- CT30 (Reject)
#print axioms QCore.CtMutexGuardProofs.ct30_events_digest
#print axioms QCore.CtMutexGuardProofs.ct30_prefix_admitted
#print axioms QCore.CtMutexGuardProofs.ct30_unlock_with_live_borrow_refused
#print axioms QCore.CtMutexGuardProofs.ct30_run_refused
#print axioms QCore.CtMutexGuardProofs.ct30_released_control_admitted

-- CT31 (Reject)
#print axioms QCore.CtMutexGuardProofs.ct31_events_digest
#print axioms QCore.CtMutexGuardProofs.ct31_prefix_admitted
#print axioms QCore.CtMutexGuardProofs.ct31_destroy_with_waiter_refused
#print axioms QCore.CtMutexGuardProofs.ct31_run_refused
#print axioms QCore.CtMutexGuardProofs.ct31_performed_control_admitted

-- CT32 (Reject)
#print axioms QCore.CtMutexGuardProofs.ct32_events_digest
#print axioms QCore.CtMutexGuardProofs.ct32_prefix_admitted
#print axioms QCore.CtMutexGuardProofs.ct32_join_while_guard_held_refused
#print axioms QCore.CtMutexGuardProofs.ct32_run_refused
#print axioms QCore.CtMutexGuardProofs.ct32_joined_outside_control_admitted

-- CT33 (Reject)
#print axioms QCore.CtMutexGuardProofs.ct33_events_digest
#print axioms QCore.CtMutexGuardProofs.ct33_prefix_admitted
#print axioms QCore.CtMutexGuardProofs.ct33_descending_lock_refused
#print axioms QCore.CtMutexGuardProofs.ct33_run_refused
#print axioms QCore.CtMutexGuardProofs.ct33_ascending_control_admitted
#print axioms QCore.CtMutexGuardProofs.ct33_ascending_control_admits_no_cycle

-- CT34 (Reject)
#print axioms QCore.CtMutexGuardProofs.ct34_events_digest
#print axioms QCore.CtMutexGuardProofs.ct34_prefix_admitted
#print axioms QCore.CtMutexGuardProofs.ct34_grow_onto_protected_refused
#print axioms QCore.CtMutexGuardProofs.ct34_run_refused
#print axioms QCore.CtMutexGuardProofs.ct34_grow_onto_unprotected_control_admitted
#print axioms QCore.CtMutexGuardProofs.ct34_grow_over_own_footprint_refused

-- CT46 (Accept)
#print axioms QCore.CtMutexGuardProofs.ct46_events_digest
#print axioms QCore.CtMutexGuardProofs.ct46_run_admitted
#print axioms QCore.CtMutexGuardProofs.ct46_conserves_authority
#print axioms QCore.CtMutexGuardProofs.ct46_child_write_holds_protocol
#print axioms QCore.CtMutexGuardProofs.ct46_creator_read_holds_protocol
#print axioms QCore.CtMutexGuardProofs.ct46_unguarded_child_reach_refused

-- CT48 (Reject)
#print axioms QCore.CtMutexGuardProofs.ct48_events_digest
#print axioms QCore.CtMutexGuardProofs.ct48_prefix_admitted
#print axioms QCore.CtMutexGuardProofs.ct48_stale_fact_refused
#print axioms QCore.CtMutexGuardProofs.ct48_run_refused
#print axioms QCore.CtMutexGuardProofs.ct48_reasserted_control_admitted
