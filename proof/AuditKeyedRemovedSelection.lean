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

import QCore.KeyedRemovedSelection

#print axioms QCore.KeyedRemovedSelection.null_key_selects_nothing
#print axioms QCore.KeyedRemovedSelection.keyed_selected_is_a_member
#print axioms QCore.KeyedRemovedSelection.detach_result_is_keyed_selection
#print axioms QCore.KeyedRemovedSelection.no_keyed_selection_moves_nothing
#print axioms QCore.KeyedRemovedSelection.keyed_selected_child_leaves_parent_custody
#print axioms QCore.KeyedRemovedSelection.keyed_detach_preserves_other_children
#print axioms QCore.KeyedRemovedSelection.keyed_detach_does_not_allocate_or_release
#print axioms QCore.KeyedRemovedSelection.keyed_detach_inventory_is_preserved
#print axioms QCore.KeyedRemovedSelection.keyed_delete_releases_exactly_the_selection
#print axioms QCore.KeyedRemovedSelection.keyed_delete_without_selection_changes_nothing
#print axioms QCore.KeyedRemovedSelection.keyed_delete_leaves_no_obligation_for_the_child
#print axioms QCore.KeyedRemovedSelection.caller_expand_iff_indexed
#print axioms QCore.KeyedRemovedSelection.accept_keyed_frame_needs_every_fact
#print axioms QCore.KeyedRemovedSelection.frame_vectors_hold
#print axioms QCore.KeyedRemovedSelection.selection_vectors_hold
