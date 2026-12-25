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

import QCore.IntrusiveRefcountAcquire

/-! Audited companion to Unblock Card U4: §C04.17.2 Intrusive Refcount Acquire (`resource_reference_acquired`). -/

#print axioms QCore.IntrusiveRefcountAcquire.acquire_requires_live_handle
#print axioms QCore.IntrusiveRefcountAcquire.acquire_on_live_increments_count
#print axioms QCore.IntrusiveRefcountAcquire.acquire_on_zero_refused
#print axioms QCore.IntrusiveRefcountAcquire.drop_decrements_live
#print axioms QCore.IntrusiveRefcountAcquire.final_release_iff_zero
#print axioms QCore.IntrusiveRefcountAcquire.drop_on_zero_is_unsafe
#print axioms QCore.IntrusiveRefcountAcquire.acquire_then_two_drops_is_safe
#print axioms QCore.IntrusiveRefcountAcquire.acquire_then_one_drop_leaks
#print axioms QCore.IntrusiveRefcountAcquire.acquire_then_three_drops_underflows
#print axioms QCore.IntrusiveRefcountAcquire.positive_count_at_exit_refused
#print axioms QCore.IntrusiveRefcountAcquire.safe_exit_implies_zero_active
#print axioms QCore.IntrusiveRefcountAcquire.non_active_status_is_sticky
#print axioms QCore.IntrusiveRefcountAcquire.replay_preserves_non_active
#print axioms QCore.IntrusiveRefcountAcquire.unknown_op_is_fail_closed
#print axioms QCore.IntrusiveRefcountAcquire.balanced_acquires_and_drops_safe
#print axioms QCore.IntrusiveRefcountAcquire.decision_vectors_hold
