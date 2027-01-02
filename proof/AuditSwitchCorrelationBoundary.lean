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

import QCore.SwitchCorrelationBoundary

/-! Audited companion to CG20-SWITCH-AND-CORRELATION-PRECISION. -/

#print axioms QCore.SwitchCorrelationBoundary.join_safe_left
#print axioms QCore.SwitchCorrelationBoundary.join_safe_right
#print axioms QCore.SwitchCorrelationBoundary.join_unsafe_left
#print axioms QCore.SwitchCorrelationBoundary.join_unsafe_right
#print axioms QCore.SwitchCorrelationBoundary.join_eq_safe_iff
#print axioms QCore.SwitchCorrelationBoundary.joinAll_eq_safe_iff
#print axioms QCore.SwitchCorrelationBoundary.joinAll_non_safe_of_mem
#print axioms QCore.SwitchCorrelationBoundary.single_balanced_switch_certifies_safe
#print axioms QCore.SwitchCorrelationBoundary.constant_switch_unpruned_leak_not_safe
#print axioms QCore.SwitchCorrelationBoundary.two_switches_cross_case_leak_not_safe
#print axioms QCore.SwitchCorrelationBoundary.two_switches_cross_case_null_release_not_safe
#print axioms QCore.SwitchCorrelationBoundary.declined_correlation_refuses_refinement
#print axioms QCore.SwitchCorrelationBoundary.arithmetic_flag_correlation_not_safe
#print axioms QCore.SwitchCorrelationBoundary.complementary_flag_release_not_safe
#print axioms QCore.SwitchCorrelationBoundary.proved_rule_11qc_guard_certifies_safe
#print axioms QCore.SwitchCorrelationBoundary.two_branch_acquire_safe_only_when_rule_11qc_admits
#print axioms QCore.SwitchCorrelationBoundary.switch_correlation_boundary_soundness
#print axioms QCore.SwitchCorrelationBoundary.concrete_boundary_vectors_hold
