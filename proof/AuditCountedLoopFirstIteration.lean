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

import QCore.CountedLoopFirstIteration

/-! Card `COUNTED-LOOP-CONSTANT-FIRST-ITERATION`: audit of the constant
first-iteration `for`-loop entry rule.

Models `crates/qcore-c-gateway/src/counted_loop_first_iteration.rs` and the
`Statement::For` arm of `crates/qcore-c-gateway/src/legacy_cfg_builder.rs`.
-/

#print axioms QCore.CountedLoopFirstIteration.relOp_flip_eval
#print axioms QCore.CountedLoopFirstIteration.none_type_refused
#print axioms QCore.CountedLoopFirstIteration.narrow_rank_refused
#print axioms QCore.CountedLoopFirstIteration.negative_unsigned_index_refused
#print axioms QCore.CountedLoopFirstIteration.negative_unsigned_literal_refused
#print axioms QCore.CountedLoopFirstIteration.false_entry_condition_refused
#print axioms QCore.CountedLoopFirstIteration.comparisonSafe_preserves_values
#print axioms QCore.CountedLoopFirstIteration.suppressing_zero_iteration_only_removes_paths
#print axioms QCore.CountedLoopFirstIteration.unproven_loop_is_unchanged
#print axioms QCore.CountedLoopFirstIteration.every_positive_iteration_kept
#print axioms QCore.CountedLoopFirstIteration.old_for_admits_zero_iterations
#print axioms QCore.CountedLoopFirstIteration.zero_iteration_excluded_when_guaranteed
#print axioms QCore.CountedLoopFirstIteration.removed_zero_iteration_path_is_real
#print axioms QCore.CountedLoopFirstIteration.guaranteed_entry_has_no_exit_edge
#print axioms QCore.CountedLoopFirstIteration.unproven_entry_keeps_both_successors
#print axioms QCore.CountedLoopFirstIteration.back_edge_always_keeps_exit
#print axioms QCore.CountedLoopFirstIteration.entry_successors_never_grow
#print axioms QCore.CountedLoopFirstIteration.fq27_for_lt_two_guaranteed
#print axioms QCore.CountedLoopFirstIteration.fq27_for_le_one_guaranteed
#print axioms QCore.CountedLoopFirstIteration.fq27_for_false_entry_refused
#print axioms QCore.CountedLoopFirstIteration.fq27_for_unsigned_neg_refused
