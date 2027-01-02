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

import QCore.DescriptorAccusingArms

/-! Audited Lean companion to card W43-DESCRIPTOR-ACCUSING-ARMS-UNEXERCISED-IN-CORPUS. -/

#print axioms QCore.DescriptorAccusingArms.unreachable_node_reports_nothing
#print axioms QCore.DescriptorAccusingArms.other_instruction_reports_nothing
#print axioms QCore.DescriptorAccusingArms.kindMismatchedRelease_iff
#print axioms QCore.DescriptorAccusingArms.useAfterClose_iff
#print axioms QCore.DescriptorAccusingArms.kindMismatchedRelease_sound
#print axioms QCore.DescriptorAccusingArms.useAfterClose_sound
#print axioms QCore.DescriptorAccusingArms.heap_released_by_stream_accuses
#print axioms QCore.DescriptorAccusingArms.stream_released_by_heap_accuses
#print axioms QCore.DescriptorAccusingArms.stream_released_by_release_instr_accuses
#print axioms QCore.DescriptorAccusingArms.descriptor_released_by_heap_accuses
#print axioms QCore.DescriptorAccusingArms.released_descriptor_borrow_accuses
#print axioms QCore.DescriptorAccusingArms.released_stream_borrow_accuses
#print axioms QCore.DescriptorAccusingArms.branch_joined_close_then_use_accuses
#print axioms QCore.DescriptorAccusingArms.branch_joined_close_then_use_symmetric
#print axioms QCore.DescriptorAccusingArms.accusing_report_is_never_safe
#print axioms QCore.DescriptorAccusingArms.matching_release_never_accuses
#print axioms QCore.DescriptorAccusingArms.live_borrow_never_accuses
#print axioms QCore.DescriptorAccusingArms.heap_borrow_after_release_never_accuses_useAfterClose
#print axioms QCore.DescriptorAccusingArms.reference_borrow_after_release_never_accuses_useAfterClose
#print axioms QCore.DescriptorAccusingArms.unbound_place_never_accuses
#print axioms QCore.DescriptorAccusingArms.unknown_pointer_never_accuses
#print axioms QCore.DescriptorAccusingArms.non_identity_derivation_never_accuses
#print axioms QCore.DescriptorAccusingArms.ambiguous_multi_target_never_accuses
#print axioms QCore.DescriptorAccusingArms.witness_heap_freed_by_stream_close
#print axioms QCore.DescriptorAccusingArms.witness_stream_freed_by_heap_free
#print axioms QCore.DescriptorAccusingArms.witness_stream_freed_by_release_instr
#print axioms QCore.DescriptorAccusingArms.witness_descriptor_read_after_close
#print axioms QCore.DescriptorAccusingArms.witness_stream_flush_after_close
#print axioms QCore.DescriptorAccusingArms.witness_branch_joined_descriptor_use_after_close
#print axioms QCore.DescriptorAccusingArms.witness_matching_releases_silent
#print axioms QCore.DescriptorAccusingArms.witness_ambiguous_cross_branch_not_accused
