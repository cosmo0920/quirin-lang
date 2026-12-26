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
-- and evaluator are bound to them by `scalar_calls_typing.vectors.json` only.

#print axioms QCore.ScalarCallsTyping.isInteger_iff
#print axioms QCore.ScalarCallsTyping.Sound.andThen
#print axioms QCore.ScalarCallsTyping.sound_ok
#print axioms QCore.ScalarCallsTyping.step_sound
#print axioms QCore.ScalarCallsTyping.call_sound
#print axioms QCore.ScalarCallsTyping.number_sound
#print axioms QCore.ScalarCallsTyping.raised_sound
#print axioms QCore.ScalarCallsTyping.bool_is_bool
#print axioms QCore.ScalarCallsTyping.compare_total
#print axioms QCore.ScalarCallsTyping.arithmetic_fault_is_genuine
#print axioms QCore.ScalarCallsTyping.slot_typed
#print axioms QCore.ScalarCallsTyping.frame_push
#print axioms QCore.ScalarCallsTyping.eval_sound
#print axioms QCore.ScalarCallsTyping.evalArgs_sound
#print axioms QCore.ScalarCallsTyping.runBody_sound
#print axioms QCore.ScalarCallsTyping.invoke_sound
#print axioms QCore.ScalarCallsTyping.integerAt_some
#print axioms QCore.ScalarCallsTyping.comparedAt_some
#print axioms QCore.ScalarCallsTyping.elabExpr_sound
#print axioms QCore.ScalarCallsTyping.elabArgs_sound
#print axioms QCore.ScalarCallsTyping.elabBody_sound
#print axioms QCore.ScalarCallsTyping.elabFunction_sound
#print axioms QCore.ScalarCallsTyping.elabFunctions_sound
#print axioms QCore.ScalarCallsTyping.check_sound
#print axioms QCore.ScalarCallsTyping.checked_invocation_is_sound
#print axioms QCore.ScalarCallsTyping.checked_program_is_sound
#print axioms QCore.ScalarCallsTyping.checked_program_is_total
#print axioms QCore.ScalarCallsTyping.decideCase_never_stuck
#print axioms QCore.ScalarCallsTyping.inc_is_accepted_and_returns_42
#print axioms QCore.ScalarCallsTyping.inc_of_the_maximum_raises_overflow
#print axioms QCore.ScalarCallsTyping.untyped_terms_get_stuck
#print axioms QCore.ScalarCallsTyping.recursion_is_outside_the_fragment
#print axioms QCore.ScalarCallsTyping.chain_bound
#print axioms QCore.ScalarCallsTyping.recursion_reaches_the_nesting_bound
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
