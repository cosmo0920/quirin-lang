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

import QCore.QrOwnedRecordAcrossCall

/-! Audited companion to card `W48-QR-OWNED-RECORD-ACROSS-CALL`. -/

#print axioms QCore.QrOwnedRecordAcrossCall.hasOwnedBytes_iff_ownedLeafCount_pos
#print axioms QCore.QrOwnedRecordAcrossCall.hasOwnedBytesList_iff_ownedLeafCountList_pos
#print axioms QCore.QrOwnedRecordAcrossCall.mem_hasOwnedBytes_imp_list
#print axioms QCore.QrOwnedRecordAcrossCall.owned_record_never_crosses_call_argument
#print axioms QCore.QrOwnedRecordAcrossCall.owned_record_never_crosses_call_return
#print axioms QCore.QrOwnedRecordAcrossCall.owned_record_across_call_never_safe
#print axioms QCore.QrOwnedRecordAcrossCall.nested_owned_record_refused_on_scalar_calls
#print axioms QCore.QrOwnedRecordAcrossCall.scalar_calls_admitted_implies_zero_owned_leaves
#print axioms QCore.QrOwnedRecordAcrossCall.resource_calls_refuses_every_record
#print axioms QCore.QrOwnedRecordAcrossCall.no_silent_duplication_across_admitted_calls
#print axioms QCore.QrOwnedRecordAcrossCall.plain_scalar_record_crosses_scalar_call
#print axioms QCore.QrOwnedRecordAcrossCall.local_owned_record_admitted_on_buffer_route
#print axioms QCore.QrOwnedRecordAcrossCall.concrete_vectors_hold
