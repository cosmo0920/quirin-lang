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

import QCore.LifecyclePathFeasibility

/-! Audited companion to W47-LIFECYCLE-PATH-FEASIBILITY. -/

#print axioms QCore.LifecyclePathFeasibility.evalGuard_matches_guardArmOf
#print axioms QCore.LifecyclePathFeasibility.armFeasible_sound
#print axioms QCore.LifecyclePathFeasibility.returnsUnknown_never_pruned
#print axioms QCore.LifecyclePathFeasibility.returnsNull_arm_classification
#print axioms QCore.LifecyclePathFeasibility.returnsNonNull_arm_classification
#print axioms QCore.LifecyclePathFeasibility.prunePaths_preserves_feasible
#print axioms QCore.LifecyclePathFeasibility.prunePaths_keeps_unknown
#print axioms QCore.LifecyclePathFeasibility.rebound_disables_pruning
#print axioms QCore.LifecyclePathFeasibility.test_tail_ctx_create_not_var_fallthrough_only_conforming
#print axioms QCore.LifecyclePathFeasibility.test_tail_ctx_create_test_check_fallthrough_only_conforming
#print axioms QCore.LifecyclePathFeasibility.test_tail_ctx_create_null_arm_takes_error_paths
#print axioms QCore.LifecyclePathFeasibility.test_tail_ctx_create_unknown_error_path_preserved
#print axioms QCore.LifecyclePathFeasibility.test_tail_ctx_create_rebound_preserves_all_three
