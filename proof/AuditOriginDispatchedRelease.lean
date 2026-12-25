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

import QCore.OriginDispatchedRelease

/-! Audited companion to Card U2 (§C04.25 origin-dispatched destructor). -/

#print axioms QCore.OriginDispatchedRelease.loader_admits_only_unique_heap_pointer
#print axioms QCore.OriginDispatchedRelease.heap_live_discharged_without_leak
#print axioms QCore.OriginDispatchedRelease.heap_double_destroy_is_unsafe
#print axioms QCore.OriginDispatchedRelease.heap_untracked_refuses_fail_closed
#print axioms QCore.OriginDispatchedRelease.stack_local_is_borrow_only
#print axioms QCore.OriginDispatchedRelease.embedded_member_live_owner_is_borrow_only
#print axioms QCore.OriginDispatchedRelease.embedded_member_dead_owner_refuses
#print axioms QCore.OriginDispatchedRelease.unknown_origin_refuses_fail_closed
#print axioms QCore.OriginDispatchedRelease.merged_origin_refuses_fail_closed
#print axioms QCore.OriginDispatchedRelease.null_ptr_respects_nullability
#print axioms QCore.OriginDispatchedRelease.non_heap_origin_preserves_ledger
