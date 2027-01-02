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

import QCore.CalleeDestructorSummary

/-! Audited companion to `W44-CALLEE-DESTRUCTOR-SUMMARY`. -/

-- Verdict lattice helpers.
#print axioms QCore.CalleeDestructorSummary.joinStatus_safe_left
#print axioms QCore.CalleeDestructorSummary.joinStatus_safe_right
#print axioms QCore.CalleeDestructorSummary.joinStatus_unknown_never_safe
#print axioms QCore.CalleeDestructorSummary.joinStatus_safe_unknown

-- Body modeling and exit-disposition helpers.
#print axioms QCore.CalleeDestructorSummary.bodyFullyModeled_false_of_unmodeled
#print axioms QCore.CalleeDestructorSummary.exitMatchesReleased_live_false
#print axioms QCore.CalleeDestructorSummary.exitMatchesReleased_released_true
#print axioms QCore.CalleeDestructorSummary.exitMatchesReleased_absent_true
#print axioms QCore.CalleeDestructorSummary.exitMatchesReleased_absent_nonnull_false

-- Fail-closed refusal soundness theorems.
#print axioms QCore.CalleeDestructorSummary.unmodeled_construct_refuses_summary
#print axioms QCore.CalleeDestructorSummary.unmodeled_construct_keeps_caller_non_safe
#print axioms QCore.CalleeDestructorSummary.unmodeled_construct_clean_caller_is_unknown
#print axioms QCore.CalleeDestructorSummary.uncontracted_call_refuses_summary
#print axioms QCore.CalleeDestructorSummary.inline_asm_refuses_summary
#print axioms QCore.CalleeDestructorSummary.unsupported_construct_refuses_summary
#print axioms QCore.CalleeDestructorSummary.non_safe_body_refuses_summary
#print axioms QCore.CalleeDestructorSummary.diagnostics_refuse_summary
#print axioms QCore.CalleeDestructorSummary.no_reachable_exit_refuses_summary
#print axioms QCore.CalleeDestructorSummary.conditional_skip_refuses_summary

-- Positive admission theorems.
#print axioms QCore.CalleeDestructorSummary.clean_unconditional_destructor_admitted
#print axioms QCore.CalleeDestructorSummary.clean_null_guarded_destructor_admitted

-- Concrete negative and positive control theorems.
#print axioms QCore.CalleeDestructorSummary.uncontracted_call_destructor_stays_unknown
#print axioms QCore.CalleeDestructorSummary.inline_asm_destructor_stays_unknown
#print axioms QCore.CalleeDestructorSummary.unsupported_construct_destructor_stays_unknown
#print axioms QCore.CalleeDestructorSummary.conditional_skip_destructor_stays_unknown
#print axioms QCore.CalleeDestructorSummary.clean_static_destructor_certifies_safe
#print axioms QCore.CalleeDestructorSummary.clean_null_guarded_destructor_certifies_safe

-- Concrete conformance witness.
#print axioms QCore.CalleeDestructorSummary.concrete_callee_destructor_summary_witness
