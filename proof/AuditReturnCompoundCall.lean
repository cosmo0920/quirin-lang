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

import QCore.ReturnCompoundCall

-- Audit: `QCore.ReturnCompoundCall` theorems must depend only on standard
-- Lean axioms (no `sorryAx`, no custom axioms).

#print axioms QCore.ReturnCompoundCall.every_order_reaches_same_state
#print axioms QCore.ReturnCompoundCall.residual_read_sees_same_state_in_either_order
#print axioms QCore.ReturnCompoundCall.gate_refusal_never_admits_compound_return
#print axioms QCore.ReturnCompoundCall.other_refusal_never_admits_compound_return
#print axioms QCore.ReturnCompoundCall.pointer_result_function_keeps_refusal
#print axioms QCore.ReturnCompoundCall.pointer_typed_expression_keeps_refusal
#print axioms QCore.ReturnCompoundCall.pointer_cast_is_never_admitted
#print axioms QCore.ReturnCompoundCall.uncontracted_callee_is_never_admitted
#print axioms QCore.ReturnCompoundCall.owned_callee_is_never_admitted
#print axioms QCore.ReturnCompoundCall.indirect_callee_is_never_admitted
#print axioms QCore.ReturnCompoundCall.non_borrowed_callee_is_never_admitted
#print axioms QCore.ReturnCompoundCall.pointer_returning_callee_is_never_admitted
#print axioms QCore.ReturnCompoundCall.over_bound_call_count_keeps_refusal
#print axioms QCore.ReturnCompoundCall.over_bound_call_depth_keeps_refusal
#print axioms QCore.ReturnCompoundCall.admitted_return_escapes_nothing
#print axioms QCore.ReturnCompoundCall.admitted_return_obligates_every_base
#print axioms QCore.ReturnCompoundCall.d_len_union_read_is_admitted
#print axioms QCore.ReturnCompoundCall.released_base_accuses_before_exit
