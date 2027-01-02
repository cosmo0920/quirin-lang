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

import QCore.RscmMutexThreadIdentitySync

/-! Audited Lean companion to card `RSCM-MUTEX-THREAD-IDENTITY-SYNC`.

Proves fail-closed refusal for uncontracted mutex/thread-identity calls,
undischarged `resource_thread_sync` obligations, released-mutex borrowed calls
(`UseAfterRelease`), and leaked allocations enclosed in contracted mutex
lock/unlock pairs, alongside positive controls for contracted borrowed mutex
lock/unlock and thread-identity calls around balanced allocations.
-/

#print axioms QCore.RscmMutexThreadIdentitySync.mutex_ops_not_thread_sync_role
#print axioms QCore.RscmMutexThreadIdentitySync.thread_identity_ops_not_thread_sync_role
#print axioms QCore.RscmMutexThreadIdentitySync.cond_broadcast_not_thread_sync_role
#print axioms QCore.RscmMutexThreadIdentitySync.thread_sync_role_admitted_iff
#print axioms QCore.RscmMutexThreadIdentitySync.uncontracted_call_is_unknown
#print axioms QCore.RscmMutexThreadIdentitySync.uncontracted_call_never_safe
#print axioms QCore.RscmMutexThreadIdentitySync.undischarged_thread_sync_is_unknown
#print axioms QCore.RscmMutexThreadIdentitySync.undischarged_thread_sync_never_safe
#print axioms QCore.RscmMutexThreadIdentitySync.released_mutex_borrowed_call_is_unsafe
#print axioms QCore.RscmMutexThreadIdentitySync.released_mutex_call_never_safe
#print axioms QCore.RscmMutexThreadIdentitySync.contracted_borrowed_does_not_discharge_leak
#print axioms QCore.RscmMutexThreadIdentitySync.leaked_heap_never_safe
#print axioms QCore.RscmMutexThreadIdentitySync.contracted_borrowed_balanced_certifies_safe
#print axioms QCore.RscmMutexThreadIdentitySync.discharged_thread_sync_balanced_certifies_safe
#print axioms QCore.RscmMutexThreadIdentitySync.block_safe_iff
#print axioms QCore.RscmMutexThreadIdentitySync.joinVerdict_eq_safe_iff
#print axioms QCore.RscmMutexThreadIdentitySync.uncontracted_lock_pair_never_safe
#print axioms QCore.RscmMutexThreadIdentitySync.uncontracted_unlock_pair_never_safe
#print axioms QCore.RscmMutexThreadIdentitySync.contracted_lock_unlock_pair_with_leak_never_safe
#print axioms QCore.RscmMutexThreadIdentitySync.contracted_lock_unlock_pair_balanced_certifies_safe
