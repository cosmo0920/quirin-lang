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

import QCore.SubObjectStoreChain

/-! Audited Lean companion to card **W45-SUB-OBJECT-STORE-CHAIN**
(`crates/qcore-c-gateway/src/legacy_sub_object_store.rs`,
`crates/qcore-c-gateway/src/legacy_classify.rs`). -/

-- Frame preservation and bounded write effect.
#print axioms QCore.SubObjectStoreChain.admitted_store_preserves_resource_frame
#print axioms QCore.SubObjectStoreChain.admitted_store_forgets_only_target_place

-- Fail-closed refusals.
#print axioms QCore.SubObjectStoreChain.depth_beyond_limit_refuses
#print axioms QCore.SubObjectStoreChain.unresolved_root_refuses
#print axioms QCore.SubObjectStoreChain.unguarded_intermediate_pointer_link_refuses
#print axioms QCore.SubObjectStoreChain.local_record_pointer_link_refuses
#print axioms QCore.SubObjectStoreChain.union_intermediate_refuses
#print axioms QCore.SubObjectStoreChain.volatile_intermediate_refuses
#print axioms QCore.SubObjectStoreChain.union_leaf_refuses
#print axioms QCore.SubObjectStoreChain.volatile_leaf_refuses
#print axioms QCore.SubObjectStoreChain.atomic_leaf_refuses
#print axioms QCore.SubObjectStoreChain.non_scalar_leaf_refuses
#print axioms QCore.SubObjectStoreChain.tracked_descriptor_rhs_refuses
#print axioms QCore.SubObjectStoreChain.identity_bearing_rhs_refuses
#print axioms QCore.SubObjectStoreChain.uncontracted_call_rhs_refuses

-- Non-vacuity witnesses.
#print axioms QCore.SubObjectStoreChain.witness_nested_aggregate_admitted
#print axioms QCore.SubObjectStoreChain.witness_mixed_chain_admitted
#print axioms QCore.SubObjectStoreChain.witness_unguarded_link_refused
