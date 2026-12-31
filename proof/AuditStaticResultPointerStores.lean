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

import QCore.StaticResultPointerStores
import QCore.Vectors.StaticResultPointerStoresVectors

/-! Audited companion to K3-STATIC-RESULT-POINTER-STORES (gateway rule 10v amended). -/

#print axioms QCore.StaticResultPointerStores.admitted_iff
#print axioms QCore.StaticResultPointerStores.owned_call_refuses
#print axioms QCore.StaticResultPointerStores.derived_call_refuses
#print axioms QCore.StaticResultPointerStores.reallocated_call_refuses
#print axioms QCore.StaticResultPointerStores.other_return_call_refuses
#print axioms QCore.StaticResultPointerStores.effectful_params_call_refuses
#print axioms QCore.StaticResultPointerStores.uncontracted_or_held_call_refuses
#print axioms QCore.StaticResultPointerStores.tracked_owner_refuses
#print axioms QCore.StaticResultPointerStores.unresolved_owner_refuses
#print axioms QCore.StaticResultPointerStores.tracked_old_value_refuses
#print axioms QCore.StaticResultPointerStores.const_dropped_base_refuses
#print axioms QCore.StaticResultPointerStores.frame_preserved
#print axioms QCore.StaticResultPointerStores.no_leak_or_lost_obligation
#print axioms QCore.StaticResultPointerStores.no_alias_introduced
#print axioms QCore.StaticResultPointerStores.non_static_call_store_refuses
#print axioms QCore.Vectors.StaticResultPointerStoresVectors.decision_vectors_hold
