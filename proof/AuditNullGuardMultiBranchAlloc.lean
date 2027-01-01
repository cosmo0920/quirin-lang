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

import QCore.NullGuardMultiBranchAlloc

/-! Audited companion to card `FP-PLUG-NULL-GUARD-MULTI-BRANCH-ALLOC`:
non-escaping `&` forms (member address, element address through pointer, and
borrowed `resource_slot_moved` actual) preserve `tie_names` so disjoint fresh
allocations settle on `var == NULL`, while escaping `&`, overwritten live
sites (TP D-6), non-null leaks, and the `UnknownAlias` refusal stay intact. -/

#print axioms QCore.NullGuardMultiBranchAlloc.member_address_non_escaping
#print axioms QCore.NullGuardMultiBranchAlloc.element_address_non_escaping
#print axioms QCore.NullGuardMultiBranchAlloc.borrowed_slot_move_non_escaping
#print axioms QCore.NullGuardMultiBranchAlloc.escaping_address_excludes_tie
#print axioms QCore.NullGuardMultiBranchAlloc.escaping_address_settles_nothing
#print axioms QCore.NullGuardMultiBranchAlloc.multi_branch_fresh_settled
#print axioms QCore.NullGuardMultiBranchAlloc.multi_branch_null_edge_owes_nothing
#print axioms QCore.NullGuardMultiBranchAlloc.overwritten_live_site_not_settled
#print axioms QCore.NullGuardMultiBranchAlloc.tp_d6_overwritten_leak_survives
#print axioms QCore.NullGuardMultiBranchAlloc.non_null_edge_never_settles
#print axioms QCore.NullGuardMultiBranchAlloc.non_null_leak_survives_join
#print axioms QCore.NullGuardMultiBranchAlloc.null_guard_multi_branch_is_never_safe
