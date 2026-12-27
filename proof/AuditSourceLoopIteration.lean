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

import QCore.SourceLoopIteration
import QCore.Vectors.SourceLoopIterationVectors

-- Card LOOP-SUMMARY-ITERATION-IDENTITY (review row R06): the identity each
-- iteration of an exact `source.loop-summary.v1` loop acquires
-- (`qcore_core::iteration_identity`), and each iteration of a called one
-- (`qcore_core::bounded_call`). A model, not a refinement of the C.

-- The scheme: injective below the stride, refused above it, inside `u64`.
#print axioms QCore.SourceLoopIteration.first_iteration_keeps_literal
#print axioms QCore.SourceLoopIteration.identity_eq_shift
#print axioms QCore.SourceLoopIteration.wide_site_refused
#print axioms QCore.SourceLoopIteration.shift_pair_injective
#print axioms QCore.SourceLoopIteration.identity_injective
#print axioms QCore.SourceLoopIteration.identity_fits_u64
#print axioms QCore.SourceLoopIteration.written_literal_can_collide

-- The ledger, its duplicate gate, and why a literal cannot repeat.
#print axioms QCore.SourceLoopIteration.replay_append
#print axioms QCore.SourceLoopIteration.acquired_identity_refused
#print axioms QCore.SourceLoopIteration.literal_identity_fails_at_second_iteration

-- Every count of an identity body is admitted; a leaking body never is.
#print axioms QCore.SourceLoopIteration.unrolled_loop_runs
#print axioms QCore.SourceLoopIteration.identity_body_admitted_at_every_count
#print axioms QCore.SourceLoopIteration.leaking_body_never_restores_the_ledger
#print axioms QCore.SourceLoopIteration.sourceTrace_eq_unroll

-- A run-time count and any number of calls (card LOOP-CALL-TRACE-IDENTITY):
-- the epoch bound, the emitted arithmetic, uniqueness over a whole run, and the
-- refusal of a caller literal the calls compute.
#print axioms QCore.SourceLoopIteration.admitted_iteration_has_identity
#print axioms QCore.SourceLoopIteration.u32_maximum_admitted
#print axioms QCore.SourceLoopIteration.count_above_epochs_refused
#print axioms QCore.SourceLoopIteration.emitted_loop_publishes_its_identities
#print axioms QCore.SourceLoopIteration.run_identities_unique
#print axioms QCore.SourceLoopIteration.program_identities_unique
#print axioms QCore.SourceLoopIteration.written_computed_identity_refused
#print axioms QCore.SourceLoopIteration.one_epoch_repeats_across_calls
#print axioms QCore.SourceLoopIteration.called_loop_restores_the_ledger
#print axioms QCore.SourceLoopIteration.epoch_shift_composes

-- The Rust binding (`source_loop_iteration.vectors.json`).
#print axioms QCore.Vectors.SourceLoopIterationVectors.identity_value_vectors_hold
#print axioms QCore.Vectors.SourceLoopIterationVectors.identity_value_vectors_count
#print axioms QCore.Vectors.SourceLoopIterationVectors.exact_loop_admitted_vectors_hold
#print axioms QCore.Vectors.SourceLoopIterationVectors.exact_loop_admitted_vectors_count
#print axioms QCore.Vectors.SourceLoopIterationVectors.call_epochs_end_vectors_hold
#print axioms QCore.Vectors.SourceLoopIterationVectors.call_epochs_end_vectors_count
#print axioms QCore.Vectors.SourceLoopIterationVectors.call_identity_value_vectors_hold
#print axioms QCore.Vectors.SourceLoopIterationVectors.call_identity_value_vectors_count
#print axioms QCore.Vectors.SourceLoopIterationVectors.two_calls_admitted_vectors_hold
#print axioms QCore.Vectors.SourceLoopIterationVectors.two_calls_admitted_vectors_count
#print axioms QCore.Vectors.SourceLoopIterationVectors.two_loops_admitted_vectors_hold
#print axioms QCore.Vectors.SourceLoopIterationVectors.two_loops_admitted_vectors_count
