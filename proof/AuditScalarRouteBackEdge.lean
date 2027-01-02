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

import QCore.ScalarRouteBackEdge

/-! Card `SCALAR-ROUTE-BACK-EDGE-UNDEFENDED`: audit of
`QCore.ScalarRouteBackEdge`.

Verifies that every theorem in `QCore.ScalarRouteBackEdge` is placeholder-free
and introduces no project axioms.
-/

#print axioms QCore.ScalarRouteBackEdge.the_exit_edge_is_still_never_removed
#print axioms QCore.ScalarRouteBackEdge.an_unproved_body_edge_is_never_removed
#print axioms QCore.ScalarRouteBackEdge.propagation_only_grows
#print axioms QCore.ScalarRouteBackEdge.a_branch_is_unchanged
#print axioms QCore.ScalarRouteBackEdge.a_proved_invariant_body_edge_is_unchanged
#print axioms QCore.ScalarRouteBackEdge.exit_only_reach_implies_reach
#print axioms QCore.ScalarRouteBackEdge.no_diagnostic_is_withdrawn
#print axioms QCore.ScalarRouteBackEdge.the_rule_never_promotes_to_safe
#print axioms QCore.ScalarRouteBackEdge.the_exit_only_rule_drops_the_body_edge
#print axioms QCore.ScalarRouteBackEdge.the_new_rule_keeps_the_body_edge
#print axioms QCore.ScalarRouteBackEdge.the_witness_agrees_on_the_exit_edge
#print axioms QCore.ScalarRouteBackEdge.the_invariant_body_edge_stays_pruned
#print axioms QCore.ScalarRouteBackEdge.volatile_forces_body_retention
#print axioms QCore.ScalarRouteBackEdge.body_mutation_forces_body_retention
#print axioms QCore.ScalarRouteBackEdge.spared_write_forces_body_retention
#print axioms QCore.ScalarRouteBackEdge.body_invariant_iff_all_three_clear
#print axioms QCore.ScalarRouteBackEdge.retention_covers_unproved_bodies
#print axioms QCore.ScalarRouteBackEdge.an_admitted_body_keeps_null
#print axioms QCore.ScalarRouteBackEdge.a_clearing_body_never_takes_the_non_null_edge
#print axioms QCore.ScalarRouteBackEdge.a_clear_is_refused_on_the_null_edge
#print axioms QCore.ScalarRouteBackEdge.any_other_write_is_refused
#print axioms QCore.ScalarRouteBackEdge.the_null_edge_needs_an_exact_body
