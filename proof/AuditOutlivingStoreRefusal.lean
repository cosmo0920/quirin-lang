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

import QCore.OutlivingStoreRefusal
import QCore.Vectors.OutlivingStoreRefusalVectors

/-! Audited companion to gateway rule 10 (`QCore.OutlivingStoreRefusal`). -/

#print axioms QCore.OutlivingStoreRefusal.static_local_is_destination
#print axioms QCore.OutlivingStoreRefusal.block_scope_extern_is_destination
#print axioms QCore.OutlivingStoreRefusal.unshadowed_file_scope_is_destination
#print axioms QCore.OutlivingStoreRefusal.shadowed_nonstatic_is_not_destination
#print axioms QCore.OutlivingStoreRefusal.non_static_non_file_is_not_destination
#print axioms QCore.OutlivingStoreRefusal.non_outliving_admitted
#print axioms QCore.OutlivingStoreRefusal.acquire_into_outliving_refused
#print axioms QCore.OutlivingStoreRefusal.custody_call_into_outliving_refused
#print axioms QCore.OutlivingStoreRefusal.non_custody_call_admitted
#print axioms QCore.OutlivingStoreRefusal.tracked_nonscalar_into_outliving_refused
#print axioms QCore.OutlivingStoreRefusal.tracked_descriptor_scalar_into_outliving_refused
#print axioms QCore.OutlivingStoreRefusal.untracked_alias_admitted
#print axioms QCore.OutlivingStoreRefusal.clear_null_admitted
#print axioms QCore.OutlivingStoreRefusal.opaque_value_admitted
#print axioms QCore.OutlivingStoreRefusal.out_param_into_outliving_refused
#print axioms QCore.OutlivingStoreRefusal.non_out_or_local_admitted
#print axioms QCore.OutlivingStoreRefusal.refusal_never_safe
#print axioms QCore.OutlivingStoreRefusal.refusal_retires_leak

#print axioms QCore.Vectors.OutlivingStoreRefusalVectors.destination_classification_vectors_hold
#print axioms QCore.Vectors.OutlivingStoreRefusalVectors.destination_classification_vectors_count
#print axioms QCore.Vectors.OutlivingStoreRefusalVectors.direct_store_decision_vectors_hold
#print axioms QCore.Vectors.OutlivingStoreRefusalVectors.direct_store_decision_vectors_count
#print axioms QCore.Vectors.OutlivingStoreRefusalVectors.out_param_decision_vectors_hold
#print axioms QCore.Vectors.OutlivingStoreRefusalVectors.out_param_decision_vectors_count
