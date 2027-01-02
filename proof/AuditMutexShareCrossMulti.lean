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

import QCore.MutexShareCrossMulti

/-! Audited parity for card `MUTEX-SHARE-CROSS-MULTI`. -/

#print axioms QCore.MutexShareCrossMulti.admitted_iff_canonical_single_boundary
#print axioms QCore.MutexShareCrossMulti.nested_crossing_refused
#print axioms QCore.MutexShareCrossMulti.nested_lock_refused
#print axioms QCore.MutexShareCrossMulti.multi_mutex_crossing_refused
#print axioms QCore.MutexShareCrossMulti.mismatched_second_mutex_refused
#print axioms QCore.MutexShareCrossMulti.multi_payload_crossing_refused
#print axioms QCore.MutexShareCrossMulti.unshared_payload_reach_refused
#print axioms QCore.MutexShareCrossMulti.canonical_single_crossing_admitted
#print axioms QCore.MutexShareCrossMulti.core_reentrant_nested_lock_refused
#print axioms QCore.MutexShareCrossMulti.core_second_mutex_guard_refused
#print axioms QCore.MutexShareCrossMulti.core_unguarded_payload_reach_refused
#print axioms QCore.MutexShareCrossMulti.emission_nested_spawn_is_outside
#print axioms QCore.MutexShareCrossMulti.emission_canonical_single_crossing_is_fork_join
#print axioms QCore.MutexShareCrossMulti.transferability_single_payload_protocol_boundary
