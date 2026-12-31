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

import QCore.FileScopeRecordScalarStore

/-! Audited companion to K6-FILE-SCOPE-RECORD-SCALAR-STORE. -/

#print axioms QCore.FileScopeRecordScalarStore.admitted_iff_custody_free_static_record_scalar_store
#print axioms QCore.FileScopeRecordScalarStore.a_pointer_hop_is_refused
#print axioms QCore.FileScopeRecordScalarStore.non_static_storage_is_refused
#print axioms QCore.FileScopeRecordScalarStore.a_pointer_or_aggregate_store_is_refused
#print axioms QCore.FileScopeRecordScalarStore.a_scalar_read_is_refused
#print axioms QCore.FileScopeRecordScalarStore.a_union_member_store_is_refused
#print axioms QCore.FileScopeRecordScalarStore.a_volatile_or_atomic_store_is_refused
#print axioms QCore.FileScopeRecordScalarStore.a_tracked_identity_or_descriptor_store_is_refused
#print axioms QCore.FileScopeRecordScalarStore.admitted_store_preserves_resource_frame
#print axioms QCore.FileScopeRecordScalarStore.tracked_identity_never_escapes
#print axioms QCore.FileScopeRecordScalarStore.subexpression_obligations_preserved
