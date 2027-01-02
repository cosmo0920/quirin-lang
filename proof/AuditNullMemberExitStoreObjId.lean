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

import QCore.NullMemberExitStoreObjId

/-! Audited companion to `NULL-MEMBER-EXIT-STORE-OBJECT-IDENTITY`. -/

-- Verdict lattice helpers.
#print axioms QCore.NullMemberExitStoreObjId.joinStatus_safe_left
#print axioms QCore.NullMemberExitStoreObjId.joinStatus_unknown_never_safe
#print axioms QCore.NullMemberExitStoreObjId.joinStatus_unsafe_never_safe

-- Object-identity and exit-store heap semantics.
#print axioms QCore.NullMemberExitStoreObjId.exit_store_to_distinct_object_preserves
#print axioms QCore.NullMemberExitStoreObjId.unproved_exit_store_may_nullify_target
#print axioms QCore.NullMemberExitStoreObjId.exit_store_breaks_scoped_read
#print axioms QCore.NullMemberExitStoreObjId.exit_store_withdraws_stable_declaration
#print axioms QCore.NullMemberExitStoreObjId.persist_after_unproved_exit_is_none
#print axioms QCore.NullMemberExitStoreObjId.unproved_obj_id_never_keeps_across_exit

-- Custody discharge on member reset.
#print axioms QCore.NullMemberExitStoreObjId.exit_store_over_live_owned_never_safe
#print axioms QCore.NullMemberExitStoreObjId.exit_store_over_unknown_custody_never_safe
#print axioms QCore.NullMemberExitStoreObjId.exit_store_after_free_is_safe
#print axioms QCore.NullMemberExitStoreObjId.exit_store_of_empty_slot_is_safe

-- Null-guard discipline on member dereference.
#print axioms QCore.NullMemberExitStoreObjId.unguarded_deref_after_exit_store_never_safe
#print axioms QCore.NullMemberExitStoreObjId.unguarded_deref_after_call_without_stability_never_safe
#print axioms QCore.NullMemberExitStoreObjId.unguarded_deref_of_maybe_null_never_safe
#print axioms QCore.NullMemberExitStoreObjId.guarded_deref_after_potential_reset_is_safe
#print axioms QCore.NullMemberExitStoreObjId.removing_stability_never_admits_more

-- Combined boundary and concrete conformance witness.
#print axioms QCore.NullMemberExitStoreObjId.combined_undischarged_exit_never_safe
#print axioms QCore.NullMemberExitStoreObjId.concrete_null_member_exit_store_obj_id_witness
