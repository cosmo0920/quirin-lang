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

import QCore.TaskLedgerAcceptance
import QCore.Vectors.TaskLedgerVectors
import QCore.Vectors.TaskLedgerPathsVectors

-- Card TASK-TRACE-LEDGER-ACCEPTANCE: the custody ledger of the scoped-task
-- checker as one Lean definition, and a theorem over every program of the
-- fragment of `QCore.SourceTaskFailures`: the ledger admits every step of every
-- path and nothing is outstanding at any exit. It is about Lean definitions.
-- The Rust ledger and the Rust checker's paths are compared with them on shared
-- vectors, and nothing here is about the emitted C.

-- Steps compose.
#print axioms QCore.TaskLedger.replay_append

-- What the ledger holds is kept by each statement of the entry.
#print axioms QCore.TaskLedgerPaths.Holds.allocate
#print axioms QCore.TaskLedgerPaths.Holds.drop
#print axioms QCore.TaskLedgerPaths.Holds.take
#print axioms QCore.TaskLedgerPaths.Holds.spawn
#print axioms QCore.TaskLedgerPaths.Holds.share
#print axioms QCore.TaskLedgerPaths.Holds.join
#print axioms QCore.TaskLedgerPaths.Holds.close

-- Every accepted program.
#print axioms QCore.TaskLedgerPaths.accepted_code_is_admitted
#print axioms QCore.TaskLedgerPaths.worker_paths_are_admitted
#print axioms QCore.TaskLedgerPaths.accepted_program_paths_are_admitted
#print axioms QCore.TaskLedgerPaths.release_under_a_loan_is_refused

-- Card TASK-LEDGER-PATHS-BEYOND-FRAGMENT: ledger-acceptance correspondence
-- beyond the straight-line fragment (range write leases, record outcomes,
-- nested scopes, failed joins, and worker-allocated Buffers).
#print axioms QCore.TaskLedgerPaths.Beyond.ext_worker_path_is_admitted
#print axioms QCore.TaskLedgerPaths.Beyond.ExtHolds.atEntry
#print axioms QCore.TaskLedgerPaths.Beyond.ExtHolds.alloc
#print axioms QCore.TaskLedgerPaths.Beyond.ExtHolds.read
#print axioms QCore.TaskLedgerPaths.Beyond.ExtHolds.write
#print axioms QCore.TaskLedgerPaths.Beyond.ExtHolds.drop
#print axioms QCore.TaskLedgerPaths.Beyond.ExtHolds.enterScope
#print axioms QCore.TaskLedgerPaths.Beyond.ExtHolds.exitScope
#print axioms QCore.TaskLedgerPaths.Beyond.ExtHolds.close
#print axioms QCore.TaskLedgerPaths.Beyond.ExtHolds.spawn
#print axioms QCore.TaskLedgerPaths.Beyond.ExtHolds.share
#print axioms QCore.TaskLedgerPaths.Beyond.ExtHolds.lease
#print axioms QCore.TaskLedgerPaths.Beyond.ExtHolds.join
#print axioms QCore.TaskLedgerPaths.Beyond.ExtHolds.failJoin
#print axioms QCore.TaskLedgerPaths.Beyond.ext_accepted_code_is_admitted
#print axioms QCore.TaskLedgerPaths.Beyond.ext_accepted_program_paths_are_admitted
#print axioms QCore.TaskLedgerPaths.Beyond.combined_beyond_program_is_admitted
#print axioms QCore.TaskLedgerPaths.Beyond.lease_overlapping_is_refused
#print axioms QCore.TaskLedgerPaths.Beyond.lease_third_writer_is_refused
#print axioms QCore.TaskLedgerPaths.Beyond.lease_owner_drop_is_refused
#print axioms QCore.TaskLedgerPaths.Beyond.lease_under_loan_is_refused
#print axioms QCore.TaskLedgerPaths.Beyond.nested_scope_unjoined_exit_is_refused
#print axioms QCore.TaskLedgerPaths.Beyond.record_other_leaf_is_refused
#print axioms QCore.TaskLedgerPaths.Beyond.failed_join_blocks_scope_exit

