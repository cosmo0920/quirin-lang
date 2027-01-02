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

import QCore.CallbackSpanningRelations

/-! Audited companion to CG24-CALLBACK-SPANNING-RELATIONS (gateway rule 11e). -/

#print axioms QCore.CallbackSpanningRelations.indirect_callback_frame_is_unstated
#print axioms QCore.CallbackSpanningRelations.uncontracted_direct_frame_is_unstated
#print axioms QCore.CallbackSpanningRelations.indirect_callback_withdraws_non_source_extent
#print axioms QCore.CallbackSpanningRelations.uncontracted_direct_withdraws_non_source_extent
#print axioms QCore.CallbackSpanningRelations.lookupPointer_none_of_all_non_source
#print axioms QCore.CallbackSpanningRelations.indirect_callback_with_ptr_arg_never_safe
#print axioms QCore.CallbackSpanningRelations.indirect_callback_with_ptr_arg_is_unknown
#print axioms QCore.CallbackSpanningRelations.indirect_callback_non_source_access_never_safe
#print axioms QCore.CallbackSpanningRelations.uncontracted_direct_non_source_access_never_safe
#print axioms QCore.CallbackSpanningRelations.held_read_only_never_certifies_safe
#print axioms QCore.CallbackSpanningRelations.pure_scalar_call_preserves_source_array
#print axioms QCore.CallbackSpanningRelations.contracted_read_only_preserves_non_source_extent
#print axioms QCore.CallbackSpanningRelations.custody_open_callback_never_safe
#print axioms QCore.CallbackSpanningRelations.custody_open_callback_slot_never_safe
#print axioms QCore.CallbackSpanningRelations.custody_uncontracted_call_never_safe
#print axioms QCore.CallbackSpanningRelations.custody_contracted_borrow_safe
#print axioms QCore.CallbackSpanningRelations.boundary_vectors_hold
