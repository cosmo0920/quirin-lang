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

import QCore.ChainUndeclaredRoot

/-! Audited Lean companion to card **W44-CHAIN-UNDECLARED-ROOT**
(`crates/qcore-c-gateway/src/typed_field_access.rs`,
`crates/qcore-c-gateway/src/indirect_chain_access.rs`). -/

-- Shadowing and declaration readability.
#print axioms QCore.ChainUndeclaredRoot.unreadable_declarations_refuse
#print axioms QCore.ChainUndeclaredRoot.local_shadows_file_scope
#print axioms QCore.ChainUndeclaredRoot.local_non_record_shadows_file_scope_refuses

-- Fail-closed file-scope declaration checks.
#print axioms QCore.ChainUndeclaredRoot.incomplete_file_scope_struct_refuses
#print axioms QCore.ChainUndeclaredRoot.ambiguous_file_scope_struct_refuses
#print axioms QCore.ChainUndeclaredRoot.union_file_scope_record_refuses
#print axioms QCore.ChainUndeclaredRoot.non_record_file_scope_refuses
#print axioms QCore.ChainUndeclaredRoot.selector_mismatch_refuses

-- Publication premise and depth/frame invariants.
#print axioms QCore.ChainUndeclaredRoot.publishes_tracked_pointer_refuses
#print axioms QCore.ChainUndeclaredRoot.stores_tracked_descriptor_refuses
#print axioms QCore.ChainUndeclaredRoot.pointer_valued_member_refuses
#print axioms QCore.ChainUndeclaredRoot.bound_file_scope_root_refuses
#print axioms QCore.ChainUndeclaredRoot.depth_beyond_limit_refuses
#print axioms QCore.ChainUndeclaredRoot.admitted_file_scope_chain_preserves_resources

-- Non-vacuity witnesses.
#print axioms QCore.ChainUndeclaredRoot.witness_file_scope_record_pointer_admitted
#print axioms QCore.ChainUndeclaredRoot.witness_file_scope_record_object_admitted
#print axioms QCore.ChainUndeclaredRoot.witness_file_scope_record_array_admitted
#print axioms QCore.ChainUndeclaredRoot.witness_shadowed_file_scope_refused