#print axioms QCore.Vectors.TaskLedgerVectors.named_vectors_hold
#print axioms QCore.Vectors.TaskLedgerVectors.named_vectors_count
#print axioms QCore.Vectors.TaskLedgerVectors.random_0_vectors_hold
#print axioms QCore.Vectors.TaskLedgerVectors.random_0_vectors_count
#print axioms QCore.Vectors.TaskLedgerVectors.random_1_vectors_hold
#print axioms QCore.Vectors.TaskLedgerVectors.random_1_vectors_count
#print axioms QCore.Vectors.TaskLedgerVectors.random_2_vectors_hold
#print axioms QCore.Vectors.TaskLedgerVectors.random_2_vectors_count
#print axioms QCore.Vectors.TaskLedgerVectors.random_3_vectors_hold
#print axioms QCore.Vectors.TaskLedgerVectors.random_3_vectors_count
#print axioms QCore.Vectors.TaskLedgerVectors.random_4_vectors_hold
#print axioms QCore.Vectors.TaskLedgerVectors.random_4_vectors_count
#print axioms QCore.Vectors.TaskLedgerVectors.random_5_vectors_hold
#print axioms QCore.Vectors.TaskLedgerVectors.random_5_vectors_count
#print axioms QCore.Vectors.TaskLedgerPathsVectors.workers_0_vectors_hold
#print axioms QCore.Vectors.TaskLedgerPathsVectors.workers_0_vectors_count
#print axioms QCore.Vectors.TaskLedgerPathsVectors.workers_1_vectors_hold
#print axioms QCore.Vectors.TaskLedgerPathsVectors.workers_1_vectors_count
#print axioms QCore.Vectors.TaskLedgerPathsVectors.refused_0_vectors_hold
#print axioms QCore.Vectors.TaskLedgerPathsVectors.refused_0_vectors_count
#print axioms QCore.Vectors.TaskLedgerPathsVectors.refused_1_vectors_hold
#print axioms QCore.Vectors.TaskLedgerPathsVectors.refused_1_vectors_count
#print axioms QCore.Vectors.TaskLedgerPathsVectors.refused_2_vectors_hold
#print axioms QCore.Vectors.TaskLedgerPathsVectors.refused_2_vectors_count
#print axioms QCore.Vectors.TaskLedgerPathsVectors.refused_3_vectors_hold
#print axioms QCore.Vectors.TaskLedgerPathsVectors.refused_3_vectors_count
#print axioms QCore.Vectors.TaskLedgerPathsVectors.refused_4_vectors_hold
#print axioms QCore.Vectors.TaskLedgerPathsVectors.refused_4_vectors_count
#print axioms QCore.Vectors.TaskLedgerPathsVectors.arms_0_vectors_hold
#print axioms QCore.Vectors.TaskLedgerPathsVectors.arms_0_vectors_count
#print axioms QCore.Vectors.TaskLedgerPathsVectors.random_0_vectors_hold
#print axioms QCore.Vectors.TaskLedgerPathsVectors.random_0_vectors_count
#print axioms QCore.Vectors.TaskLedgerPathsVectors.random_1_vectors_hold
#print axioms QCore.Vectors.TaskLedgerPathsVectors.random_1_vectors_count
#print axioms QCore.Vectors.TaskLedgerPathsVectors.random_2_vectors_hold
#print axioms QCore.Vectors.TaskLedgerPathsVectors.random_2_vectors_count
#print axioms QCore.Vectors.TaskLedgerPathsVectors.random_3_vectors_hold
#print axioms QCore.Vectors.TaskLedgerPathsVectors.random_3_vectors_count
#print axioms QCore.Vectors.TaskLedgerPathsVectors.defective_0_vectors_hold
#print axioms QCore.Vectors.TaskLedgerPathsVectors.defective_0_vectors_count
#print axioms QCore.Vectors.TaskLedgerPathsVectors.named_0_vectors_hold
#print axioms QCore.Vectors.TaskLedgerPathsVectors.named_0_vectors_count
#print axioms QCore.Vectors.TaskLedgerPathsVectors.writes_0_vectors_hold
#print axioms QCore.Vectors.TaskLedgerPathsVectors.writes_0_vectors_count
#print axioms QCore.Vectors.TaskLedgerPathsVectors.borrowers_0_vectors_hold
#print axioms QCore.Vectors.TaskLedgerPathsVectors.borrowers_0_vectors_count
#print axioms QCore.Vectors.TaskLedgerPathsVectors.shares_0_vectors_hold
#print axioms QCore.Vectors.TaskLedgerPathsVectors.shares_0_vectors_count
