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

import QCore.PrintfNestedInnerCallees

/-! Audited Lean companion to card `W44-PRINTF-NESTED-INNER-CALLEES`.

Proves fail-closed refusal and pre-probe state restoration whenever a variadic
printf-family call contains an uncontracted, indirect, or non-neutral inner
callee (whether as a whole variadic argument or inside a larger scalar
expression), alongside admission and `Safe` certification when the inner callee
is contracted with `resource_return_none()` and borrowed parameters.
-/

#print axioms QCore.PrintfNestedInnerCallees.refused_verdict_unknown
#print axioms QCore.PrintfNestedInnerCallees.refused_never_safe
#print axioms QCore.PrintfNestedInnerCallees.refused_restores_state
#print axioms QCore.PrintfNestedInnerCallees.uncontracted_whole_arg_refused
#print axioms QCore.PrintfNestedInnerCallees.uncontracted_expr_wrapped_refused
#print axioms QCore.PrintfNestedInnerCallees.indirect_inner_callee_refused
#print axioms QCore.PrintfNestedInnerCallees.outer_without_variadic_tail_refused
#print axioms QCore.PrintfNestedInnerCallees.inner_owned_result_refused
#print axioms QCore.PrintfNestedInnerCallees.inner_non_borrowed_param_refused
#print axioms QCore.PrintfNestedInnerCallees.inner_container_effect_refused
#print axioms QCore.PrintfNestedInnerCallees.invalid_wrapper_expr_refused
#print axioms QCore.PrintfNestedInnerCallees.non_commuting_footprints_refused
#print axioms QCore.PrintfNestedInnerCallees.whole_arg_neutral_contracted_admitted_and_safe
#print axioms QCore.PrintfNestedInnerCallees.expr_wrapped_neutral_contracted_admitted_and_safe
#print axioms QCore.PrintfNestedInnerCallees.admitted_with_undischarged_obligations_stays_unknown
#print axioms QCore.PrintfNestedInnerCallees.admitted_requires_contracted_neutral_inner
