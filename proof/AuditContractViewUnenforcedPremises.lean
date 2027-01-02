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

import QCore.ContractViewUnenforcedPremises

-- Card `CONTRACT-VIEW-UNENFORCED-PREMISES`: premise-parameterized view
-- entailment and fail-closed premise accounting for resource-v1 projections.

-- 1. General parameterized entailment and fail-closed premise accounting guard.
#print axioms QCore.ContractViewUnenforcedPremises.guarded_entailment_holds_under_unenforced_premises
#print axioms QCore.ContractViewUnenforcedPremises.dropping_unenforced_premise_breaks_entailment
#print axioms QCore.ContractViewUnenforcedPremises.no_unenforced_premise_is_silently_discharged
#print axioms QCore.ContractViewUnenforcedPremises.pin_mismatch_is_refused
#print axioms QCore.ContractViewUnenforcedPremises.coverage_premise_without_finding_is_refused
#print axioms QCore.ContractViewUnenforcedPremises.exact_pin_without_coverage_is_accepted
#print axioms QCore.ContractViewUnenforcedPremises.exact_pin_with_finding_is_accepted

-- 2. Fluent Bit allocators: positive parameterized entailments, non-vacuity, and counterexamples.
#print axioms QCore.ContractViewUnenforcedPremises.malloc_detailed_entails_owned_nullable_under_profile
#print axioms QCore.ContractViewUnenforcedPremises.calloc_detailed_entails_owned_nullable_under_profile
#print axioms QCore.ContractViewUnenforcedPremises.free_detailed_entails_released_nullable_under_profile
#print axioms QCore.ContractViewUnenforcedPremises.realloc_detailed_entails_views_under_premises
#print axioms QCore.ContractViewUnenforcedPremises.realloc_detailed_contract_is_nonvacuous
#print axioms QCore.ContractViewUnenforcedPremises.malloc_entailment_fails_without_ordinary_profile
#print axioms QCore.ContractViewUnenforcedPremises.calloc_entailment_fails_without_ordinary_profile
#print axioms QCore.ContractViewUnenforcedPremises.free_entailment_fails_without_ordinary_profile
#print axioms QCore.ContractViewUnenforcedPremises.realloc_entailment_fails_without_ordinary_profile
#print axioms QCore.ContractViewUnenforcedPremises.realloc_entailment_fails_without_positive_size

-- 3. ChunkIO language destructor (`#r024`, `#r025`, `#r023`).
#print axioms QCore.ContractViewUnenforcedPremises.chunk_destructor_entails_released_under_all_entry_premises
#print axioms QCore.ContractViewUnenforcedPremises.chunk_destructor_fails_without_r024_live
#print axioms QCore.ContractViewUnenforcedPremises.chunk_destructor_fails_without_r025_not_busy
#print axioms QCore.ContractViewUnenforcedPremises.chunk_destructor_fails_without_r023_no_task_or_route_custody

-- 4. ChunkIO memory close (all 10 unenforced premises in `MEMORY_CLOSE_ASSUMED`).
#print axioms QCore.ContractViewUnenforcedPremises.memory_close_entails_released_under_all_ten_premises
#print axioms QCore.ContractViewUnenforcedPremises.memory_close_fails_when_any_unenforced_premise_dropped

-- 5. Cascading destructors (`cio_destroy`, `cio_stream_destroy`, `cfl_arena_destroy`).
#print axioms QCore.ContractViewUnenforcedPremises.context_destructor_entails_discharged_under_entry_premises
#print axioms QCore.ContractViewUnenforcedPremises.context_destructor_fails_without_r060_live
#print axioms QCore.ContractViewUnenforcedPremises.context_destructor_fails_without_r192_obligations_discharged
#print axioms QCore.ContractViewUnenforcedPremises.stream_destructor_entails_discharged_under_entry_premise
#print axioms QCore.ContractViewUnenforcedPremises.stream_destructor_fails_without_r177_live
#print axioms QCore.ContractViewUnenforcedPremises.arena_destructor_entails_discharged_under_entry_premise
#print axioms QCore.ContractViewUnenforcedPremises.arena_destructor_fails_without_r004_live
