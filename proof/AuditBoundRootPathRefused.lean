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

import QCore.BoundRootPathRefused

/-! Audited companion to CG10-BOUND-ROOT-PATH-REFUSED (gateway rules 11d / 118). -/

-- Monotonicity and stickiness of `unmodeled`.
#print axioms QCore.BoundRootPathRefused.unmodeled_monotone_step
#print axioms QCore.BoundRootPathRefused.unmodeled_monotone_run
#print axioms QCore.BoundRootPathRefused.refusal_event_sets_unmodeled
#print axioms QCore.BoundRootPathRefused.joinPath_preserves_unmodeled

-- Universal fail-closed refusal when `unmodeled = true`.
#print axioms QCore.BoundRootPathRefused.unmodeled_refuses_all_positions

-- Negative controls: all path-refusal scenarios.
#print axioms QCore.BoundRootPathRefused.uncontracted_call_refuses_later_access
#print axioms QCore.BoundRootPathRefused.refused_indirect_write_refuses_later_access
#print axioms QCore.BoundRootPathRefused.unknown_alias_step_refuses_later_access
#print axioms QCore.BoundRootPathRefused.branch_join_with_refused_arm_refuses_later_access
#print axioms QCore.BoundRootPathRefused.rebind_through_refused_expr_refuses_later_access

-- Chain-access refusal on refused paths.
#print axioms QCore.BoundRootPathRefused.path_refused_refuses_absent_chain_root
#print axioms QCore.BoundRootPathRefused.path_refused_refuses_target_free_chain_root

-- Positive controls.
#print axioms QCore.BoundRootPathRefused.clean_borrowed_root_certifies_safe
#print axioms QCore.BoundRootPathRefused.clean_branch_join_certifies_safe

-- Function-level sticky verdict composition.
#print axioms QCore.BoundRootPathRefused.joinVerdict_non_safe_left
#print axioms QCore.BoundRootPathRefused.joinVerdict_non_safe_right
#print axioms QCore.BoundRootPathRefused.foldl_joinVerdict_non_safe
#print axioms QCore.BoundRootPathRefused.functionVerdict_refuses_on_any_refused_path
