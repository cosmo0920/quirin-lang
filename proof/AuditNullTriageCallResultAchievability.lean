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

import QCore.NullTriageCallResultAchievability

/-! Audited Lean companion to card `NULL-TRIAGE-CALL-RESULT-ACHIEVABILITY`.

Proves fail-closed non-`Safe` handling when a nullable pointer dereference is
gated only by an unconstrained (or non-excluding bounded) integer call result
(`rc == 0`, `rc > 0`, `switch (rc)`), alongside positive controls for an
explicit null guard (`if (!p) return 0;`) and a declared range excluding the
branch arm.
-/

#print axioms QCore.NullTriageCallResultAchievability.joinVerdict_eq_safe_iff
#print axioms QCore.NullTriageCallResultAchievability.callResult_undecided_reading_is_inexact
#print axioms QCore.NullTriageCallResultAchievability.callResult_undecided_explore_is_inexact
#print axioms QCore.NullTriageCallResultAchievability.callResult_undecided_never_exact
#print axioms QCore.NullTriageCallResultAchievability.callResult_excluded_true_arm_is_infeasible
#print axioms QCore.NullTriageCallResultAchievability.inexact_reach_is_unresolved
#print axioms QCore.NullTriageCallResultAchievability.unresolved_candidate_never_safe
#print axioms QCore.NullTriageCallResultAchievability.nullable_deref_under_unconstrained_eq_zero_never_safe
#print axioms QCore.NullTriageCallResultAchievability.nullable_deref_under_unconstrained_gt_zero_never_safe
#print axioms QCore.NullTriageCallResultAchievability.nullable_deref_under_bounded_non_excluding_range_never_safe
#print axioms QCore.NullTriageCallResultAchievability.nullable_deref_under_switch_unconstrained_call_never_safe
#print axioms QCore.NullTriageCallResultAchievability.call_result_never_exact_witness
#print axioms QCore.NullTriageCallResultAchievability.explicit_null_guard_before_deref_certifies_safe
#print axioms QCore.NullTriageCallResultAchievability.bound_excluding_call_arm_certifies_safe
