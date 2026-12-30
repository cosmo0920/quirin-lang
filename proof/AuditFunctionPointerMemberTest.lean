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

import QCore.FunctionPointerMemberTest
#print axioms QCore.FunctionPointerMemberTest.qualified_member_is_unclassified
#print axioms QCore.FunctionPointerMemberTest.union_member_is_unclassified
#print axioms QCore.FunctionPointerMemberTest.incomplete_record_is_unclassified
#print axioms QCore.FunctionPointerMemberTest.function_pointer_not_borrowable
#print axioms QCore.FunctionPointerMemberTest.admits_iff
#print axioms QCore.FunctionPointerMemberTest.qualified_never_admits
#print axioms QCore.FunctionPointerMemberTest.indirect_call_refused
#print axioms QCore.FunctionPointerMemberTest.assignment_refused
#print axioms QCore.FunctionPointerMemberTest.return_refused
#print axioms QCore.FunctionPointerMemberTest.call_argument_refused
#print axioms QCore.FunctionPointerMemberTest.non_null_test_shape_refused
#print axioms QCore.FunctionPointerMemberTest.transfer_is_identity
#print axioms QCore.FunctionPointerMemberTest.branch_refines_no_edge
#print axioms QCore.FunctionPointerMemberTest.unchecked_nullable_base_fails
#print axioms QCore.FunctionPointerMemberTest.released_base_fails
#print axioms QCore.FunctionPointerMemberTest.short_circuit_and_discharges_nullable_base
#print axioms QCore.FunctionPointerMemberTest.short_circuit_and_never_revives_released_base
#print axioms QCore.FunctionPointerMemberTest.dot_access_has_no_base_obligation
