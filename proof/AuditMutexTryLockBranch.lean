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

import QCore.MutexTryLockBranch
import QCore.Vectors.MutexTryLockBranchVectors

-- Card `MUTEX-TRYLOCK-OUTCOME-BRANCH` (Row R03): two-outcome branching
-- discipline for conditional mutex acquisition (`TryLock` and `TimedLock`).

-- 1. Busy outcome preserves invariant without granting exclusive access or
-- creating a happens-before edge.
#print axioms QCore.MutexTryLockBranch.busy_outcome_is_state_identity
#print axioms QCore.MutexTryLockBranch.busy_outcome_preserves_authority
#print axioms QCore.MutexTryLockBranch.busy_outcome_mints_no_guard
#print axioms QCore.MutexTryLockBranch.busy_outcome_grants_no_exclusive_access
#print axioms QCore.MutexTryLockBranch.busy_outcome_creates_no_happens_before_edge

-- 2. Payload read/write and unlock/errorExit on the busy branch are refused.
#print axioms QCore.MutexTryLockBranch.busy_branch_unguarded_access_refused
#print axioms QCore.MutexTryLockBranch.busy_branch_guarded_access_with_unminted_guard_refused
#print axioms QCore.MutexTryLockBranch.busy_branch_unlock_with_unminted_guard_refused
#print axioms QCore.MutexTryLockBranch.busy_branch_error_exit_with_unminted_guard_refused
#print axioms QCore.MutexTryLockBranch.busy_branch_payload_access_and_unlock_refused

-- 3. Re-entrant try/timed lock refusal (both outcomes) and liveness preconditions.
#print axioms QCore.MutexTryLockBranch.reentrant_trylock_busy_refused
#print axioms QCore.MutexTryLockBranch.reentrant_trylock_acquired_refused
#print axioms QCore.MutexTryLockBranch.reentrant_trylock_both_outcomes_refused
#print axioms QCore.MutexTryLockBranch.trylock_busy_inactive_task_refused
#print axioms QCore.MutexTryLockBranch.trylock_busy_destroyed_mutex_refused
#print axioms QCore.MutexTryLockBranch.trylock_busy_unknown_mutex_refused

-- 4. Two-outcome branching composition and executable witnesses.
#print axioms QCore.MutexTryLockBranch.branch_refuses_if_acquired_outcome_fails
#print axioms QCore.MutexTryLockBranch.branch_refuses_if_busy_outcome_fails
#print axioms QCore.MutexTryLockBranch.witness_both_outcomes_succeed
#print axioms QCore.MutexTryLockBranch.witness_busy_read_fails
#print axioms QCore.MutexTryLockBranch.witness_busy_unlock_fails

-- 5. Decision-vector binding to Rust (`mutex_trylock_branch.vectors.json`).
#print axioms QCore.Vectors.MutexTryLockBranchVectors.trylock_outcome_admitted_vectors_hold
#print axioms QCore.Vectors.MutexTryLockBranchVectors.trylock_outcome_admitted_vectors_count
