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

import QCore.UnresolvedOwnerPointerStores

/-! Audited companion to CG11-UNRESOLVED-OWNER-POINTER-STORES (gateway rule 10v / 11d). -/

-- Case (a): tracked q_alloc() owner.
#print axioms QCore.UnresolvedOwnerPointerStores.tracked_alloc_owner_is_tracked
#print axioms QCore.UnresolvedOwnerPointerStores.tracked_alloc_owner_refuses_identity_free_store

-- Case (b): freed owner.
#print axioms QCore.UnresolvedOwnerPointerStores.freed_owner_fails_root_resolution
#print axioms QCore.UnresolvedOwnerPointerStores.freed_owner_refuses_identity_free_store

-- Case (c): pointer loaded through struct S **pp.
#print axioms QCore.UnresolvedOwnerPointerStores.double_pointer_load_refuses_bound_untracked_premise
#print axioms QCore.UnresolvedOwnerPointerStores.double_pointer_load_fails_root_resolution
#print axioms QCore.UnresolvedOwnerPointerStores.double_pointer_load_refuses_identity_free_store

-- Case (d): branch-joined owner between formal and q_alloc().
#print axioms QCore.UnresolvedOwnerPointerStores.branch_joined_formal_and_alloc_fails_root_resolution
#print axioms QCore.UnresolvedOwnerPointerStores.branch_joined_owner_refuses_identity_free_store

-- Derived pointer arithmetic (s->name = s->name + 1) on non-untracked owners.
#print axioms QCore.UnresolvedOwnerPointerStores.derived_store_refuses_non_untracked_owner

-- Unified 4-class fail-closed refusal theorem.
#print axioms QCore.UnresolvedOwnerPointerStores.all_four_unresolved_owner_classes_never_safe

-- Positive control: resolved untracked formal.
#print axioms QCore.UnresolvedOwnerPointerStores.resolved_untracked_formal_admits_identity_free_stores

-- Function-level sticky fail-closed composition.
#print axioms QCore.UnresolvedOwnerPointerStores.joinVerdict_non_safe_left
#print axioms QCore.UnresolvedOwnerPointerStores.joinVerdict_non_safe_right
#print axioms QCore.UnresolvedOwnerPointerStores.foldl_joinVerdict_non_safe
#print axioms QCore.UnresolvedOwnerPointerStores.functionVerdict_refuses_on_any_unresolved_owner
