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

import QCore.CollectionAccusingArms

/-! Audited Lean companion to card W43-COLLECTION-ACCUSING-UNEXERCISED-IN-CORPUS. -/

#print axioms QCore.CollectionAccusingArms.vacuous_violation_reports_nothing
#print axioms QCore.CollectionAccusingArms.other_instruction_reports_nothing
#print axioms QCore.CollectionAccusingArms.released_array_elementStore_accuses_useAfterRelease
#print axioms QCore.CollectionAccusingArms.released_array_elementRelease_accuses_useAfterRelease
#print axioms QCore.CollectionAccusingArms.released_array_branchNull_accuses_useAfterRelease
#print axioms QCore.CollectionAccusingArms.branch_joined_released_array_accuses_useAfterRelease
#print axioms QCore.CollectionAccusingArms.released_element_release_accuses_doubleRelease
#print axioms QCore.CollectionAccusingArms.kind_mismatch_release_accuses
#print axioms QCore.CollectionAccusingArms.released_element_null_test_accuses_useAfterRelease
#print axioms QCore.CollectionAccusingArms.nonnull_live_element_overwrite_accuses_leak
#print axioms QCore.CollectionAccusingArms.nullable_live_element_overwrite_never_accuses
#print axioms QCore.CollectionAccusingArms.live_element_matching_release_never_accuses
#print axioms QCore.CollectionAccusingArms.live_element_null_test_never_accuses
#print axioms QCore.CollectionAccusingArms.unfilled_element_never_accuses
#print axioms QCore.CollectionAccusingArms.unknown_collection_never_accuses_at_node
#print axioms QCore.CollectionAccusingArms.vacuous_exit_reports_nothing
#print axioms QCore.CollectionAccusingArms.exit_live_elements_freed_array_accuses_leak
#print axioms QCore.CollectionAccusingArms.exit_live_elements_unfreed_array_accuses_leak
#print axioms QCore.CollectionAccusingArms.exit_live_elements_automatic_array_accuses_leak
#print axioms QCore.CollectionAccusingArms.exit_cleanly_escaped_array_discharges
#print axioms QCore.CollectionAccusingArms.exit_exempt_out_slot_array_discharges
#print axioms QCore.CollectionAccusingArms.exit_partial_escape_refuses_never_accuses
#print axioms QCore.CollectionAccusingArms.exit_unresolved_array_refuses_never_accuses
#print axioms QCore.CollectionAccusingArms.exit_unknown_collection_refuses_never_accuses
#print axioms QCore.CollectionAccusingArms.exit_no_live_elements_discharges
#print axioms QCore.CollectionAccusingArms.accusing_diag_is_unsafe_never_safe
#print axioms QCore.CollectionAccusingArms.undecided_diag_is_unknown_never_safe
#print axioms QCore.CollectionAccusingArms.witness_element_leak_freed_array
#print axioms QCore.CollectionAccusingArms.witness_element_leak_unfreed_array
#print axioms QCore.CollectionAccusingArms.witness_element_leak_automatic_array
#print axioms QCore.CollectionAccusingArms.witness_element_leak_overwrite
#print axioms QCore.CollectionAccusingArms.witness_element_double_release
#print axioms QCore.CollectionAccusingArms.witness_element_kind_mismatch
#print axioms QCore.CollectionAccusingArms.witness_element_use_after_release_null_test
#print axioms QCore.CollectionAccusingArms.witness_element_use_after_release_freed_array
#print axioms QCore.CollectionAccusingArms.witness_element_use_after_release_branch_joined_array
#print axioms QCore.CollectionAccusingArms.witness_safe_discharged_exit
#print axioms QCore.CollectionAccusingArms.witness_safe_escaped_exit
#print axioms QCore.CollectionAccusingArms.witness_refused_nullable_overwrite
#print axioms QCore.CollectionAccusingArms.witness_refused_unknown_exit
