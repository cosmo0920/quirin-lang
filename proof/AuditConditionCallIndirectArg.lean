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

import QCore.ConditionCallIndirectArg

/-! Audited Lean companion to card W44-CONDITION-CALL-INDIRECT-ARGUMENT.

Proves that composing indirect `Borrowed` call actuals (`call_argument_access`)
with the condition-call desugaring (`QCore.ConditionCallDesugar`) lowers
argument-read obligations onto the evaluated condition edge before the call,
refuses uncontracted/held/withdrawn/recursive callees and custody-taking
positions (`Owned`, `Released`, `Out`), rejects unguarded/null/released bases,
and preserves short-circuit edge obligations.
-/

#print axioms QCore.ConditionCallIndirectArg.lowerCall_some_iff
#print axioms QCore.ConditionCallIndirectArg.uncontracted_callee_refused
#print axioms QCore.ConditionCallIndirectArg.held_or_withdrawn_callee_refused
#print axioms QCore.ConditionCallIndirectArg.recursive_local_callee_refused
#print axioms QCore.ConditionCallIndirectArg.custody_result_refused
#print axioms QCore.ConditionCallIndirectArg.owned_actual_refused
#print axioms QCore.ConditionCallIndirectArg.released_actual_refused
#print axioms QCore.ConditionCallIndirectArg.out_actual_refused
#print axioms QCore.ConditionCallIndirectArg.unsupported_actual_refused
#print axioms QCore.ConditionCallIndirectArg.admitted_actual_is_borrowed
#print axioms QCore.ConditionCallIndirectArg.lowered_reads_precede_call
#print axioms QCore.ConditionCallIndirectArg.unguarded_null_base_not_safe
#print axioms QCore.ConditionCallIndirectArg.known_null_base_not_safe
#print axioms QCore.ConditionCallIndirectArg.released_base_not_safe
#print axioms QCore.ConditionCallIndirectArg.all_live_nonnull_bases_safe
#print axioms QCore.ConditionCallIndirectArg.desugared_condition_preserves_c_evaluation
#print axioms QCore.ConditionCallIndirectArg.short_circuit_and_skips_rhs_reads_when_lhs_false
#print axioms QCore.ConditionCallIndirectArg.short_circuit_and_checks_rhs_reads_when_lhs_true
#print axioms QCore.ConditionCallIndirectArg.short_circuit_or_skips_rhs_reads_when_lhs_true
#print axioms QCore.ConditionCallIndirectArg.short_circuit_or_checks_rhs_reads_when_lhs_false
#print axioms QCore.ConditionCallIndirectArg.short_circuit_guarded_and_is_safe
#print axioms QCore.ConditionCallIndirectArg.short_circuit_inverted_guard_is_unsafe
