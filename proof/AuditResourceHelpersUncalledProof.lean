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

import QCore.ResourceHelpersUncalledProof

/-! Audited companion to card `RESOURCE-HELPERS-UNCALLED-PROOF`. -/

#print axioms QCore.ResourceHelpersUncalledProof.joinVerdict_safe_iff
#print axioms QCore.ResourceHelpersUncalledProof.joinVerdict_non_safe_left
#print axioms QCore.ResourceHelpersUncalledProof.joinVerdict_non_safe_right
#print axioms QCore.ResourceHelpersUncalledProof.unitVerdict_safe_iff
#print axioms QCore.ResourceHelpersUncalledProof.uncalled_defective_helper_poisons_unit
#print axioms QCore.ResourceHelpersUncalledProof.universal_extent_discharge
#print axioms QCore.ResourceHelpersUncalledProof.stepOp_preserves_non_safe
#print axioms QCore.ResourceHelpersUncalledProof.runOps_preserves_non_safe
#print axioms QCore.ResourceHelpersUncalledProof.finalizeHelper_preserves_non_safe
#print axioms QCore.ResourceHelpersUncalledProof.verifyStandalone_independent_of_callers
#print axioms QCore.ResourceHelpersUncalledProof.uncalled_helper_checked_identically_to_called
#print axioms QCore.ResourceHelpersUncalledProof.valid_uncalled_release_helper_is_safe
#print axioms QCore.ResourceHelpersUncalledProof.valid_uncalled_alloc_return_helper_is_safe
#print axioms QCore.ResourceHelpersUncalledProof.uncalled_leaking_helper_is_unsafe
#print axioms QCore.ResourceHelpersUncalledProof.uncalled_local_leak_helper_is_unsafe
#print axioms QCore.ResourceHelpersUncalledProof.uncalled_double_free_helper_is_unsafe
#print axioms QCore.ResourceHelpersUncalledProof.uncalled_borrow_release_helper_is_unsafe
#print axioms QCore.ResourceHelpersUncalledProof.uncalled_borrow_write_helper_is_unsafe
#print axioms QCore.ResourceHelpersUncalledProof.uncalled_borrow_escape_helper_is_unsafe
#print axioms QCore.ResourceHelpersUncalledProof.uncalled_out_of_bounds_helper_is_non_safe
#print axioms QCore.ResourceHelpersUncalledProof.safe_entry_with_leaking_uncalled_helper_is_non_safe
#print axioms QCore.ResourceHelpersUncalledProof.safe_entry_with_double_free_uncalled_helper_is_non_safe
#print axioms QCore.ResourceHelpersUncalledProof.safe_entry_with_valid_uncalled_helper_is_safe
