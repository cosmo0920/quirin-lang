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

import QCore.UninitConditionAssignment

/-! Card `UNINIT-ARG-CONDITION-ASSIGNMENT`: audit of the condition-assignment
and `for`-init must-initialize walk soundness theorems.

Models `collect_expr_must_assigned`, `discharge_expr_must_assigned`,
`on_edge` (`Some("&&") if truth`), and the `ForStmt` exit join in
`crates/qcore-c-gateway/src/index_extent/source_observations.rs`.
-/

#print axioms QCore.UninitConditionAssignment.eval_monotone
#print axioms QCore.UninitConditionAssignment.mustAssigned_sound
#print axioms QCore.UninitConditionAssignment.onEdgeAssigned_sound
#print axioms QCore.UninitConditionAssignment.afterWalkExpr_sound
#print axioms QCore.UninitConditionAssignment.afterEdge_sound
#print axioms QCore.UninitConditionAssignment.joinState_sound_left
#print axioms QCore.UninitConditionAssignment.joinState_sound_right
#print axioms QCore.UninitConditionAssignment.forExitState_zero_trip_sound
#print axioms QCore.UninitConditionAssignment.forExitState_body_sound
#print axioms QCore.UninitConditionAssignment.if_false_edge_does_not_leak_and_rhs
#print axioms QCore.UninitConditionAssignment.if_post_join_does_not_leak_and_rhs
#print axioms QCore.UninitConditionAssignment.if_post_join_admits_when_both_arms_write
#print axioms QCore.UninitConditionAssignment.or_true_edge_fail_closed
#print axioms QCore.UninitConditionAssignment.or_false_edge_fail_closed
#print axioms QCore.UninitConditionAssignment.negated_inner_and_fail_closed
#print axioms QCore.UninitConditionAssignment.sizeof_assign_fail_closed
#print axioms QCore.UninitConditionAssignment.ternary_branch_fail_closed
#print axioms QCore.UninitConditionAssignment.shape_while_and_assign
#print axioms QCore.UninitConditionAssignment.shape_if_and_cmp_two_assigns
#print axioms QCore.UninitConditionAssignment.for_init_persists_after_zero_trips
#print axioms QCore.UninitConditionAssignment.for_unconditional_cond_persists_after_zero_trips
#print axioms QCore.UninitConditionAssignment.for_and_rhs_not_after_loop
#print axioms QCore.UninitConditionAssignment.for_body_only_not_after_loop
