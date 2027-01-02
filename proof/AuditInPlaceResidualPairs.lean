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

import QCore.InPlaceResidualPairs

/-! Audited companion to CG25-IN-PLACE-RESIDUAL-PAIRS. -/

#print axioms QCore.InPlaceResidualPairs.transferR_diagnostics_grow
#print axioms QCore.InPlaceResidualPairs.runR_keeps_diagnostics
#print axioms QCore.InPlaceResidualPairs.all_declared_run_equals_runC
#print axioms QCore.InPlaceResidualPairs.undeclared_init_emits_unknown
#print axioms QCore.InPlaceResidualPairs.undeclared_destroy_emits_unknown
#print axioms QCore.InPlaceResidualPairs.undeclared_step_in_program_emits_unknown
#print axioms QCore.InPlaceResidualPairs.undeclared_init_never_safe
#print axioms QCore.InPlaceResidualPairs.undeclared_destroy_never_safe
#print axioms QCore.InPlaceResidualPairs.safe_verdict_contains_no_undeclared_step
#print axioms QCore.InPlaceResidualPairs.safety_issue_classifies_defect
#print axioms QCore.InPlaceResidualPairs.declared_mismatched_destroy_emits_defect
#print axioms QCore.InPlaceResidualPairs.declared_double_destroy_emits_defect
#print axioms QCore.InPlaceResidualPairs.undeclared_pair_is_indeterminate
#print axioms QCore.InPlaceResidualPairs.declared_init_with_undeclared_destroy_is_never_safe
#print axioms QCore.InPlaceResidualPairs.declared_missing_destroy_leaks_and_is_defect
#print axioms QCore.InPlaceResidualPairs.declared_double_destroy_is_defect
#print axioms QCore.InPlaceResidualPairs.declared_mismatched_destroy_is_defect
#print axioms QCore.InPlaceResidualPairs.declared_unheld_init_is_never_safe
#print axioms QCore.InPlaceResidualPairs.declared_untested_destroy_is_never_safe
#print axioms QCore.InPlaceResidualPairs.declared_balanced_pair_success_path_is_safe
#print axioms QCore.InPlaceResidualPairs.declared_balanced_pair_failure_path_is_safe
