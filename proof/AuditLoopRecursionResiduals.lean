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

import QCore.LoopRecursionResiduals

/-! Card **CG27-LOOP-RECURSION-RESIDUALS**: audit of the fail-closed
conformance boundary for loop back-edges, backward `goto`, and unguarded
direct recursion across Route T and Route G, plus the acyclic
`do { ... } while (0)` positive control. -/

-- Route T residual boundary.
#print axioms QCore.LoopRecursionResiduals.acyclicAdmission_valid
#print axioms QCore.LoopRecursionResiduals.while_loop_always_refused
#print axioms QCore.LoopRecursionResiduals.general_for_loop_always_refused
#print axioms QCore.LoopRecursionResiduals.nonzero_do_while_always_refused
#print axioms QCore.LoopRecursionResiduals.backward_goto_always_refused
#print axioms QCore.LoopRecursionResiduals.direct_self_recursion_always_refused
#print axioms QCore.LoopRecursionResiduals.all_back_edges_never_admitted
#print axioms QCore.LoopRecursionResiduals.do_while_zero_admitted
#print axioms QCore.LoopRecursionResiduals.non_recursive_call_admitted
#print axioms QCore.LoopRecursionResiduals.forward_goto_admitted_under_acyclic
#print axioms QCore.LoopRecursionResiduals.forward_goto_refused_under_legacy

-- Route G loop and recursion custody boundary.
#print axioms QCore.LoopRecursionResiduals.routeG_leaking_while_loop_is_unsafe
#print axioms QCore.LoopRecursionResiduals.routeG_leaking_while_loop_never_safe
#print axioms QCore.LoopRecursionResiduals.routeG_unsettled_while_loop_never_safe
#print axioms QCore.LoopRecursionResiduals.routeG_unranked_recursion_is_unknown
#print axioms QCore.LoopRecursionResiduals.routeG_nondecreasing_recursion_is_unknown
#print axioms QCore.LoopRecursionResiduals.routeG_unguarded_recursion_never_safe
#print axioms QCore.LoopRecursionResiduals.routeG_do_while_zero_balanced_safe
#print axioms QCore.LoopRecursionResiduals.routeG_do_while_zero_unreleased_unsafe
