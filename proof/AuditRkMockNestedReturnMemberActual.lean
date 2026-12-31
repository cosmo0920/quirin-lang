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

-- Audit: `QCore.RkMockNestedReturnMemberActual` theorems must depend only on
-- standard Lean axioms (no `sorryAx`, no custom axioms).

#print axioms QCore.RkMockNestedReturnMemberActual.gate_refusal_never_admits_scalar_data_return
#print axioms QCore.RkMockNestedReturnMemberActual.other_refusal_never_consults_nested_return
#print axioms QCore.RkMockNestedReturnMemberActual.non_nested_gate_refusal_keeps_refusal
#print axioms QCore.RkMockNestedReturnMemberActual.uncontracted_outer_keeps_refusal
#print axioms QCore.RkMockNestedReturnMemberActual.uncontracted_inner_keeps_refusal
#print axioms QCore.RkMockNestedReturnMemberActual.w44_refused_inner_actual_keeps_refusal
#print axioms QCore.RkMockNestedReturnMemberActual.reallocated_outer_result_keeps_refusal
#print axioms QCore.RkMockNestedReturnMemberActual.custody_formal_is_never_used_in_inner_call
#print axioms QCore.RkMockNestedReturnMemberActual.admitted_lowering_runs_reads_before_inner_before_outer_before_exit
#print axioms QCore.RkMockNestedReturnMemberActual.inner_used_base_is_obligated_before_inner_call
#print axioms QCore.RkMockNestedReturnMemberActual.released_base_is_refused_and_accused_before_inner_call
#print axioms QCore.RkMockNestedReturnMemberActual.null_base_is_refused_before_inner_call
