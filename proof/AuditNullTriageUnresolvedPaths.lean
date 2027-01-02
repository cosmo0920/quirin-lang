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

import QCore.NullTriageUnresolvedPaths

/-! Audited Lean companion to card `NULL-TRIAGE-UNRESOLVED-PATHS`.

Verifies the 3-way null-dereference triage discipline with zero `sorry` and
zero project axioms:
- proved infeasible -> `Safe`
- validated reachable witness -> `Unsafe`
- unresolved (inexact reach or incomplete search) -> `Unknown` (fail-closed)
-/

#print axioms QCore.NullTriageUnresolvedPaths.joinVerdict_eq_safe_iff
#print axioms QCore.NullTriageUnresolvedPaths.inexact_arm_never_exact
#print axioms QCore.NullTriageUnresolvedPaths.conclude_finding_iff
#print axioms QCore.NullTriageUnresolvedPaths.conclude_infeasible_iff
#print axioms QCore.NullTriageUnresolvedPaths.conclude_unresolved_iff
#print axioms QCore.NullTriageUnresolvedPaths.conclude_unresolved_of_inexact_reach
#print axioms QCore.NullTriageUnresolvedPaths.conclude_unresolved_of_incomplete
#print axioms QCore.NullTriageUnresolvedPaths.removesCandidate_eq_true_iff
#print axioms QCore.NullTriageUnresolvedPaths.infeasible_certifies_safe
#print axioms QCore.NullTriageUnresolvedPaths.validated_finding_yields_unsafe
#print axioms QCore.NullTriageUnresolvedPaths.unresolved_stays_unknown
#print axioms QCore.NullTriageUnresolvedPaths.unresolved_never_safe
#print axioms QCore.NullTriageUnresolvedPaths.unresolved_never_unsafe
#print axioms QCore.NullTriageUnresolvedPaths.indeterminate_stays_unknown
#print axioms QCore.NullTriageUnresolvedPaths.triage_three_way_partition
#print axioms QCore.NullTriageUnresolvedPaths.functionVerdict_all_infeasible_is_safe
#print axioms QCore.NullTriageUnresolvedPaths.functionVerdict_with_finding_is_unsafe
#print axioms QCore.NullTriageUnresolvedPaths.functionVerdict_unresolved_never_safe
#print axioms QCore.NullTriageUnresolvedPaths.functionVerdict_unresolved_without_finding_is_unknown
#print axioms QCore.NullTriageUnresolvedPaths.twoPhase_inexact_reach_stays_unknown
#print axioms QCore.NullTriageUnresolvedPaths.twoPhase_incomplete_stays_unknown
#print axioms QCore.NullTriageUnresolvedPaths.correlated_condition_after_call_stays_unknown
#print axioms QCore.NullTriageUnresolvedPaths.loop_iteration_bound_stays_unknown
#print axioms QCore.NullTriageUnresolvedPaths.complete_inexact_exploration_infeasible_certifies_safe
#print axioms QCore.NullTriageUnresolvedPaths.exact_null_witness_yields_unsafe
