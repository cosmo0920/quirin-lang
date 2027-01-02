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

import QCore.W44CallArgumentFamilyWindow

/-! Audited Lean companion to card **W44-CALL-ARGUMENT-FAMILY-WINDOW**
(`crates/qcore-c-gateway/src/borrowed_actual.rs`,
`crates/qcore-c-gateway/src/legacy_call_argument_access.rs`). -/

-- Window inclusion and partition theorems.
#print axioms QCore.W44CallArgumentFamilyWindow.widened_family_contains_narrow_window
#print axioms QCore.W44CallArgumentFamilyWindow.typed_declarator_in_widened_only
#print axioms QCore.W44CallArgumentFamilyWindow.partition_exhaustive
#print axioms QCore.W44CallArgumentFamilyWindow.partition_disjoint
#print axioms QCore.W44CallArgumentFamilyWindow.admitted_iff

-- Fail-closed soundness guarantees.
#print axioms QCore.W44CallArgumentFamilyWindow.custody_position_fails_closed
#print axioms QCore.W44CallArgumentFamilyWindow.uncontracted_callee_fails_closed
#print axioms QCore.W44CallArgumentFamilyWindow.beyond_without_tail_fails_closed
#print axioms QCore.W44CallArgumentFamilyWindow.reads_descriptor_fails_closed
#print axioms QCore.W44CallArgumentFamilyWindow.inexact_destination_fails_closed
#print axioms QCore.W44CallArgumentFamilyWindow.unmodeled_shape_fails_closed
#print axioms QCore.W44CallArgumentFamilyWindow.unreadable_function_fails_closed
#print axioms QCore.W44CallArgumentFamilyWindow.c02p_tracked_base_fails_closed

-- Category-specific fail-closed guarantees.
#print axioms QCore.W44CallArgumentFamilyWindow.pointer_member_address_fails_closed
#print axioms QCore.W44CallArgumentFamilyWindow.nested_call_actual_fails_closed
#print axioms QCore.W44CallArgumentFamilyWindow.cast_actual_fails_closed
#print axioms QCore.W44CallArgumentFamilyWindow.side_effecting_actual_fails_closed
#print axioms QCore.W44CallArgumentFamilyWindow.sizeof_expr_actual_fails_closed
#print axioms QCore.W44CallArgumentFamilyWindow.untyped_or_union_actual_fails_closed
#print axioms QCore.W44CallArgumentFamilyWindow.excess_chain_actual_fails_closed
#print axioms QCore.W44CallArgumentFamilyWindow.sub_object_destination_fails_closed
#print axioms QCore.W44CallArgumentFamilyWindow.any_unmodeled_actual_fails_closed

-- Non-vacuity witnesses.
#print axioms QCore.W44CallArgumentFamilyWindow.witness_typed_declarator_call_admitted
#print axioms QCore.W44CallArgumentFamilyWindow.witness_pointer_element_admitted
#print axioms QCore.W44CallArgumentFamilyWindow.witness_tail_scalar_access_admitted
#print axioms QCore.W44CallArgumentFamilyWindow.witness_non_pointer_subobject_addr_admitted
#print axioms QCore.W44CallArgumentFamilyWindow.witness_c02p_untracked_borrowed_admitted
#print axioms QCore.W44CallArgumentFamilyWindow.witness_releasing_position_refused
#print axioms QCore.W44CallArgumentFamilyWindow.witness_pointer_member_addr_refused
#print axioms QCore.W44CallArgumentFamilyWindow.witness_sub_object_destination_refused
