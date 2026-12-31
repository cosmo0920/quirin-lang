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

import QCore.ScalarCallsTyping
import QCore.Vectors.ScalarCallsTypingVectors

-- Card SCALAR-CALLS-TYPE-SOUNDNESS: type soundness of a fragment of
-- `source.scalar-calls.v1`, for the Lean checker and evaluator. The Rust checker
-- and evaluator are bound to them by the decision vectors only.

#print axioms QCore.ScalarCallsTyping.permitsMut_admitted
#print axioms QCore.ScalarCallsTyping.Sound.andThen
#print axioms QCore.ScalarCallsTyping.Sound.after
#print axioms QCore.ScalarCallsTyping.sound_ok
#print axioms QCore.ScalarCallsTyping.step_sound
#print axioms QCore.ScalarCallsTyping.call_sound
#print axioms QCore.ScalarCallsTyping.number_sound
#print axioms QCore.ScalarCallsTyping.settle_sound
#print axioms QCore.ScalarCallsTyping.confined_sound
#print axioms QCore.ScalarCallsTyping.confined_self
#print axioms QCore.ScalarCallsTyping.bool_is_bool
#print axioms QCore.ScalarCallsTyping.arithmetic_fault_is_genuine
#print axioms QCore.ScalarCallsTyping.joinAll_mono
#print axioms QCore.ScalarCallsTyping.leavesAt_mono
#print axioms QCore.ScalarCallsTyping.record_layout
#print axioms QCore.ScalarCallsTyping.fieldAt_spec
#print axioms QCore.ScalarCallsTyping.locate_spec
#print axioms QCore.ScalarCallsTyping.fitsAll_length
#print axioms QCore.ScalarCallsTyping.fitsAll_append
#print axioms QCore.ScalarCallsTyping.fitsAll_split
#print axioms QCore.ScalarCallsTyping.fitsAll_get
#print axioms QCore.ScalarCallsTyping.fitsAll_set
#print axioms QCore.ScalarCallsTyping.record_is
#print axioms QCore.ScalarCallsTyping.scalar_is
#print axioms QCore.ScalarCallsTyping.extract_typed
#print axioms QCore.ScalarCallsTyping.write_typed
#print axioms QCore.ScalarCallsTyping.construct_typed
#print axioms QCore.ScalarCallsTyping.slot_typed
#print axioms QCore.ScalarCallsTyping.frame_push
#print axioms QCore.ScalarCallsTyping.frame_set
#print axioms QCore.ScalarCallsTyping.eval_sound
#print axioms QCore.ScalarCallsTyping.evalArgs_sound
#print axioms QCore.ScalarCallsTyping.lineOf_total
#print axioms QCore.ScalarCallsTyping.Permitted.compares
#print axioms QCore.ScalarCallsTyping.runStmts_sound
#print axioms QCore.ScalarCallsTyping.Permitted.split
#print axioms QCore.ScalarCallsTyping.runBlock_sound
#print axioms QCore.ScalarCallsTyping.rowsOk_sound
#print axioms QCore.ScalarCallsTyping.cmpOk_sound
#print axioms QCore.ScalarCallsTyping.RowDerived.enter
#print axioms QCore.ScalarCallsTyping.invoke_sound
#print axioms QCore.ScalarCallsTyping.Adds.after
#print axioms QCore.ScalarCallsTyping.Adds.andThen
#print axioms QCore.ScalarCallsTyping.adds_none
#print axioms QCore.ScalarCallsTyping.adds_line
#print axioms QCore.ScalarCallsTyping.adds_ok
#print axioms QCore.ScalarCallsTyping.adds_step
#print axioms QCore.ScalarCallsTyping.adds_call
#print axioms QCore.ScalarCallsTyping.adds_number
#print axioms QCore.ScalarCallsTyping.adds_settle
#print axioms QCore.ScalarCallsTyping.adds_confined
#print axioms QCore.ScalarCallsTyping.eval_adds
#print axioms QCore.ScalarCallsTyping.evalArgs_adds
#print axioms QCore.ScalarCallsTyping.runStmt_adds
#print axioms QCore.ScalarCallsTyping.runStmts_adds
#print axioms QCore.ScalarCallsTyping.adds_handle
#print axioms QCore.ScalarCallsTyping.runBlock_adds
#print axioms QCore.ScalarCallsTyping.invoke_adds
#print axioms QCore.ScalarCallsTyping.printed_admits
#print axioms QCore.ScalarCallsTyping.run_output
#print axioms QCore.ScalarCallsTyping.Adds.quiet
#print axioms QCore.ScalarCallsTyping.run_quiet
#print axioms QCore.ScalarCallsTyping.NoDepth.andThen
#print axioms QCore.ScalarCallsTyping.noDepth_ok
#print axioms QCore.ScalarCallsTyping.noDepth_step
#print axioms QCore.ScalarCallsTyping.noDepth_call
#print axioms QCore.ScalarCallsTyping.noDepth_number
#print axioms QCore.ScalarCallsTyping.noDepth_settle
#print axioms QCore.ScalarCallsTyping.noDepth_confined
#print axioms QCore.ScalarCallsTyping.safe_of_calls
#print axioms QCore.ScalarCallsTyping.safe_args_of_calls
#print axioms QCore.ScalarCallsTyping.eval_noDepth
#print axioms QCore.ScalarCallsTyping.evalArgs_noDepth
#print axioms QCore.ScalarCallsTyping.runStmt_noDepth
#print axioms QCore.ScalarCallsTyping.runStmts_noDepth
#print axioms QCore.ScalarCallsTyping.noDepth_handle
#print axioms QCore.ScalarCallsTyping.runBlock_noDepth
#print axioms QCore.ScalarCallsTyping.invoke_noDepth
#print axioms QCore.ScalarCallsTyping.numericAt_some
#print axioms QCore.ScalarCallsTyping.comparedAt_some
#print axioms QCore.ScalarCallsTyping.floatAt_some
#print axioms QCore.ScalarCallsTyping.fieldPath_some
#print axioms QCore.ScalarCallsTyping.inOrder_typed
#print axioms QCore.ScalarCallsTyping.elabExpr_sound
#print axioms QCore.ScalarCallsTyping.elabArgs_sound
#print axioms QCore.ScalarCallsTyping.elabFields_sound
#print axioms QCore.ScalarCallsTyping.elabStmts_sound
#print axioms QCore.ScalarCallsTyping.elabBlock_sound
#print axioms QCore.ScalarCallsTyping.elabFunction_sound
#print axioms QCore.ScalarCallsTyping.elabFunctions_sound
#print axioms QCore.ScalarCallsTyping.recordsOk_sound
#print axioms QCore.ScalarCallsTyping.check_sound
#print axioms QCore.ScalarCallsTyping.checked_run_is_sound
#print axioms QCore.ScalarCallsTyping.checked_program_is_sound
#print axioms QCore.ScalarCallsTyping.checked_program_is_total
#print axioms QCore.ScalarCallsTyping.undeclared_error_cannot_escape
#print axioms QCore.ScalarCallsTyping.elabFunctions_rows
#print axioms QCore.ScalarCallsTyping.check_rows
#print axioms QCore.ScalarCallsTyping.undeclared_output_cannot_happen
#print axioms QCore.ScalarCallsTyping.undeclared_comparison_cannot_happen
#print axioms QCore.ScalarCallsTyping.decideIn_never_stuck
#print axioms QCore.ScalarCallsTyping.decideCase_never_stuck
#print axioms QCore.ScalarCallsTyping.inc_is_accepted_and_returns_42
#print axioms QCore.ScalarCallsTyping.inc_of_the_maximum_faults
#print axioms QCore.ScalarCallsTyping.raised_errors_travel
#print axioms QCore.ScalarCallsTyping.throwing_records_travel
#print axioms QCore.ScalarCallsTyping.records_are_values
#print axioms QCore.ScalarCallsTyping.untyped_terms_get_stuck
#print axioms QCore.ScalarCallsTyping.a_forbidden_write_gets_stuck
#print axioms QCore.ScalarCallsTyping.recursion_reaches_the_nesting_bound
#print axioms QCore.ScalarCallsTyping.chain_bound
#print axioms QCore.ScalarCallsTyping.defective_programs_are_refused
#print axioms QCore.ScalarCallsTyping.bounds_stop_the_run

