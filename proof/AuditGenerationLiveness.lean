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

import QCore.GenerationLiveness
import QCore.Vectors.GenerationLivenessVectors

-- Card CONF-LIFETIME-SOURCE-LOWERING (R01): the scoped-task route's Buffer
-- generations on the event checker's lifetime projection.

-- What admission means, clause by clause.
#print axioms QCore.GenerationLiveness.scan_error_is_not_admitted
#print axioms QCore.GenerationLiveness.admitted_facts

-- Access after destroy, for every fact list and every kind of use, and the
-- same after a successor generation is live; an address is not an identity.
#print axioms QCore.GenerationLiveness.dead_generation_use_is_refused
#print axioms QCore.GenerationLiveness.use_after_destroy_is_never_admitted
#print axioms QCore.GenerationLiveness.stale_use_after_successor_is_never_admitted
#print axioms QCore.GenerationLiveness.reused_identity_is_never_admitted
#print axioms QCore.GenerationLiveness.address_as_identity_is_never_admitted

-- Destroy without quiescence, and no generation left alive.
#print axioms QCore.GenerationLiveness.destroy_waits_for_every_borrower
#print axioms QCore.GenerationLiveness.admitted_generations_are_destroyed

-- A payload write (card CONF-LIFETIME-SOURCE-SHAPES): it waits for every
-- borrower, a later borrower is created after it, and so no read races it.
#print axioms QCore.GenerationLiveness.write_waits_for_every_borrower
#print axioms QCore.GenerationLiveness.lend_after_write_is_to_a_later_task
#print axioms QCore.GenerationLiveness.read_after_own_join_is_never_admitted
#print axioms QCore.GenerationLiveness.every_read_is_ordered_with_every_write

-- A Buffer moved into a worker (the same card's second slice): what a run knows
-- of custody, who may use the generation when, and the order of every access.
#print axioms QCore.GenerationLiveness.kept_start
#print axioms QCore.GenerationLiveness.kept_step
#print axioms QCore.GenerationLiveness.kept_run
#print axioms QCore.GenerationLiveness.run_moves_at_creation
#print axioms QCore.GenerationLiveness.act_after_own_join_is_never_admitted
#print axioms QCore.GenerationLiveness.admitted_read_was_given
#print axioms QCore.GenerationLiveness.move_waits_for_every_borrower
#print axioms QCore.GenerationLiveness.worker_write_needs_custody
#print axioms QCore.GenerationLiveness.creator_use_after_move_waits_for_the_return
#print axioms QCore.GenerationLiveness.every_access_is_ordered_with_every_write

-- A generation a worker creates (the same card's third slice): one creator for
-- one identity, whoever creates it, and nothing for the root before the join.
#print axioms QCore.GenerationLiveness.scanStep_creates
#print axioms QCore.GenerationLiveness.scan_started_stays
#print axioms QCore.GenerationLiveness.scan_created_origin
#print axioms QCore.GenerationLiveness.scan_records_creation
#print axioms QCore.GenerationLiveness.scan_custody_is_single
#print axioms QCore.GenerationLiveness.an_identity_has_one_creator
#print axioms QCore.GenerationLiveness.used_was_started
#print axioms QCore.GenerationLiveness.made_before
#print axioms QCore.GenerationLiveness.creator_use_of_a_workers_generation_waits_for_the_return
#print axioms QCore.GenerationLiveness.admitted_worker_generations_are_destroyed

-- Typed scalar payloads (the same card's fourth slice): positive byte extent,
-- surface-type admission/refusal boundaries, payload-type invariance, and
-- lifetime soundness across all scalar payload types.
#print axioms QCore.GenerationLiveness.PayloadType.extent_pos
#print axioms QCore.GenerationLiveness.ownedBuffer_admitted_for_all_payloads
#print axioms QCore.GenerationLiveness.readLoan_admitted_only_as_param
#print axioms QCore.GenerationLiveness.writeLease_refused_for_all_payloads
#print axioms QCore.GenerationLiveness.non_scalar_surface_shapes_refused
#print axioms QCore.GenerationLiveness.TypedFact.erase_retype
#print axioms QCore.GenerationLiveness.typed_retype_preserves_verdict
#print axioms QCore.GenerationLiveness.typed_use_after_destroy_is_never_admitted
#print axioms QCore.GenerationLiveness.typed_destroy_waits_for_every_borrower
#print axioms QCore.GenerationLiveness.typed_creator_use_of_a_workers_generation_waits_for_the_return
#print axioms QCore.GenerationLiveness.typed_admitted_generations_are_destroyed
#print axioms QCore.GenerationLiveness.typed_admitted_worker_generations_are_destroyed

-- Error-carrying Buffers and scalar value computations (the same card's fifth
-- slice): computation invariance, return-channel invariance, join ordering,
-- destruction completeness, and fail-closed observation boundaries.
#print axioms QCore.GenerationLiveness.compute_preserves_verdict
#print axioms QCore.GenerationLiveness.channel_invariance
#print axioms QCore.GenerationLiveness.shape_use_after_destroy_is_never_admitted
#print axioms QCore.GenerationLiveness.shape_creator_use_after_move_waits_for_return_and_join
#print axioms QCore.GenerationLiveness.shape_creator_use_of_worker_generation_waits_for_return_and_join
#print axioms QCore.GenerationLiveness.shape_admitted_generations_are_destroyed
#print axioms QCore.GenerationLiveness.worker_error_with_buffer_maps_to_moveBack
#print axioms QCore.GenerationLiveness.root_error_with_buffer_is_refused
#print axioms QCore.GenerationLiveness.root_buffer_return_is_refused
#print axioms QCore.GenerationLiveness.join_failed_is_refused

-- The single-source decision vectors shared with Rust.
#print axioms QCore.Vectors.GenerationLivenessVectors.decide_symbols_vectors_hold
#print axioms QCore.Vectors.GenerationLivenessVectors.decide_symbols_vectors_count
