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
#print axioms QCore.UncastLaterLowerings.return_fallback_keeps_eq_later_keeps_false
#print axioms QCore.UncastLaterLowerings.return_fallback_never_admits_hidden_place
#print axioms QCore.UncastLaterLowerings.return_fallback_keeps_refusal
#print axioms QCore.UncastLaterLowerings.return_fallback_nothing_hidden_is_identity
#print axioms QCore.UncastLaterLowerings.return_fallback_guard_only_removes_admissions
#print axioms QCore.UncastLaterLowerings.return_fallback_table_never_admits_hidden_place
#print axioms QCore.Vectors.UncastLaterLoweringsVectors.return_fallback_keeps_vectors_hold
#print axioms QCore.Vectors.UncastLaterLoweringsVectors.return_fallback_keeps_vectors_count
#print axioms QCore.UncastLaterLowerings.call_actual_refused_by_fl05_is_never_removable
#print axioms QCore.UncastLaterLowerings.call_actual_punned_view_is_never_removable
#print axioms QCore.UncastLaterLowerings.call_actual_unclassified_pointee_is_never_removable
#print axioms QCore.UncastLaterLowerings.call_actual_volatile_or_atomic_is_never_removable
#print axioms QCore.UncastLaterLowerings.removable_name_view_at_pos_refines
#print axioms QCore.UncastLaterLowerings.non_call_actual_name_view_unchanged
#print axioms QCore.UncastLaterLowerings.plain_name_actual_view_refused_never_kept
#print axioms QCore.UncastLaterLowerings.plain_name_actual_punned_view_never_kept
#print axioms QCore.UncastLaterLowerings.plain_name_actual_unclassified_pointee_never_kept
#print axioms QCore.UncastLaterLowerings.plain_name_actual_volatile_or_atomic_never_kept
#print axioms QCore.UncastLaterLowerings.plain_name_actual_valid_view_kept
#print axioms QCore.UncastLaterLowerings.non_call_actual_or_non_plain_view_kept
#print axioms QCore.Vectors.UncastLaterLoweringsVectors.removable_name_view_at_pos_vectors_hold
#print axioms QCore.Vectors.UncastLaterLoweringsVectors.removable_name_view_at_pos_vectors_count
#print axioms QCore.Vectors.UncastLaterLoweringsVectors.plain_name_actual_view_keeps_vectors_hold
#print axioms QCore.Vectors.UncastLaterLoweringsVectors.plain_name_actual_view_keeps_vectors_count
#print axioms QCore.UncastLaterLowerings.first_classification_no_node_refuses_unread_cast
#print axioms QCore.UncastLaterLowerings.first_classification_no_node_keeps_refusal
#print axioms QCore.UncastLaterLowerings.first_classification_no_node_only_removes_admissions
#print axioms QCore.UncastLaterLowerings.first_classification_no_node_unique_node_unchanged
#print axioms QCore.UncastLaterLowerings.first_classification_no_node_readable_cast_kept
#print axioms QCore.UncastLaterLowerings.first_classification_no_node_no_cast_kept
#print axioms QCore.Vectors.UncastLaterLoweringsVectors.first_classification_no_node_keeps_vectors_hold
#print axioms QCore.Vectors.UncastLaterLoweringsVectors.first_classification_no_node_keeps_vectors_count
