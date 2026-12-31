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

import QCore.EscapedBoundPremise

/-! Audited companion to W45-FB-MEASURE-ESCAPED-BOUND-PREMISE (non-retaining out-parameter premise for escaped loop bounds, gateway rule 44). -/

#print axioms QCore.EscapedBoundPremise.execOp_non_retaining_preserves_retained
#print axioms QCore.EscapedBoundPremise.non_retaining_preserves_unreachability
#print axioms QCore.EscapedBoundPremise.unreachable_bound_invariant_step
#print axioms QCore.EscapedBoundPremise.unreachable_bound_invariant_all_iterations
#print axioms QCore.EscapedBoundPremise.escaped_bound_run_bounded
#print axioms QCore.EscapedBoundPremise.retaining_callee_makes_bound_reachable
#print axioms QCore.EscapedBoundPremise.bumpRetained_is_body_step
#print axioms QCore.EscapedBoundPremise.iterBump_retained
#print axioms QCore.EscapedBoundPremise.iterBump_mem_of_retained
#print axioms QCore.EscapedBoundPremise.retaining_callee_allows_nontermination
#print axioms QCore.EscapedBoundPremise.address_taken_in_loop_allows_nontermination
#print axioms QCore.EscapedBoundPremise.an_admitted_escaped_bound_meets_the_premises
#print axioms QCore.EscapedBoundPremise.a_retaining_callee_is_refused
#print axioms QCore.EscapedBoundPremise.an_address_taken_in_loop_is_refused
#print axioms QCore.EscapedBoundPremise.a_non_direct_escape_is_refused
#print axioms QCore.EscapedBoundPremise.a_written_escaped_bound_is_refused
#print axioms QCore.EscapedBoundPremise.an_opaque_control_caller_is_refused
#print axioms QCore.EscapedBoundPremise.escaped_bound_decide_vectors_hold
