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

import QCore.ScalarCallsAdmission
import QCore.Vectors.ScalarCallsAdmissionVectors

-- Card SCALAR-CALLS-TYPE-SOUNDNESS: the budget and measure rules
-- on typed programs. The Rust rules are bound to them by the decision vectors only.

#print axioms QCore.ScalarCallsAdmission.andThen_ok
#print axioms QCore.ScalarCallsAdmission.number_ok
#print axioms QCore.ScalarCallsAdmission.toOption_ok
#print axioms QCore.ScalarCallsAdmission.settle_ok
#print axioms QCore.ScalarCallsAdmission.confined_ok
#print axioms QCore.ScalarCallsAdmission.slot_ok
#print axioms QCore.ScalarCallsAdmission.binary_ok
#print axioms QCore.ScalarCallsAdmission.constant_value
#print axioms QCore.ScalarCallsAdmission.evalArgs_at
#print axioms QCore.ScalarCallsAdmission.runStmt_slot
#print axioms QCore.ScalarCallsAdmission.runStmts_slot
#print axioms QCore.ScalarCallsAdmission.fixed_range
#print axioms QCore.ScalarCallsAdmission.fits_range
#print axioms QCore.ScalarCallsAdmission.arith_checked
#print axioms QCore.ScalarCallsAdmission.checked_completes
#print axioms QCore.ScalarCallsAdmission.divisor_nonzero
#print axioms QCore.ScalarCallsAdmission.invoke_guard
#print axioms QCore.ScalarCallsAdmission.covers_split
#print axioms QCore.ScalarCallsAdmission.argOf_admits
#print axioms QCore.ScalarCallsAdmission.safe_measured
#print axioms QCore.ScalarCallsAdmission.safe_measured_args
#print axioms QCore.ScalarCallsAdmission.guardCall_completes
#print axioms QCore.ScalarCallsAdmission.guarded_calls
#print axioms QCore.ScalarCallsAdmission.propagate_ok
#print axioms QCore.ScalarCallsAdmission.runStmt_expr
#print axioms QCore.ScalarCallsAdmission.guardStmt_completes
#print axioms QCore.ScalarCallsAdmission.runStmts_measured
#print axioms QCore.ScalarCallsAdmission.runBlock_measured
#print axioms QCore.ScalarCallsAdmission.invoke_enter
#print axioms QCore.ScalarCallsAdmission.self_noDepth
#print axioms QCore.ScalarCallsAdmission.least_mem
#print axioms QCore.ScalarCallsAdmission.most_bounds
#print axioms QCore.ScalarCallsAdmission.ownFrames_some
#print axioms QCore.ScalarCallsAdmission.depthOf_noDepth
#print axioms QCore.ScalarCallsAdmission.depthOf_le
#print axioms QCore.ScalarCallsAdmission.measured_noDepth
#print axioms QCore.ScalarCallsAdmission.admitted_library_is_sound
#print axioms QCore.ScalarCallsAdmission.admitted_library_is_total
#print axioms QCore.ScalarCallsAdmission.spread_mono
#print axioms QCore.ScalarCallsAdmission.spread_sound
#print axioms QCore.ScalarCallsAdmission.depthOk_callee
#print axioms QCore.ScalarCallsAdmission.depthOk_succ
#print axioms QCore.ScalarCallsAdmission.recursive_recurs
#print axioms QCore.ScalarCallsAdmission.admitted_run_is_sound
#print axioms QCore.ScalarCallsAdmission.typed_sum_is_measured
#print axioms QCore.ScalarCallsAdmission.uncapped_sum_is_refused
#print axioms QCore.ScalarCallsAdmission.the_measure_rule_is_needed
#print axioms QCore.ScalarCallsAdmission.a_cycle_counts_once

#print axioms QCore.Vectors.ScalarCallsAdmissionVectors.runs_0_vectors_hold
#print axioms QCore.Vectors.ScalarCallsAdmissionVectors.runs_0_vectors_count
#print axioms QCore.Vectors.ScalarCallsAdmissionVectors.guards_0_vectors_hold
#print axioms QCore.Vectors.ScalarCallsAdmissionVectors.guards_0_vectors_count
#print axioms QCore.Vectors.ScalarCallsAdmissionVectors.guards_1_vectors_hold
#print axioms QCore.Vectors.ScalarCallsAdmissionVectors.guards_1_vectors_count
#print axioms QCore.Vectors.ScalarCallsAdmissionVectors.guards_2_vectors_hold
#print axioms QCore.Vectors.ScalarCallsAdmissionVectors.guards_2_vectors_count
#print axioms QCore.Vectors.ScalarCallsAdmissionVectors.guards_3_vectors_hold
#print axioms QCore.Vectors.ScalarCallsAdmissionVectors.guards_3_vectors_count
#print axioms QCore.Vectors.ScalarCallsAdmissionVectors.guards_4_vectors_hold
#print axioms QCore.Vectors.ScalarCallsAdmissionVectors.guards_4_vectors_count
#print axioms QCore.Vectors.ScalarCallsAdmissionVectors.rules_0_vectors_hold
#print axioms QCore.Vectors.ScalarCallsAdmissionVectors.rules_0_vectors_count
#print axioms QCore.Vectors.ScalarCallsAdmissionVectors.rules_1_vectors_hold
#print axioms QCore.Vectors.ScalarCallsAdmissionVectors.rules_1_vectors_count
#print axioms QCore.Vectors.ScalarCallsAdmissionVectors.rules_2_vectors_hold
#print axioms QCore.Vectors.ScalarCallsAdmissionVectors.rules_2_vectors_count
#print axioms QCore.Vectors.ScalarCallsAdmissionVectors.cyclic_0_vectors_hold
#print axioms QCore.Vectors.ScalarCallsAdmissionVectors.cyclic_0_vectors_count
#print axioms QCore.Vectors.ScalarCallsAdmissionVectors.cyclic_1_vectors_hold
#print axioms QCore.Vectors.ScalarCallsAdmissionVectors.cyclic_1_vectors_count
#print axioms QCore.Vectors.ScalarCallsAdmissionVectors.cyclic_2_vectors_hold
#print axioms QCore.Vectors.ScalarCallsAdmissionVectors.cyclic_2_vectors_count
#print axioms QCore.Vectors.ScalarCallsAdmissionVectors.cyclic_3_vectors_hold
#print axioms QCore.Vectors.ScalarCallsAdmissionVectors.cyclic_3_vectors_count
#print axioms QCore.Vectors.ScalarCallsAdmissionVectors.cyclic_4_vectors_hold
#print axioms QCore.Vectors.ScalarCallsAdmissionVectors.cyclic_4_vectors_count
