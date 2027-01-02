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

import QCore.Ct10TaskFailureLifetime

/-! Audited parity for card `CT10-TASK-FAILURE-LIFETIME`. -/

#print axioms QCore.Ct10TaskFailureLifetime.branch_join_safe_iff_both_safe
#print axioms QCore.Ct10TaskFailureLifetime.verdict_join_unsafe_left
#print axioms QCore.Ct10TaskFailureLifetime.verdict_join_unsafe_right
#print axioms QCore.Ct10TaskFailureLifetime.same_unit_unsynchronized_never_safe
#print axioms QCore.Ct10TaskFailureLifetime.same_unit_synchronized_admitted
#print axioms QCore.Ct10TaskFailureLifetime.distinct_units_disjoint_bytes_admitted
#print axioms QCore.Ct10TaskFailureLifetime.sequentialized_bitfield_writes_admitted
#print axioms QCore.Ct10TaskFailureLifetime.second_spawn_failure_unjoined_sibling_never_safe
#print axioms QCore.Ct10TaskFailureLifetime.spawn_failure_leaked_payload_never_safe
#print axioms QCore.Ct10TaskFailureLifetime.spawn_failure_double_release_never_safe
#print axioms QCore.Ct10TaskFailureLifetime.join_unspawned_handle_never_safe
#print axioms QCore.Ct10TaskFailureLifetime.uncontracted_spawn_never_safe
#print axioms QCore.Ct10TaskFailureLifetime.second_spawn_failure_clean_recovery_safe
#print axioms QCore.Ct10TaskFailureLifetime.distinct_units_clean_lifecycle_safe
#print axioms QCore.Ct10TaskFailureLifetime.pthread_create_zero_branch_keeps_worker_live
#print axioms QCore.Ct10TaskFailureLifetime.pthread_create_nonzero_branch_clears_failed_worker
#print axioms QCore.Ct10TaskFailureLifetime.null_fails_spawner_polarity
