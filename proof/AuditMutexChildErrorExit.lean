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

import QCore.MutexChildErrorExit

/-! Card `MUTEX-SHARE-CROSS-EMISSION-CHILD-ERROR-EXIT`:
Audit of the Lean 4 parity proofs for child typed-error exit at the fork/join
boundary. Confirms zero `sorry` and zero project axioms across all checker,
classification, and emission agreement theorems. -/

-- Core checker invariants and fail-closed refusals
#print axioms QCore.MutexChildErrorExit.errorExit_releases_guard_and_records_status
#print axioms QCore.MutexChildErrorExit.errorExit_open_invariant_refused
#print axioms QCore.MutexChildErrorExit.errorExit_dead_guard_refused
#print axioms QCore.MutexChildErrorExit.join_while_child_holds_lock_refused
#print axioms QCore.MutexChildErrorExit.join_records_child_error_exit_when_quiescent

-- Emission release adjacency
#print axioms QCore.MutexChildErrorExit.an_error_exit_in_child_still_releases

-- End-to-end decidable scenarios (admitted + negative controls)
#print axioms QCore.MutexChildErrorExit.child_error_exit_preserves_mutex_invariant
#print axioms QCore.MutexChildErrorExit.child_error_exit_while_holding_lock_is_refused
#print axioms QCore.MutexChildErrorExit.child_error_exit_after_double_unlock_is_refused
#print axioms QCore.MutexChildErrorExit.child_error_exit_classifies_as_fork_join
#print axioms QCore.MutexChildErrorExit.nested_spawn_with_error_exit_refused
#print axioms QCore.MutexChildErrorExit.emitted_child_error_exit_observes_reference
