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

import QCore.ParallelRace

/-! Audited companion to `c.parallel.race.v1` (`quant #parallel` contracts):
    verifies verdict-join lattice laws and fail-closed monotonicity,
    mutual-exclusion lockset soundness (`guarded_by`), lockset intersection
    preservation, immutability race-freedom (`immutable`), thread-confinement /
    join-before-free disjointness (`thread_confined`, `FreeBeforeJoin`), and
    checker refusal theorems with zero project axioms and zero placeholders. -/

#print axioms QCore.ParallelRace.verdict_join_comm
#print axioms QCore.ParallelRace.verdict_join_assoc
#print axioms QCore.ParallelRace.verdict_join_idem
#print axioms QCore.ParallelRace.verdict_join_unknown_never_safe_left
#print axioms QCore.ParallelRace.verdict_join_unknown_never_safe_right
#print axioms QCore.ParallelRace.verdict_join_unsafe_absorbing_left
#print axioms QCore.ParallelRace.verdict_join_unsafe_absorbing_right
#print axioms QCore.ParallelRace.guarded_by_excludes_concurrent_access
#print axioms QCore.ParallelRace.lockset_intersection_preserves_soundness
#print axioms QCore.ParallelRace.immutable_excludes_data_race
#print axioms QCore.ParallelRace.checked_join_excludes_concurrent_master_access_and_uaf
#print axioms QCore.ParallelRace.unmodeled_never_certifies_safe
#print axioms QCore.ParallelRace.unguarded_guarded_by_reports_unsafe
#print axioms QCore.ParallelRace.immutable_write_reports_unsafe
#print axioms QCore.ParallelRace.free_before_join_reports_unsafe
#print axioms QCore.ParallelRace.free_after_checked_join_is_safe
#print axioms QCore.ParallelRace.unsafe_signal_call_reports_unsafe
#print axioms QCore.ParallelRace.unknown_signal_call_never_safe
#print axioms QCore.ParallelRace.safe_signal_handler_all_safe
#print axioms QCore.ParallelRace.nonterminal_signal_never_medium
#print axioms QCore.ParallelRace.unclassified_unsafe_always_blocks
#print axioms QCore.ParallelRace.threshold_monotone
#print axioms QCore.ParallelRace.severity_never_alters_verdict
#print axioms QCore.ParallelRace.joined_worker_not_live
#print axioms QCore.ParallelRace.unjoined_worker_still_live
#print axioms QCore.ParallelRace.missing_tid_always_live
#print axioms QCore.ParallelRace.per_worker_join_preserves_unjoined_sibling
#print axioms QCore.ParallelRace.return_tid_release_sound
#print axioms QCore.ParallelRace.unbound_return_tid_release_unsafe
#print axioms QCore.ParallelRace.whole_object_touches_every_member
#print axioms QCore.ParallelRace.common_member_implies_targets_conflict
#print axioms QCore.ParallelRace.whole_object_write_conflicts_with_any_member_access
#print axioms QCore.ParallelRace.whole_object_write_without_guard_is_unsafe
#print axioms QCore.ParallelRace.whole_object_write_of_immutable_is_unsafe
#print axioms QCore.ParallelRace.uncontracted_bodyless_worker_call_never_safe
#print axioms QCore.ParallelRace.uncontracted_bodyless_master_call_never_safe
#print axioms QCore.ParallelRace.whole_object_call_keeps_unsafe
#print axioms QCore.ParallelRace.global_mutex_reinit_with_once_matches_legacy
#print axioms QCore.ParallelRace.global_mutex_init_single_once_safe
#print axioms QCore.ParallelRace.global_mutex_reinit_not_single_once_unsafe
#print axioms QCore.ParallelRace.global_mutex_init_in_main_with_once_safe
#print axioms QCore.ParallelRace.decaying_array_mutating_op_races_with_read
#print axioms QCore.ParallelRace.decaying_array_unmodeled_call_without_lock_never_safe
#print axioms QCore.ParallelRace.decaying_array_escape_always_refuses_worker
#print axioms QCore.ParallelRace.decaying_array_escape_always_refuses_master
#print axioms QCore.ParallelRace.decaying_array_non_readonly_never_plain_read
#print axioms QCore.ParallelRace.decaying_array_readonly_preserves_safe
#print axioms QCore.ParallelRace.unknown_type_mutating_op_never_safe_without_lock
