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

import QCore.SourceLivenessTrace
import QCore.Vectors.SourceLivenessTraceVectors

-- Card LIVENESS-SOURCE-TRACE-FRAGMENT: theorems over every program of the
-- generation-liveness source fragment. They are about the Lean lowering and the
-- Lean checker model; the Rust route is bound to that lowering by
-- `source_liveness_trace.vectors.json`, and nothing here is about the emitted C.
#print axioms QCore.SourceLivenessTrace.path_sound_iff_admitted
#print axioms QCore.SourceLivenessTrace.path_is_plain
#print axioms QCore.SourceLivenessTrace.accepted_program_is_admitted
#print axioms QCore.SourceLivenessTrace.two_buffers_lent_accepted
#print axioms QCore.SourceLivenessTrace.accepted_program_is_certified
#print axioms QCore.SourceLivenessTrace.accepted_program_has_no_use_after_destroy
#print axioms QCore.SourceLivenessTrace.accepted_program_destroys_quiescent
#print axioms QCore.SourceLivenessTrace.accepted_program_destroys_every_generation
#print axioms QCore.SourceLivenessTrace.unsound_program_has_refused_path
#print axioms QCore.SourceLivenessTrace.sound_iff_certified
#print axioms QCore.SourceLivenessTrace.refused_program
#print axioms QCore.SourceLivenessTrace.accepted_iff_admitted
#print axioms QCore.SourceLivenessTrace.acceptance_is_stricter
#print axioms QCore.SourceLivenessTrace.accepted_example

-- Card LIVENESS-SOURCE-TRACE-WIDER-SHAPES: extended source-to-trace theorems
-- covering moved Buffers, worker writes/drops, Buffer return/move-back on join,
-- worker-allocated Buffers, worker branching allocations, and worker unit errors
-- (`TryOutcome` join edge).
#print axioms QCore.SourceLivenessTrace.Wider.path_sound_iff_admitted
#print axioms QCore.SourceLivenessTrace.Wider.accepted_program_is_admitted
#print axioms QCore.SourceLivenessTrace.Wider.accepted_program_is_certified
#print axioms QCore.SourceLivenessTrace.Wider.accepted_program_has_no_use_after_destroy
#print axioms QCore.SourceLivenessTrace.Wider.accepted_program_destroys_every_generation
#print axioms QCore.SourceLivenessTrace.Wider.accepted_program_destroys_every_worker_generation
#print axioms QCore.SourceLivenessTrace.Wider.accepted_program_creator_use_after_move_waits
#print axioms QCore.SourceLivenessTrace.Wider.accepted_program_creator_use_of_worker_gen_waits
#print axioms QCore.SourceLivenessTrace.Wider.unsound_program_has_refused_path
#print axioms QCore.SourceLivenessTrace.Wider.sound_iff_certified
#print axioms QCore.SourceLivenessTrace.Wider.refused_program
#print axioms QCore.SourceLivenessTrace.Wider.accepted_iff_admitted
#print axioms QCore.SourceLivenessTrace.Wider.move_round_trip_accepted
#print axioms QCore.SourceLivenessTrace.Wider.worker_alloc_try_outcome_accepted

