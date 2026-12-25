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

import QCore.MultiParentBorrow
import QCore.Vectors.MultiParentBorrowVectors

-- Card U13 (§C04.15.2): `resource_return_borrowed_from_any(p1, p2, ..., nullable|nonnull)`.

-- Decision-table soundness, conjunction, symmetry, monotonicity, and fail-closed characterizations
#print axioms QCore.MultiParentBorrow.resolve_empty_refuses_fail_closed
#print axioms QCore.MultiParentBorrow.resolve_dangling_iff
#print axioms QCore.MultiParentBorrow.resolve_refuse_unknown_iff
#print axioms QCore.MultiParentBorrow.resolve_borrowed_live_iff
#print axioms QCore.MultiParentBorrow.single_parent_release_invalidates
#print axioms QCore.MultiParentBorrow.unknown_parent_refuses_fail_closed
#print axioms QCore.MultiParentBorrow.resolve_order_independent
#print axioms QCore.MultiParentBorrow.resolve_two_parent_symmetric
#print axioms QCore.MultiParentBorrow.resolve_reverse_invariant
#print axioms QCore.MultiParentBorrow.resolve_append_comm
#print axioms QCore.MultiParentBorrow.resolve_duplicate_idempotent
#print axioms QCore.MultiParentBorrow.resolve_cons_borrowed_live
#print axioms QCore.MultiParentBorrow.use_verdict_monotone_two_parent

-- Single-action verdicts and violation kinds
#print axioms QCore.MultiParentBorrow.destroy_always_unsafe
#print axioms QCore.MultiParentBorrow.destroy_always_invalid_release
#print axioms QCore.MultiParentBorrow.use_borrowed_live_is_safe
#print axioms QCore.MultiParentBorrow.use_dangling_is_use_after_release
#print axioms QCore.MultiParentBorrow.use_refuse_unknown_is_unknown
#print axioms QCore.MultiParentBorrow.drop_without_destroy_characterization

-- Operational model monotonicity and lifecycle soundness
#print axioms QCore.MultiParentBorrow.run_append
#print axioms QCore.MultiParentBorrow.step_preserves_refused
#print axioms QCore.MultiParentBorrow.run_preserves_refused
#print axioms QCore.MultiParentBorrow.step_preserves_violated
#print axioms QCore.MultiParentBorrow.run_preserves_violated
#print axioms QCore.MultiParentBorrow.refused_never_safe
#print axioms QCore.MultiParentBorrow.violated_is_unsafe
#print axioms QCore.MultiParentBorrow.two_live_parents_use_and_drop_is_safe
#print axioms QCore.MultiParentBorrow.two_live_parents_destroy_is_invalid_release
#print axioms QCore.MultiParentBorrow.release_first_parent_use_is_use_after_release
#print axioms QCore.MultiParentBorrow.release_second_parent_use_is_use_after_release
#print axioms QCore.MultiParentBorrow.release_parent_drop_without_use_is_safe
#print axioms QCore.MultiParentBorrow.empty_parent_call_refuses_fail_closed
#print axioms QCore.MultiParentBorrow.unknown_parent_call_refuses_fail_closed

-- Exhaustive two-parent state-space coverage and single-sourced decision vectors
#print axioms QCore.MultiParentBorrow.all_two_parent_inputs_complete
#print axioms QCore.MultiParentBorrow.exhaustive_two_parent_table_covers_all
#print axioms QCore.MultiParentBorrow.exhaustive_two_parent_table_holds
#print axioms QCore.Vectors.MultiParentBorrowVectors.resolve_vectors_hold
#print axioms QCore.Vectors.MultiParentBorrowVectors.resolve_vectors_count
#print axioms QCore.Vectors.MultiParentBorrowVectors.use_action_vectors_hold
#print axioms QCore.Vectors.MultiParentBorrowVectors.use_action_vectors_count
#print axioms QCore.Vectors.MultiParentBorrowVectors.destroy_action_vectors_hold
#print axioms QCore.Vectors.MultiParentBorrowVectors.destroy_action_vectors_count
#print axioms QCore.Vectors.MultiParentBorrowVectors.drop_action_vectors_hold
#print axioms QCore.Vectors.MultiParentBorrowVectors.drop_action_vectors_count
