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

import QCore.W47LoopOwnerUntypedSites

/-! Audited companion to `W47-LOOP-OWNER-UNTYPED-SITES`. -/

-- Four-value verdict lattice.
#print axioms QCore.W47LoopOwnerUntypedSites.joinStatus_safe_left
#print axioms QCore.W47LoopOwnerUntypedSites.joinStatus_unknown_never_safe
#print axioms QCore.W47LoopOwnerUntypedSites.joinStatus_unknown_left_never_safe

-- Untyped and empty-set fallback for dispatches, stores, and field values.
#print axioms QCore.W47LoopOwnerUntypedSites.resolveDispatchTyping_none_untyped
#print axioms QCore.W47LoopOwnerUntypedSites.resolveDispatchTyping_empty_untyped
#print axioms QCore.W47LoopOwnerUntypedSites.resolveDispatchTyping_unmatched_wins
#print axioms QCore.W47LoopOwnerUntypedSites.resolveStoreKeys_none_has_any
#print axioms QCore.W47LoopOwnerUntypedSites.resolveStoreKeys_empty_has_any
#print axioms QCore.W47LoopOwnerUntypedSites.resolveStoreKeys_unmatched_has_any
#print axioms QCore.W47LoopOwnerUntypedSites.vtableReaches_untyped_reaches_all
#print axioms QCore.W47LoopOwnerUntypedSites.vtableReaches_untyped_store_reached_by_any_typed_dispatch
#print axioms QCore.W47LoopOwnerUntypedSites.vtableReaches_typed_same_record_reaches
#print axioms QCore.W47LoopOwnerUntypedSites.vtableReaches_typed_disjoint_record_excluded
#print axioms QCore.W47LoopOwnerUntypedSites.vtableReaches_typed_sub_untyped
#print axioms QCore.W47LoopOwnerUntypedSites.resolveFieldValueRecords_none
#print axioms QCore.W47LoopOwnerUntypedSites.resolveFieldValueRecords_empty
#print axioms QCore.W47LoopOwnerUntypedSites.fieldValueEscapes_none_all
#print axioms QCore.W47LoopOwnerUntypedSites.fieldValueEscapes_empty_all

-- Loop-owner site decision under typed vs untyped dispatch.
#print axioms QCore.W47LoopOwnerUntypedSites.untyped_dispatch_preserves_cross_thread_refusal
#print axioms QCore.W47LoopOwnerUntypedSites.empty_dispatch_preserves_cross_thread_refusal
#print axioms QCore.W47LoopOwnerUntypedSites.untyped_store_preserves_cross_thread_refusal
#print axioms QCore.W47LoopOwnerUntypedSites.unmatched_dispatch_never_discharged
#print axioms QCore.W47LoopOwnerUntypedSites.typed_disjoint_dispatch_discharges_same_owner

-- Gateway call-site confinement.
#print axioms QCore.W47LoopOwnerUntypedSites.absent_facts_never_safe
#print axioms QCore.W47LoopOwnerUntypedSites.refused_never_safe
#print axioms QCore.W47LoopOwnerUntypedSites.unresolved_never_safe
#print axioms QCore.W47LoopOwnerUntypedSites.discharged_safe
#print axioms QCore.W47LoopOwnerUntypedSites.untyped_dispatch_gateway_never_safe
#print axioms QCore.W47LoopOwnerUntypedSites.untyped_store_gateway_never_safe

-- Concrete conformance witness.
#print axioms QCore.W47LoopOwnerUntypedSites.concrete_w47_loop_owner_untyped_sites_witness
