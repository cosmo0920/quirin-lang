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

import QCore.CollectionContractVocabulary

/-! Audited companion to `W43-COLLECTION-CONTRACT-VOCABULARY`. -/

-- Verdict lattice helpers.
#print axioms QCore.CollectionContractVocabulary.joinStatus_safe_left
#print axioms QCore.CollectionContractVocabulary.joinStatus_safe_right
#print axioms QCore.CollectionContractVocabulary.joinStatus_unknown_never_safe
#print axioms QCore.CollectionContractVocabulary.joinStatus_unsafe_never_safe
#print axioms QCore.CollectionContractVocabulary.joinStatus_safe_unknown
#print axioms QCore.CollectionContractVocabulary.joinStatus_safe_unsafe

-- Vocabulary v1 summary publication boundary theorems.
#print axioms QCore.CollectionContractVocabulary.collection_helper_publishes_no_summary
#print axioms QCore.CollectionContractVocabulary.flatSingleAllocator_publishes_returnOwnedFlat
#print axioms QCore.CollectionContractVocabulary.flatSingleReleaseWrapper_publishes_releaseFlat
#print axioms QCore.CollectionContractVocabulary.filledCollectionBuilder_publishes_no_summary
#print axioms QCore.CollectionContractVocabulary.formalElementOnlyDestroyer_publishes_no_summary
#print axioms QCore.CollectionContractVocabulary.formalElementAndArrayDestroyer_publishes_no_summary
#print axioms QCore.CollectionContractVocabulary.externalUncontractedDestroyer_publishes_no_summary

-- Fail-closed negative control theorems.
#print axioms QCore.CollectionContractVocabulary.collection_helper_call_is_unknown
#print axioms QCore.CollectionContractVocabulary.collection_helper_call_never_safe
#print axioms QCore.CollectionContractVocabulary.formal_array_direct_destroy_loop_is_unknown
#print axioms QCore.CollectionContractVocabulary.formal_array_direct_destroy_loop_never_safe
#print axioms QCore.CollectionContractVocabulary.outer_array_freed_with_live_elements_is_unsafe
#print axioms QCore.CollectionContractVocabulary.outer_array_freed_with_live_elements_never_safe
#print axioms QCore.CollectionContractVocabulary.outer_array_freed_with_unknown_ranges_is_unknown
#print axioms QCore.CollectionContractVocabulary.outer_array_freed_with_unknown_ranges_never_safe

-- Positive control theorems.
#print axioms QCore.CollectionContractVocabulary.flat_single_direct_lifecycle_certifies_safe
#print axioms QCore.CollectionContractVocabulary.flat_single_via_release_wrapper_certifies_safe
#print axioms QCore.CollectionContractVocabulary.clean_prefix_flat_single_direct_certifies_safe
#print axioms QCore.CollectionContractVocabulary.clean_prefix_flat_single_wrapper_certifies_safe

-- Concrete conformance witness.
#print axioms QCore.CollectionContractVocabulary.concrete_collection_contract_vocabulary_witness
