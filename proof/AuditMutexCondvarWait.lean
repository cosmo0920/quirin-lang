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

import QCore.MutexCondvarWait
import QCore.Vectors.MutexCondvarWaitVectors

-- Card `MUTEX-CONDVAR-WAIT-ADMISSION` (Row R03): two-phase atomic
-- release-then-fresh-acquire discipline for condition-variable waits.

-- (a) Wait with an active borrow and other Phase-1 precondition violations are refused.
#print axioms QCore.MutexCondvarWait.wait_with_active_borrow_refused
#print axioms QCore.MutexCondvarWait.wait_with_open_invariant_refused
#print axioms QCore.MutexCondvarWait.wait_with_wrong_mutex_refused
#print axioms QCore.MutexCondvarWait.wait_with_wrong_task_refused
#print axioms QCore.MutexCondvarWait.wait_with_dead_guard_refused
#print axioms QCore.MutexCondvarWait.wait_with_inactive_task_refused
#print axioms QCore.MutexCondvarWait.wait_with_destroyed_mutex_refused
#print axioms QCore.MutexCondvarWait.wait_with_non_fresh_guard_refused

-- (b) Reusing the pre-wait guard after wait is refused.
#print axioms QCore.MutexCondvarWait.old_guard_absent_after_wait
#print axioms QCore.MutexCondvarWait.stale_old_guard_access_refused
#print axioms QCore.MutexCondvarWait.stale_old_guard_open_refused
#print axioms QCore.MutexCondvarWait.stale_old_guard_unlock_refused
#print axioms QCore.MutexCondvarWait.stale_old_guard_error_exit_refused
#print axioms QCore.MutexCondvarWait.stale_old_guard_borrow_refused
#print axioms QCore.MutexCondvarWait.stale_old_guard_reuse_refused

-- (c) Valid wait with a fresh guard preserves the mutex invariant.
#print axioms QCore.MutexCondvarWait.condvar_wait_preserves_holdings
#print axioms QCore.MutexCondvarWait.condvar_wait_preserves_authority
#print axioms QCore.MutexCondvarWait.condvar_wait_preserves_protector
#print axioms QCore.MutexCondvarWait.condvar_wait_mints_fresh_guard

-- (d) Pre-wait section facts are cleared across wait.
#print axioms QCore.MutexCondvarWait.new_guard_has_no_facts_after_wait
#print axioms QCore.MutexCondvarWait.pre_wait_facts_cleared_across_wait

-- Executable witnesses.
#print axioms QCore.MutexCondvarWait.witness_valid_condvar_wait_succeeds
#print axioms QCore.MutexCondvarWait.witness_wait_with_borrow_fails
#print axioms QCore.MutexCondvarWait.witness_post_wait_old_guard_access_fails
#print axioms QCore.MutexCondvarWait.witness_post_wait_stale_fact_fails

-- Decision-vector binding to Rust (`mutex_condvar_wait.vectors.json`).
#print axioms QCore.Vectors.MutexCondvarWaitVectors.condvar_wait_admitted_vectors_hold
#print axioms QCore.Vectors.MutexCondvarWaitVectors.condvar_wait_admitted_vectors_count
