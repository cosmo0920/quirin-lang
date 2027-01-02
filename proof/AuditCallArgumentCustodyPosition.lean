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

import QCore.CallArgumentCustodyPosition

/-! Audited Lean companion to card W44-CALL-ARGUMENT-CUSTODY-POSITION. -/

#print axioms QCore.CallArgumentCustodyPosition.owned_refuses_every_indirect_actual
#print axioms QCore.CallArgumentCustodyPosition.consumed_refuses_every_indirect_actual
#print axioms QCore.CallArgumentCustodyPosition.released_refuses_every_indirect_actual
#print axioms QCore.CallArgumentCustodyPosition.released_if_heap_refuses_every_indirect_actual
#print axioms QCore.CallArgumentCustodyPosition.out_refuses_every_indirect_actual
#print axioms QCore.CallArgumentCustodyPosition.stored_refuses_every_indirect_actual
#print axioms QCore.CallArgumentCustodyPosition.removed_refuses_every_indirect_actual
#print axioms QCore.CallArgumentCustodyPosition.every_custody_mode_refuses_every_indirect_actual
#print axioms QCore.CallArgumentCustodyPosition.custody_mode_refuses_all_five_indirect_forms
#print axioms QCore.CallArgumentCustodyPosition.only_borrowed_or_variadic_tail_admits_indirect_actual
#print axioms QCore.CallArgumentCustodyPosition.eligibility_agrees_with_call_argument_access
#print axioms QCore.CallArgumentCustodyPosition.beyond_and_uncontracted_refuse_indirect_actual
#print axioms QCore.CallArgumentCustodyPosition.borrowed_and_variadic_tail_are_eligible
#print axioms QCore.CallArgumentCustodyPosition.instantiation_refuses_indirect_at_every_custody_mode
#print axioms QCore.CallArgumentCustodyPosition.instantiation_is_contained_in_position_eligibility
#print axioms QCore.CallArgumentCustodyPosition.all_core_custody_pairs_refused
#print axioms QCore.CallArgumentCustodyPosition.all_custody_pairs_refused_by_both_routes
#print axioms QCore.CallArgumentCustodyPosition.borrowed_and_tail_admit_all_five_forms
