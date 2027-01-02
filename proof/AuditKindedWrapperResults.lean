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

import QCore.KindedWrapperResults

/-! Audited companion to CG25-KINDED-WRAPPER-RESULTS. -/

#print axioms QCore.KindedWrapperResults.proposeResultAux_non_heap_none
#print axioms QCore.KindedWrapperResults.non_heap_result_not_inferred
#print axioms QCore.KindedWrapperResults.out_mode_non_heap_not_inferred
#print axioms QCore.KindedWrapperResults.result_matches_requires_exact_kind
#print axioms QCore.KindedWrapperResults.nonnull_contract_rejects_null_exit
#print axioms QCore.KindedWrapperResults.nonnull_contract_rejects_nullable_site
#print axioms QCore.KindedWrapperResults.nullable_kinded_contract_accepts_guarded_wrapper
#print axioms QCore.KindedWrapperResults.declared_nullable_checked_matched_nonnull_branch_safe
#print axioms QCore.KindedWrapperResults.declared_nullable_checked_null_branch_safe
#print axioms QCore.KindedWrapperResults.declared_nullable_mismatched_release_is_defect
#print axioms QCore.KindedWrapperResults.declared_nullable_leak_is_defect
#print axioms QCore.KindedWrapperResults.uncontracted_wrapper_release_is_indeterminate
#print axioms QCore.KindedWrapperResults.uncontracted_wrapper_never_safe
#print axioms QCore.KindedWrapperResults.unchecked_nullable_release_stays_indeterminate
#print axioms QCore.KindedWrapperResults.kinded_wrapper_boundary_soundness
#print axioms QCore.KindedWrapperResults.concrete_kinded_wrapper_vectors_hold
