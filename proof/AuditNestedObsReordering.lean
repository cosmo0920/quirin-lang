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

import QCore.NestedObsReordering
import QCore.Vectors.NestedObsReorderingVectors

-- Cards CONF-NESTED-WORKERS-STD-IO and OBS-REORDERING-SPAWN-RECORD: the order
-- creations and joins give the lines of one window, and the comparison under it.

-- A line's address: when one precedes another, and that a missing one orders
-- nothing.
#print axioms QCore.NestedObsReordering.precedes_iff
#print axioms QCore.NestedObsReordering.empty_address_is_unordered

-- The address is sound over every schedule that respects program order,
-- creation and join; a line at any depth stays between the creation and the
-- join of each task above it. The premises are satisfiable, and the pair the
-- address leaves open is performed in both orders.
#print axioms QCore.NestedObsReordering.line_lies_inside_every_ancestor
#print axioms QCore.NestedObsReordering.above_step
#print axioms QCore.NestedObsReordering.address_step_bounds
#print axioms QCore.NestedObsReordering.precedes_is_performed_order
#print axioms QCore.NestedObsReordering.concurrent_pair_is_left_open
#print axioms QCore.NestedObsReordering.performed_stream_is_ordered

-- The root logs a creation after performing it: that record is unordered against
-- the new worker's lines, and ordered before every later worker's.
#print axioms QCore.NestedObsReordering.creation_record_is_no_barrier
#print axioms QCore.NestedObsReordering.creation_record_precedes_later_workers

-- The relation: it refines v1, is v1 where nothing is ordered, refuses every
-- inversion, is an equivalence on ordered windows, and its generators are the
-- neighbours no creator orders.
#print axioms QCore.NestedObsReordering.mem_own
#print axioms QCore.NestedObsReordering.mem_of_own
#print axioms QCore.NestedObsReordering.proj_erase
#print axioms QCore.NestedObsReordering.admits_refines_v1
#print axioms QCore.NestedObsReordering.unordered_window_is_v1
#print axioms QCore.NestedObsReordering.inversion_is_refused
#print axioms QCore.NestedObsReordering.admits_refl
#print axioms QCore.NestedObsReordering.admits_symm
#print axioms QCore.NestedObsReordering.admits_trans
#print axioms QCore.NestedObsReordering.unordered_neighbours_commute
#print axioms QCore.NestedObsReordering.fully_ordered_admits_only_itself

-- The decision procedure is exact.
#print axioms QCore.NestedObsReordering.own_eq_nil
#print axioms QCore.NestedObsReordering.decideAdmits_correct

-- The single-source decision vectors.
#print axioms QCore.Vectors.NestedObsReorderingVectors.precedes_vectors_hold
#print axioms QCore.Vectors.NestedObsReorderingVectors.precedes_vectors_count
