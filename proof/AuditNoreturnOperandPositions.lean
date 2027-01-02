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

import QCore.NoreturnOperandPositions

/-! Audited companion to CG21-NORETURN-OPERAND-POSITIONS (gateway rule 11o
statement vs. operand-position no-return calls). -/
#print axioms QCore.NoreturnOperandPositions.outcomeVerdict_safe_iff_leakFree
#print axioms QCore.NoreturnOperandPositions.stmt_path_end_requires_established
#print axioms QCore.NoreturnOperandPositions.stmt_path_end_checks_pre
#print axioms QCore.NoreturnOperandPositions.stmt_path_end_discharges_live_on_halt
#print axioms QCore.NoreturnOperandPositions.stmt_path_end_ignores_dead_tail
#print axioms QCore.NoreturnOperandPositions.stmt_unestablished_refused
#print axioms QCore.NoreturnOperandPositions.unmodeled_operand_refusal_never_safe
#print axioms QCore.NoreturnOperandPositions.decidePos_pathEnd_declared
#print axioms QCore.NoreturnOperandPositions.decidePos_continue_contracted
#print axioms QCore.NoreturnOperandPositions.model_pos_sound
#print axioms QCore.NoreturnOperandPositions.non_safe_never_promoted
#print axioms QCore.NoreturnOperandPositions.keep_continuation_preserves_violations
#print axioms QCore.NoreturnOperandPositions.keep_continuation_implies_settle_safe
#print axioms QCore.NoreturnOperandPositions.operand_continuation_is_strict_overapprox
