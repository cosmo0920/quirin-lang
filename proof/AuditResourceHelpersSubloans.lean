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

import QCore.ResourceHelpersSubloans

/-! Audited companion to card `RESOURCE-HELPERS-SUBLOANS`. -/

#print axioms QCore.ResourceHelpersSubloans.lifetimeContained_refl
#print axioms QCore.ResourceHelpersSubloans.lifetimeContained_trans
#print axioms QCore.ResourceHelpersSubloans.rangeContained_trans
#print axioms QCore.ResourceHelpersSubloans.subloan_access_within_extent
#print axioms QCore.ResourceHelpersSubloans.rangesOverlap_symm
#print axioms QCore.ResourceHelpersSubloans.empty_range_never_overlaps
#print axioms QCore.ResourceHelpersSubloans.disjoint_ranges_do_not_overlap
#print axioms QCore.ResourceHelpersSubloans.loansConflict_symm
#print axioms QCore.ResourceHelpersSubloans.different_resources_never_conflict
#print axioms QCore.ResourceHelpersSubloans.overlapping_shared_subloans_compatible
#print axioms QCore.ResourceHelpersSubloans.disjoint_exclusive_subloans_compatible
#print axioms QCore.ResourceHelpersSubloans.exclusive_overlapping_subloan_conflicts
#print axioms QCore.ResourceHelpersSubloans.exclusive_subloan_blocks_shared_overlap
#print axioms QCore.ResourceHelpersSubloans.invalid_range_subloan_refused
#print axioms QCore.ResourceHelpersSubloans.outliving_subloan_refused
#print axioms QCore.ResourceHelpersSubloans.conflicting_subloan_refused
#print axioms QCore.ResourceHelpersSubloans.admitSubloan_sound
#print axioms QCore.ResourceHelpersSubloans.admitSubloan_preserves_aliasing
#print axioms QCore.ResourceHelpersSubloans.relend_range_widening_refused
#print axioms QCore.ResourceHelpersSubloans.relend_privilege_escalation_refused
#print axioms QCore.ResourceHelpersSubloans.relend_outliving_parent_refused
#print axioms QCore.ResourceHelpersSubloans.valid_relend_preserves_containment
#print axioms QCore.ResourceHelpersSubloans.local_borrow_cannot_escape
#print axioms QCore.ResourceHelpersSubloans.aliasing_returned_borrow_refused
#print axioms QCore.ResourceHelpersSubloans.admitted_returned_borrow_is_sound
#print axioms QCore.ResourceHelpersSubloans.v1_read_return_refused
#print axioms QCore.ResourceHelpersSubloans.v1_write_return_refused
#print axioms QCore.ResourceHelpersSubloans.v1_relend_of_read_param_refused
#print axioms QCore.ResourceHelpersSubloans.v1_relend_of_write_param_refused
#print axioms QCore.ResourceHelpersSubloans.v1_borrow_of_moved_refused
#print axioms QCore.ResourceHelpersSubloans.v1_borrow_of_dropped_refused
#print axioms QCore.ResourceHelpersSubloans.v1_borrow_escape_as_owned_refused
#print axioms QCore.ResourceHelpersSubloans.v1_incompatible_write_write_aliasing_refused
#print axioms QCore.ResourceHelpersSubloans.v1_incompatible_owned_write_aliasing_refused
#print axioms QCore.ResourceHelpersSubloans.v1_incompatible_owned_owned_aliasing_refused
#print axioms QCore.ResourceHelpersSubloans.disjoint_exclusive_subloans_admitted_witness
#print axioms QCore.ResourceHelpersSubloans.valid_returned_borrow_witness
#print axioms QCore.ResourceHelpersSubloans.dangling_local_returned_borrow_refused_witness
#print axioms QCore.ResourceHelpersSubloans.overlapping_exclusive_subloans_refused_witness
