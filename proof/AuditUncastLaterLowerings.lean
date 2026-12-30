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

import QCore.UncastLaterLowerings
import QCore.Vectors.UncastLaterLoweringsVectors

/-! Audited companion to card FQ-70 (gateway rule 12h amended,
`GAPO-UNCAST-ACTUALS-AFTER-LATER-LOWERINGS`). -/

#print axioms QCore.UncastLaterLowerings.one_cast_is_a_hidden_place
#print axioms QCore.UncastLaterLowerings.a_chain_of_views_is_a_hidden_place
#print axioms QCore.UncastLaterLowerings.only_a_view_of_a_place_hides
#print axioms QCore.UncastLaterLowerings.chain_preserves_identity
#print axioms QCore.UncastLaterLowerings.a_hidden_place_is_never_admitted_later
#print axioms QCore.UncastLaterLowerings.a_refusal_is_kept
#print axioms QCore.UncastLaterLowerings.nothing_hidden_is_the_identity
#print axioms QCore.UncastLaterLowerings.the_guard_only_removes_admissions
#print axioms QCore.UncastLaterLowerings.hu_never_lowers_a_kept_hidden_place
#print axioms QCore.Vectors.UncastLaterLoweringsVectors.hides_a_place_vectors_hold
#print axioms QCore.Vectors.UncastLaterLoweringsVectors.hides_a_place_vectors_count
#print axioms QCore.Vectors.UncastLaterLoweringsVectors.later_keeps_vectors_hold
#print axioms QCore.Vectors.UncastLaterLoweringsVectors.later_keeps_vectors_count
#print axioms QCore.UncastLaterLowerings.a_chain_of_name_views_is_never_read_later
#print axioms QCore.UncastLaterLowerings.an_unreadable_name_view_is_unread
#print axioms QCore.UncastLaterLowerings.nothing_outside_the_actuals_is_read_later
#print axioms QCore.Vectors.UncastLaterLoweringsVectors.read_later_vectors_hold
#print axioms QCore.Vectors.UncastLaterLoweringsVectors.read_later_vectors_count
#print axioms QCore.UncastLaterLowerings.no_node_unread_cast_is_never_admitted
#print axioms QCore.UncastLaterLowerings.no_node_refusal_is_kept
#print axioms QCore.UncastLaterLowerings.no_node_without_pointer_cast_is_identity
#print axioms QCore.UncastLaterLowerings.no_node_read_by_cast_place_is_identity
#print axioms QCore.UncastLaterLowerings.no_node_guard_only_removes_admissions
#print axioms QCore.UncastLaterLowerings.with_node_first_class_keeps_defers_to_ast
#print axioms QCore.Vectors.UncastLaterLoweringsVectors.first_class_keeps_vectors_hold
#print axioms QCore.Vectors.UncastLaterLoweringsVectors.first_class_keeps_vectors_count
#print axioms QCore.UncastLaterLowerings.one_name_view_is_removable
#print axioms QCore.UncastLaterLowerings.chain_of_name_views_is_removable
#print axioms QCore.UncastLaterLowerings.only_view_chain_over_name_at_value_pos_removable
#print axioms QCore.UncastLaterLowerings.non_view_chain_link_refused
#print axioms QCore.UncastLaterLowerings.non_value_pos_refused
#print axioms QCore.UncastLaterLowerings.hidden_plain_name_chain_is_removed
#print axioms QCore.UncastLaterLowerings.removable_name_view_preserves_identity
#print axioms QCore.Vectors.UncastLaterLoweringsVectors.removable_name_view_vectors_hold
#print axioms QCore.Vectors.UncastLaterLoweringsVectors.removable_name_view_vectors_count
