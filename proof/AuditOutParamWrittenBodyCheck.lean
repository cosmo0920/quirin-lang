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

import QCore.OutParamWrittenBodyCheck
import QCore.Vectors.OutParamWrittenBodyCheckVectors

/-! Audited companion to card OUT-PARAM-WRITTEN-BODY-CHECK. -/

#print axioms QCore.OutParamWrittenBodyCheck.empty_returns_fail_closed
#print axioms QCore.OutParamWrittenBodyCheck.any_unwritten_return_withdraws
#print axioms QCore.OutParamWrittenBodyCheck.admitted_body_requires_every_return_path
#print axioms QCore.OutParamWrittenBodyCheck.withdrawn_clause_never_discharges
#print axioms QCore.OutParamWrittenBodyCheck.unwritten_return_path_never_discharges
#print axioms QCore.OutParamWrittenBodyCheck.admitted_defining_unit_requires_all_paths
#print axioms QCore.OutParamWrittenBodyCheck.external_unit_preserves_declaration
#print axioms QCore.OutParamWrittenBodyCheck.admitted_every_path_writer_discharges
#print axioms QCore.OutParamWrittenBodyCheck.body_check_only_weakens_or_preserves
#print axioms QCore.OutParamWrittenBodyCheck.one_branch_write_not_confirmed
#print axioms QCore.OutParamWrittenBodyCheck.both_branches_write_confirmed
#print axioms QCore.OutParamWrittenBodyCheck.withdrawn_callee_delegation_does_not_write
#print axioms QCore.OutParamWrittenBodyCheck.confirmed_callee_delegation_writes
#print axioms QCore.OutParamWrittenBodyCheck.external_callee_delegation_writes
#print axioms QCore.Vectors.OutParamWrittenBodyCheckVectors.written_clause_stands_vectors_hold
#print axioms QCore.Vectors.OutParamWrittenBodyCheckVectors.written_clause_stands_vectors_count
#print axioms QCore.Vectors.OutParamWrittenBodyCheckVectors.written_with_body_check_discharges_vectors_hold
#print axioms QCore.Vectors.OutParamWrittenBodyCheckVectors.written_with_body_check_discharges_vectors_count
