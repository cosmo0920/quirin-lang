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

import QCore.MpackStructResultByValue

/-! Audited companion to `MPACK-STRUCT-RESULT-BY-VALUE`. -/

-- Verdict lattice helpers.
#print axioms QCore.MpackStructResultByValue.joinStatus_safe_left
#print axioms QCore.MpackStructResultByValue.joinStatus_safe_right
#print axioms QCore.MpackStructResultByValue.joinStatus_unknown_never_safe
#print axioms QCore.MpackStructResultByValue.joinStatus_unsafe_never_safe
#print axioms QCore.MpackStructResultByValue.joinStatus_comm
#print axioms QCore.MpackStructResultByValue.joinStatus_idem

-- Loader custody gate on `-> record`.
#print axioms QCore.MpackStructResultByValue.loader_record_admits_only_none
#print axioms QCore.MpackStructResultByValue.loader_record_rejects_owned
#print axioms QCore.MpackStructResultByValue.loader_record_rejects_reallocated
#print axioms QCore.MpackStructResultByValue.loader_record_rejects_derived
#print axioms QCore.MpackStructResultByValue.loader_record_rejects_slotPointee
#print axioms QCore.MpackStructResultByValue.loader_record_rejects_nonHeapKind

-- Declared-ABI comparison for struct-by-value returns.
#print axioms QCore.MpackStructResultByValue.struct_by_value_never_agrees_with_scalar
#print axioms QCore.MpackStructResultByValue.struct_by_value_never_agrees_with_pointer
#print axioms QCore.MpackStructResultByValue.struct_by_value_never_agrees_with_unit
#print axioms QCore.MpackStructResultByValue.custody_free_struct_mismatched_decl_is_return_type_disagreement
#print axioms QCore.MpackStructResultByValue.pointer_bearing_struct_always_unreadable
#print axioms QCore.MpackStructResultByValue.incomplete_struct_always_unreadable
#print axioms QCore.MpackStructResultByValue.custody_free_struct_agrees_iff_record
#print axioms QCore.MpackStructResultByValue.out_pointer_scalar_control_agrees
#print axioms QCore.MpackStructResultByValue.out_pointer_unit_control_agrees

-- End-to-end fail-closed call and caller verdicts.
#print axioms QCore.MpackStructResultByValue.undeclared_struct_by_value_fails_closed
#print axioms QCore.MpackStructResultByValue.undeclared_struct_by_value_caller_never_safe
#print axioms QCore.MpackStructResultByValue.mismatched_v1_decl_on_struct_by_value_fails_closed
#print axioms QCore.MpackStructResultByValue.mismatched_v1_decl_on_struct_by_value_caller_never_safe
#print axioms QCore.MpackStructResultByValue.pointer_bearing_struct_by_value_always_unknown
#print axioms QCore.MpackStructResultByValue.incomplete_struct_by_value_always_unknown
#print axioms QCore.MpackStructResultByValue.custody_free_struct_by_value_safe_iff_record_none
#print axioms QCore.MpackStructResultByValue.out_pointer_scalar_positive_control_safe
#print axioms QCore.MpackStructResultByValue.out_pointer_unit_positive_control_safe
#print axioms QCore.MpackStructResultByValue.balanced_local_alloc_with_out_pointer_safe
#print axioms QCore.MpackStructResultByValue.leaked_local_alloc_with_out_pointer_unsafe

-- Concrete conformance witness.
#print axioms QCore.MpackStructResultByValue.concrete_mpack_struct_result_by_value_witness
