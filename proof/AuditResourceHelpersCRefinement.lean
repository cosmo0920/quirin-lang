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

import QCore.ResourceHelpersCRefinement

/-! Audited companion to RESOURCE-HELPERS-C-REFINEMENT: simulation and
refinement between the formal `qcore_core::resource_calls` IR semantics and the
C11 call/move/borrow/lend/drop/allocation-failure discipline emitted by
`qcore_core::resource_calls_c_emit`. -/

#print axioms QCore.ResourceHelpersCRefinement.arg_match_implies_c_abi_compatible
#print axioms QCore.ResourceHelpersCRefinement.read_loan_emits_const_pointer_and_refuses_write
#print axioms QCore.ResourceHelpersCRefinement.write_loan_emits_mut_pointer_and_permits_write
#print axioms QCore.ResourceHelpersCRefinement.owned_refinement_conserves_custody
#print axioms QCore.ResourceHelpersCRefinement.acquire_success_simulates
#print axioms QCore.ResourceHelpersCRefinement.acquire_failure_exits_86_with_zero_leaks
#print axioms QCore.ResourceHelpersCRefinement.transitive_alloc_failure_exits_86_with_zero_leaks
#print axioms QCore.ResourceHelpersCRefinement.retained_caller_owner_refuses_allocating_callee
#print axioms QCore.ResourceHelpersCRefinement.move_transfer_simulates_and_conserves_custody
#print axioms QCore.ResourceHelpersCRefinement.borrow_transfer_simulates
#print axioms QCore.ResourceHelpersCRefinement.lend_transfer_simulates
#print axioms QCore.ResourceHelpersCRefinement.drop_simulates_and_poisons
#print axioms QCore.ResourceHelpersCRefinement.drop_refuses_loans_and_stale_slots
#print axioms QCore.ResourceHelpersCRefinement.checked_load_never_traps
#print axioms QCore.ResourceHelpersCRefinement.checked_store_never_traps
#print axioms QCore.ResourceHelpersCRefinement.checked_extent_fits_int32
#print axioms QCore.ResourceHelpersCRefinement.checked_normal_return_zero_leaks
#print axioms QCore.ResourceHelpersCRefinement.entry_main_wrapper_matches
#print axioms QCore.ResourceHelpersCRefinement.unverified_ir_refuses_emission
#print axioms QCore.ResourceHelpersCRefinement.out_of_profile_ir_refuses_emission
#print axioms QCore.ResourceHelpersCRefinement.checked_ir_c_refinement_sound
