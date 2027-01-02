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

import QCore.StatementExpressionPositions

#print axioms QCore.StatementExpressionPositions.exact_four_admitted_positions
#print axioms QCore.StatementExpressionPositions.exact_five_refused_positions
#print axioms QCore.StatementExpressionPositions.admitted_count_is_four
#print axioms QCore.StatementExpressionPositions.refused_count_is_five
#print axioms QCore.StatementExpressionPositions.admitted_iff_four_positions
#print axioms QCore.StatementExpressionPositions.refused_iff_five_positions
#print axioms QCore.StatementExpressionPositions.position_label_agrees_with_cg07_table
#print axioms QCore.StatementExpressionPositions.non_admitted_always_refuses_fail_closed
#print axioms QCore.StatementExpressionPositions.ternary_arm_refuses
#print axioms QCore.StatementExpressionPositions.call_actual_refuses
#print axioms QCore.StatementExpressionPositions.member_assign_refuses
#print axioms QCore.StatementExpressionPositions.cast_operand_refuses
#print axioms QCore.StatementExpressionPositions.binary_operand_refuses
#print axioms QCore.StatementExpressionPositions.lower_implies_admitted_position
#print axioms QCore.StatementExpressionPositions.admitted_lowers_when_premises_hold
#print axioms QCore.StatementExpressionPositions.discarded_lowers_without_value_premises
#print axioms QCore.StatementExpressionPositions.non_admitted_verdict_is_unknown
#print axioms QCore.StatementExpressionPositions.non_admitted_verdict_never_safe
