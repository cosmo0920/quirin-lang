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

import QCore.IndirectPointerValueStore

/-! Audited companion to `W43-INDIRECT-POINTER-VALUE-STORE`. -/

-- Verdict lattice helpers.
#print axioms QCore.IndirectPointerValueStore.joinVerdict_safe_safe
#print axioms QCore.IndirectPointerValueStore.joinVerdict_unknown_left
#print axioms QCore.IndirectPointerValueStore.joinVerdict_unknown_right
#print axioms QCore.IndirectPointerValueStore.joinVerdict_unknown_never_safe_left
#print axioms QCore.IndirectPointerValueStore.joinVerdict_unknown_never_safe_right

-- Typed AST route (`pointer_store.rs` / `legacy_pointer_store.rs`).
#print axioms QCore.IndirectPointerValueStore.typedStoreVerdict_safe_iff
#print axioms QCore.IndirectPointerValueStore.address_of_local_refused_typed
#print axioms QCore.IndirectPointerValueStore.formal_pointer_refused_typed
#print axioms QCore.IndirectPointerValueStore.uncontracted_call_refused_typed
#print axioms QCore.IndirectPointerValueStore.tracked_owner_refused_typed
#print axioms QCore.IndirectPointerValueStore.unresolved_owner_refused_typed
#print axioms QCore.IndirectPointerValueStore.local_or_identity_carrying_refused_typed
#print axioms QCore.IndirectPointerValueStore.tracked_old_value_refused_typed

-- Lexical sub-object store route (`legacy_sub_object_store.rs`).
#print axioms QCore.IndirectPointerValueStore.address_of_local_refused_subobject
#print axioms QCore.IndirectPointerValueStore.formal_pointer_refused_subobject
#print axioms QCore.IndirectPointerValueStore.uncontracted_call_refused_subobject
#print axioms QCore.IndirectPointerValueStore.owned_alloc_call_refused_subobject
#print axioms QCore.IndirectPointerValueStore.tracked_local_refused_subobject
#print axioms QCore.IndirectPointerValueStore.tracked_owner_refused_subobject
#print axioms QCore.IndirectPointerValueStore.unresolved_owner_refused_subobject

-- Positive controls and frame preservation.
#print axioms QCore.IndirectPointerValueStore.neutral_null_store_certifies_safe_typed
#print axioms QCore.IndirectPointerValueStore.neutral_string_store_certifies_safe_typed
#print axioms QCore.IndirectPointerValueStore.neutral_null_store_certifies_safe_subobject
#print axioms QCore.IndirectPointerValueStore.neutral_string_store_certifies_safe_subobject
#print axioms QCore.IndirectPointerValueStore.positive_null_and_string_sequence_certifies_safe
#print axioms QCore.IndirectPointerValueStore.admitted_neutral_store_preserves_frame
#print axioms QCore.IndirectPointerValueStore.refused_store_poisons_function_verdict

-- Concrete conformance witness.
#print axioms QCore.IndirectPointerValueStore.concrete_w43_indirect_pointer_value_store_witness
