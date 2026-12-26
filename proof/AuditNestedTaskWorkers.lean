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

import QCore.NestedTaskWorkers
import QCore.Vectors.NestedTaskWorkersVectors

-- Card CONF-15 (`CONF-NESTED-WORKERS`): a spawned worker may open its own
-- thread scope on the scoped-task route.

-- The completion guard `ScopedTaskLedger::complete` enforces, with its exact
-- admission condition, bound to Rust's `completion_admitted` by
-- `nested_task_workers.vectors.json`.
#print axioms QCore.NestedTaskWorkers.canComplete_iff
#print axioms QCore.NestedTaskWorkers.unjoined_child_blocks_completion

-- The nested join discipline over every reachable ledger state: a finished
-- task's children are joined, so joining a task means its whole subtree was
-- joined first.
#print axioms QCore.NestedTaskWorkers.reachable_invariant
#print axioms QCore.NestedTaskWorkers.completed_task_children_joined
#print axioms QCore.NestedTaskWorkers.joined_subtree_is_fully_joined
#print axioms QCore.NestedTaskWorkers.completed_subtree_is_fully_joined

-- Card CONF-NESTED-WORKERS-STACK-CELLS: a lent stack cell is an address into
-- its creator's frame, and that frame is there while any borrower runs.
#print axioms QCore.NestedTaskWorkers.lender_frame_outlives_borrower
#print axioms QCore.NestedTaskWorkers.every_frame_above_a_running_task_is_active

-- Hierarchical identities: injective on admitted ordinal paths, the root's
-- children unchanged, and depth four inside the u32 range a Buffer
-- generation needs; bound to Rust's `nested_child_identity`.
#print axioms QCore.NestedTaskWorkers.childIdentity_injective
#print axioms QCore.NestedTaskWorkers.encode_injective
#print axioms QCore.NestedTaskWorkers.root_children_unchanged
#print axioms QCore.NestedTaskWorkers.encode_bound
#print axioms QCore.NestedTaskWorkers.depth_four_fits_u32

-- Card CONF-NESTED-WORKERS-SURFACE: the value surface (a raw pointer
-- refuses, a stack cell never decides), and the ordered queue: its replay never depends on the
-- values carried, and it never outgrows the emitted capacity.
#print axioms QCore.NestedTaskWorkers.surfaceAdmitted_iff
#print axioms QCore.NestedTaskWorkers.stack_cell_never_decides
#print axioms QCore.NestedTaskWorkers.raw_pointer_is_refused
#print axioms QCore.NestedTaskWorkers.position_bound_covers_spawn_and_join
#print axioms QCore.NestedTaskWorkers.queue_map
#print axioms QCore.NestedTaskWorkers.queue_within_bound

-- The single-source decision vectors.
#print axioms QCore.Vectors.NestedTaskWorkersVectors.can_complete_vectors_hold
#print axioms QCore.Vectors.NestedTaskWorkersVectors.child_identity_vectors_hold
#print axioms QCore.Vectors.NestedTaskWorkersVectors.ordinal_admitted_vectors_hold
#print axioms QCore.Vectors.NestedTaskWorkersVectors.can_complete_vectors_count
#print axioms QCore.Vectors.NestedTaskWorkersVectors.child_identity_vectors_count
#print axioms QCore.Vectors.NestedTaskWorkersVectors.ordinal_admitted_vectors_count
#print axioms QCore.Vectors.NestedTaskWorkersVectors.surface_admitted_vectors_hold
#print axioms QCore.Vectors.NestedTaskWorkersVectors.diagnostics_per_position_vectors_hold
#print axioms QCore.Vectors.NestedTaskWorkersVectors.surface_admitted_vectors_count
#print axioms QCore.Vectors.NestedTaskWorkersVectors.diagnostics_per_position_vectors_count
