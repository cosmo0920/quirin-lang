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

import QCore.ContractViewErrorResetEquiv

-- Card `CONTRACT-VIEW-ERROR-RESET-RENAMED-EQUIVALENT`: four-word renaming
-- bijection and load-bearing protected-set equivalence for `cio_error_reset`
-- (`chunkio/error_state.qv` vs `chunkio/error_frame.qv`).

-- Four-word renaming bijection and token-stream lifting.
#print axioms QCore.ContractViewErrorResetEquiv.vocabularies_are_disjoint
#print axioms QCore.ContractViewErrorResetEquiv.renameWord_maps_source_to_target
#print axioms QCore.ContractViewErrorResetEquiv.unrenameWord_maps_target_to_source
#print axioms QCore.ContractViewErrorResetEquiv.unrenameWord_renameWord_of_not_target
#print axioms QCore.ContractViewErrorResetEquiv.renameWord_unrenameWord_of_not_source
#print axioms QCore.ContractViewErrorResetEquiv.four_word_renaming_is_bijection
#print axioms QCore.ContractViewErrorResetEquiv.renameWord_injective_outside_target
#print axioms QCore.ContractViewErrorResetEquiv.unrenameTokens_renameTokens
#print axioms QCore.ContractViewErrorResetEquiv.renameTokens_unrenameTokens

-- Concrete `cio_error_reset` contract token-stream equivalence and distinctness.
#print axioms QCore.ContractViewErrorResetEquiv.error_state_renames_to_error_frame
#print axioms QCore.ContractViewErrorResetEquiv.error_frame_unrenames_to_error_state
#print axioms QCore.ContractViewErrorResetEquiv.error_state_and_error_frame_are_distinct

-- Protected-set equivalence, admissibility of real sets, and non-vacuity.
#print axioms QCore.ContractViewErrorResetEquiv.protectedSetAdmissible_nonempty
#print axioms QCore.ContractViewErrorResetEquiv.evaluators_agree_under_protected_set_condition
#print axioms QCore.ContractViewErrorResetEquiv.error_reset_evaluators_agree
#print axioms QCore.ContractViewErrorResetEquiv.real_protected_sets_are_admissible
#print axioms QCore.ContractViewErrorResetEquiv.canonical_error_reset_write_is_accepted

-- Load-bearing separation and fail-closed refusal controls.
#print axioms QCore.ContractViewErrorResetEquiv.protected_set_covering_error_n_separates_evaluators
#print axioms QCore.ContractViewErrorResetEquiv.protected_set_omitting_lock_separates_evaluators
#print axioms QCore.ContractViewErrorResetEquiv.empty_protected_set_separates_evaluators
#print axioms QCore.ContractViewErrorResetEquiv.empty_writes_rejected_by_both
#print axioms QCore.ContractViewErrorResetEquiv.nonzero_error_n_rejected_by_both
#print axioms QCore.ContractViewErrorResetEquiv.write_to_lock_rejected_by_both

-- `FrameHelperSourceTask::derive` subset discipline.
#print axioms QCore.ContractViewErrorResetEquiv.chunk_flavour_subset_check_iff_lock_protected
