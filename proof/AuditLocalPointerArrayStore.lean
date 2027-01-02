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

import QCore.LocalPointerArrayStore

#print axioms QCore.LocalPointerArrayStore.admitted_store_preserves_custody
#print axioms QCore.LocalPointerArrayStore.formal_array_refused
#print axioms QCore.LocalPointerArrayStore.static_or_extern_array_refused
#print axioms QCore.LocalPointerArrayStore.volatile_or_atomic_array_refused
#print axioms QCore.LocalPointerArrayStore.non_scalar_index_refused
#print axioms QCore.LocalPointerArrayStore.tracked_name_refused
#print axioms QCore.LocalPointerArrayStore.unknown_name_refused
#print axioms QCore.LocalPointerArrayStore.owned_call_result_refused
#print axioms QCore.LocalPointerArrayStore.unresolved_member_read_refused
#print axioms QCore.LocalPointerArrayStore.unresolved_ternary_cond_refused
#print axioms QCore.LocalPointerArrayStore.fts_labels_witness
