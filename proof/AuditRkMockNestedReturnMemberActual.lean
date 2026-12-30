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

import QCore.RkMockNestedReturnMemberActual

/-! Audited companion to card `RK-MOCK-NESTED-RETURN-MEMBER-ACTUAL`:
a `Borrowed` member-path actual inside a nested whole-call `return`
(`return outer(inner(mcluster->ops, rko, -1));`) read by rule 10y after the
lexical gate's refusal, with W44's base read/deref and second obligations
before the inner call and every negative control fail-closed. -/

#print axioms QCore.RkMockNestedReturnMemberActual.gate_refusal_consults_nested_return
#print axioms QCore.RkMockNestedReturnMemberActual.nested_refusal_consults_nested_return
#print axioms QCore.RkMockNestedReturnMemberActual.other_refusal_never_consults_nested_return
#print axioms QCore.RkMockNestedReturnMemberActual.admitted_lowering_runs_reads_before_inner_before_outer_before_exit
#print axioms QCore.RkMockNestedReturnMemberActual.non_nested_gate_refusal_keeps_refusal
#print axioms QCore.RkMockNestedReturnMemberActual.other_refusal_keeps_refusal
#print axioms QCore.RkMockNestedReturnMemberActual.uncontracted_outer_keeps_refusal
#print axioms QCore.RkMockNestedReturnMemberActual.uncontracted_inner_keeps_refusal
#print axioms QCore.RkMockNestedReturnMemberActual.w44_refused_inner_actual_keeps_refusal
#print axioms QCore.RkMockNestedReturnMemberActual.reallocated_outer_result_keeps_refusal
#print axioms QCore.RkMockNestedReturnMemberActual.custody_formal_is_never_used_in_inner_call
#print axioms QCore.RkMockNestedReturnMemberActual.released_base_is_refused_and_accused_before_inner_call
#print axioms QCore.RkMockNestedReturnMemberActual.mock_cluster_nested_return_is_admitted
#print axioms QCore.RkMockNestedReturnMemberActual.mock_cluster_nested_return_reads_base_before_calls
