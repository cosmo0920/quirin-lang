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

import QCore.AggregatePointerCopyBoundary

/-! Audited companion to card `CG14-POINTER-BEARING-COPIES-AND-INITIAL-ALIASES`
(gateway rule 11f). -/

-- Properties of `joinCls`.
#print axioms QCore.AggregatePointerCopyBoundary.joinCls_unread_dominates
#print axioms QCore.AggregatePointerCopyBoundary.joinCls_not_unread_of_forall
#print axioms QCore.AggregatePointerCopyBoundary.joinCls_pointer_bearing_of_mem
#print axioms QCore.AggregatePointerCopyBoundary.joinCls_custody_free_of_all
#print axioms QCore.AggregatePointerCopyBoundary.joinCls_eq_pointer_or_unread_of_mem

-- Recursive field-type classification soundness.
#print axioms QCore.AggregatePointerCopyBoundary.classifyFields_eq_map
#print axioms QCore.AggregatePointerCopyBoundary.classify_unread_of_hasUnread
#print axioms QCore.AggregatePointerCopyBoundary.classifyFields_unread_mem
#print axioms QCore.AggregatePointerCopyBoundary.classify_pointer_or_unread_of_hasPointer
#print axioms QCore.AggregatePointerCopyBoundary.classifyFields_pointer_mem
#print axioms QCore.AggregatePointerCopyBoundary.classify_not_unread_of_no_unread
#print axioms QCore.AggregatePointerCopyBoundary.classifyFields_not_unread
#print axioms QCore.AggregatePointerCopyBoundary.classify_pure_scalar
#print axioms QCore.AggregatePointerCopyBoundary.classifyFields_pure_scalar

-- Whole-record copy boundary (direct/nested pointer members, unread, pure scalar).
#print axioms QCore.AggregatePointerCopyBoundary.record_with_pointer_member_refuses_copy
#print axioms QCore.AggregatePointerCopyBoundary.direct_pointer_member_refuses_as_pointer_members
#print axioms QCore.AggregatePointerCopyBoundary.nested_pointer_member_refuses_copy
#print axioms QCore.AggregatePointerCopyBoundary.unread_member_refuses_copy_fail_closed
#print axioms QCore.AggregatePointerCopyBoundary.pure_scalar_record_is_custody_free
#print axioms QCore.AggregatePointerCopyBoundary.pure_scalar_record_copy_admitted

-- Braced initializer tree boundary and identity-carrying leaves.
#print axioms QCore.AggregatePointerCopyBoundary.init_admitted_iff_all_leaves_admitted
#print axioms QCore.AggregatePointerCopyBoundary.allAdmitted_iff_listLeaves_admitted
#print axioms QCore.AggregatePointerCopyBoundary.identity_carrying_leaf_refuses_init
#print axioms QCore.AggregatePointerCopyBoundary.named_identity_leaves_refuse
#print axioms QCore.AggregatePointerCopyBoundary.zero_and_scalar_init_admitted
#print axioms QCore.AggregatePointerCopyBoundary.admitted_init_tree_holds_no_identity
#print axioms QCore.AggregatePointerCopyBoundary.exists_refused_leaf_of_not_all
#print axioms QCore.AggregatePointerCopyBoundary.refused_init_tree_may_carry_identity

-- Combined soundness boundary.
#print axioms QCore.AggregatePointerCopyBoundary.copy_and_initializer_boundary_soundness
