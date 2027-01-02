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

import QCore.CollectionArraysUnresolved

/-! Audited companion to `W44-COLLECTION-ARRAYS-STILL-UNRESOLVED`. -/

-- Verdict lattice helpers.
#print axioms QCore.CollectionArraysUnresolved.joinStatus_safe_left
#print axioms QCore.CollectionArraysUnresolved.joinStatus_safe_right
#print axioms QCore.CollectionArraysUnresolved.joinStatus_unknown_never_safe
#print axioms QCore.CollectionArraysUnresolved.joinStatus_unsafe_never_safe

-- Owner resolution gate theorems.
#print axioms QCore.CollectionArraysUnresolved.unguardedNullable_does_not_resolve
#print axioms QCore.CollectionArraysUnresolved.callerOwnedFormal_does_not_resolve
#print axioms QCore.CollectionArraysUnresolved.unmodeledBase_does_not_resolve
#print axioms QCore.CollectionArraysUnresolved.resolvedHeapOwned_resolves

-- Fail-closed negative control theorems.
#print axioms QCore.CollectionArraysUnresolved.unmodeled_element_op_is_unknown
#print axioms QCore.CollectionArraysUnresolved.unmodeled_element_op_never_safe
#print axioms QCore.CollectionArraysUnresolved.unresolved_owner_element_op_is_unknown
#print axioms QCore.CollectionArraysUnresolved.unguarded_nullable_element_op_never_safe
#print axioms QCore.CollectionArraysUnresolved.live_element_outer_only_free_is_unsafe
#print axioms QCore.CollectionArraysUnresolved.live_element_outer_only_free_never_safe
#print axioms QCore.CollectionArraysUnresolved.live_element_outer_leaked_is_unsafe
#print axioms QCore.CollectionArraysUnresolved.empty_array_leaked_is_unsafe
#print axioms QCore.CollectionArraysUnresolved.empty_array_leaked_never_safe
#print axioms QCore.CollectionArraysUnresolved.live_element_returned_without_discharge_never_safe

-- Positive control theorems.
#print axioms QCore.CollectionArraysUnresolved.empty_resolved_array_freed_certifies_safe
#print axioms QCore.CollectionArraysUnresolved.empty_nullable_array_freed_certifies_safe
#print axioms QCore.CollectionArraysUnresolved.clean_prefix_empty_array_freed_certifies_safe

-- Concrete conformance witness.
#print axioms QCore.CollectionArraysUnresolved.concrete_collection_arrays_unresolved_witness