-- Decision vectors, shared with the compiled route.
#print axioms QCore.Vectors.SourceLivenessTraceVectors.body_0_vectors_hold
#print axioms QCore.Vectors.SourceLivenessTraceVectors.body_0_vectors_count
#print axioms QCore.Vectors.SourceLivenessTraceVectors.body_1_vectors_hold
#print axioms QCore.Vectors.SourceLivenessTraceVectors.body_1_vectors_count
#print axioms QCore.Vectors.SourceLivenessTraceVectors.body_2_vectors_hold
#print axioms QCore.Vectors.SourceLivenessTraceVectors.body_2_vectors_count
#print axioms QCore.Vectors.SourceLivenessTraceVectors.body_3_vectors_hold
#print axioms QCore.Vectors.SourceLivenessTraceVectors.body_3_vectors_count
#print axioms QCore.Vectors.SourceLivenessTraceVectors.body_4_vectors_hold
#print axioms QCore.Vectors.SourceLivenessTraceVectors.body_4_vectors_count
#print axioms QCore.Vectors.SourceLivenessTraceVectors.body_5_vectors_hold
#print axioms QCore.Vectors.SourceLivenessTraceVectors.body_5_vectors_count
#print axioms QCore.Vectors.SourceLivenessTraceVectors.body_6_vectors_hold
#print axioms QCore.Vectors.SourceLivenessTraceVectors.body_6_vectors_count
#print axioms QCore.Vectors.SourceLivenessTraceVectors.owner_0_vectors_hold
#print axioms QCore.Vectors.SourceLivenessTraceVectors.owner_0_vectors_count
#print axioms QCore.Vectors.SourceLivenessTraceVectors.owner_1_vectors_hold
#print axioms QCore.Vectors.SourceLivenessTraceVectors.owner_1_vectors_count
#print axioms QCore.Vectors.SourceLivenessTraceVectors.owner_2_vectors_hold
#print axioms QCore.Vectors.SourceLivenessTraceVectors.owner_2_vectors_count
#print axioms QCore.Vectors.SourceLivenessTraceVectors.owner_3_vectors_hold
#print axioms QCore.Vectors.SourceLivenessTraceVectors.owner_3_vectors_count
#print axioms QCore.Vectors.SourceLivenessTraceVectors.accepted_0_vectors_hold
#print axioms QCore.Vectors.SourceLivenessTraceVectors.accepted_0_vectors_count
#print axioms QCore.Vectors.SourceLivenessTraceVectors.accepted_1_vectors_hold
#print axioms QCore.Vectors.SourceLivenessTraceVectors.accepted_1_vectors_count
#print axioms QCore.Vectors.SourceLivenessTraceVectors.edited_0_vectors_hold
#print axioms QCore.Vectors.SourceLivenessTraceVectors.edited_0_vectors_count
#print axioms QCore.Vectors.SourceLivenessTraceVectors.edited_1_vectors_hold
#print axioms QCore.Vectors.SourceLivenessTraceVectors.edited_1_vectors_count
#print axioms QCore.Vectors.SourceLivenessTraceVectors.edited_2_vectors_hold
#print axioms QCore.Vectors.SourceLivenessTraceVectors.edited_2_vectors_count
#print axioms QCore.Vectors.SourceLivenessTraceVectors.named_0_vectors_hold
#print axioms QCore.Vectors.SourceLivenessTraceVectors.named_0_vectors_count
#print axioms QCore.Vectors.SourceLivenessTraceVectors.named_1_vectors_hold
#print axioms QCore.Vectors.SourceLivenessTraceVectors.named_1_vectors_count
#print axioms QCore.Vectors.SourceLivenessTraceVectors.phases_0_vectors_hold
#print axioms QCore.Vectors.SourceLivenessTraceVectors.phases_0_vectors_count
#print axioms QCore.Vectors.SourceLivenessTraceVectors.phases_1_vectors_hold
#print axioms QCore.Vectors.SourceLivenessTraceVectors.phases_1_vectors_count
#print axioms QCore.Vectors.SourceLivenessTraceVectors.phases_2_vectors_hold
#print axioms QCore.Vectors.SourceLivenessTraceVectors.phases_2_vectors_count
#print axioms QCore.Vectors.SourceLivenessTraceVectors.phases_3_vectors_hold
#print axioms QCore.Vectors.SourceLivenessTraceVectors.phases_3_vectors_count
#print axioms QCore.Vectors.SourceLivenessTraceVectors.phases_4_vectors_hold
#print axioms QCore.Vectors.SourceLivenessTraceVectors.phases_4_vectors_count
#print axioms QCore.Vectors.SourceLivenessTraceVectors.phases_5_vectors_hold
#print axioms QCore.Vectors.SourceLivenessTraceVectors.phases_5_vectors_count
#print axioms QCore.Vectors.SourceLivenessTraceVectors.phases_6_vectors_hold
#print axioms QCore.Vectors.SourceLivenessTraceVectors.phases_6_vectors_count
#print axioms QCore.Vectors.SourceLivenessTraceVectors.wider_0_vectors_hold
#print axioms QCore.Vectors.SourceLivenessTraceVectors.wider_0_vectors_count