#print axioms QCore.Vectors.ScalarCallsTypingVectors.short_0_vectors_hold
#print axioms QCore.Vectors.ScalarCallsTypingVectors.short_0_vectors_count
#print axioms QCore.Vectors.ScalarCallsTypingVectors.short_1_vectors_hold
#print axioms QCore.Vectors.ScalarCallsTypingVectors.short_1_vectors_count
#print axioms QCore.Vectors.ScalarCallsTypingVectors.short_2_vectors_hold
#print axioms QCore.Vectors.ScalarCallsTypingVectors.short_2_vectors_count
#print axioms QCore.Vectors.ScalarCallsTypingVectors.short_3_vectors_hold
#print axioms QCore.Vectors.ScalarCallsTypingVectors.short_3_vectors_count
#print axioms QCore.Vectors.ScalarCallsTypingVectors.short_4_vectors_hold
#print axioms QCore.Vectors.ScalarCallsTypingVectors.short_4_vectors_count
#print axioms QCore.Vectors.ScalarCallsTypingVectors.short_5_vectors_hold
#print axioms QCore.Vectors.ScalarCallsTypingVectors.short_5_vectors_count
#print axioms QCore.Vectors.ScalarCallsTypingVectors.short_6_vectors_hold
#print axioms QCore.Vectors.ScalarCallsTypingVectors.short_6_vectors_count
#print axioms QCore.Vectors.ScalarCallsTypingVectors.short_7_vectors_hold
#print axioms QCore.Vectors.ScalarCallsTypingVectors.short_7_vectors_count
#print axioms QCore.Vectors.ScalarCallsTypingVectors.short_8_vectors_hold
#print axioms QCore.Vectors.ScalarCallsTypingVectors.short_8_vectors_count
#print axioms QCore.Vectors.ScalarCallsTypingVectors.short_9_vectors_hold
#print axioms QCore.Vectors.ScalarCallsTypingVectors.short_9_vectors_count
#print axioms QCore.Vectors.ScalarCallsTypingVectors.operations_0_vectors_hold
#print axioms QCore.Vectors.ScalarCallsTypingVectors.operations_0_vectors_count
#print axioms QCore.Vectors.ScalarCallsTypingVectors.operations_1_vectors_hold
#print axioms QCore.Vectors.ScalarCallsTypingVectors.operations_1_vectors_count
#print axioms QCore.Vectors.ScalarCallsTypingVectors.conversions_0_vectors_hold
#print axioms QCore.Vectors.ScalarCallsTypingVectors.conversions_0_vectors_count
#print axioms QCore.Vectors.ScalarCallsTypingVectors.conversions_1_vectors_hold
#print axioms QCore.Vectors.ScalarCallsTypingVectors.conversions_1_vectors_count
#print axioms QCore.Vectors.ScalarCallsTypingVectors.random_0_vectors_hold
#print axioms QCore.Vectors.ScalarCallsTypingVectors.random_0_vectors_count
#print axioms QCore.Vectors.ScalarCallsTypingVectors.random_1_vectors_hold
#print axioms QCore.Vectors.ScalarCallsTypingVectors.random_1_vectors_count
#print axioms QCore.Vectors.ScalarCallsTypingVectors.random_2_vectors_hold
#print axioms QCore.Vectors.ScalarCallsTypingVectors.random_2_vectors_count
#print axioms QCore.Vectors.ScalarCallsTypingVectors.random_3_vectors_hold
#print axioms QCore.Vectors.ScalarCallsTypingVectors.random_3_vectors_count
#print axioms QCore.Vectors.ScalarCallsTypingVectors.edited_0_vectors_hold
#print axioms QCore.Vectors.ScalarCallsTypingVectors.edited_0_vectors_count
#print axioms QCore.Vectors.ScalarCallsTypingVectors.edited_1_vectors_hold
#print axioms QCore.Vectors.ScalarCallsTypingVectors.edited_1_vectors_count
#print axioms QCore.Vectors.ScalarCallsTypingVectors.edited_2_vectors_hold
#print axioms QCore.Vectors.ScalarCallsTypingVectors.edited_2_vectors_count
#print axioms QCore.Vectors.ScalarCallsTypingVectors.edited_3_vectors_hold
#print axioms QCore.Vectors.ScalarCallsTypingVectors.edited_3_vectors_count
#print axioms QCore.Vectors.ScalarCallsTypingVectors.named_0_vectors_hold
#print axioms QCore.Vectors.ScalarCallsTypingVectors.named_0_vectors_count
#print axioms QCore.Vectors.ScalarCallsTypingVectors.named_1_vectors_hold
#print axioms QCore.Vectors.ScalarCallsTypingVectors.named_1_vectors_count
