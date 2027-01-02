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

import QCore.CtxKeyedSlotRetention

/-! Audited Lean companion to card `CTX-C1-KEYED-SLOT-RETENTION`.

Proves fail-closed non-Safe handling for unmodeled keyed-slot retention
(`pthread_setspecific` without a validated slot protocol or destructor premise,
uncontracted setter, borrowed setter without release, untracked keys under
`global` retention, slot overwrite or failed setter without release, freeing
while held by a tracked automatic key, and unguarded/freed `pthread_getspecific`),
alongside positive controls for direct owned acquire/release and automatic key
deletion before release.
-/

#print axioms QCore.CtxKeyedSlotRetention.joinVerdict_eq_safe_iff
#print axioms QCore.CtxKeyedSlotRetention.step_preserves_non_safe
#print axioms QCore.CtxKeyedSlotRetention.runSteps_preserves_non_safe
#print axioms QCore.CtxKeyedSlotRetention.finalize_ne_safe_of_status
#print axioms QCore.CtxKeyedSlotRetention.finalize_ne_safe_of_live_owned
#print axioms QCore.CtxKeyedSlotRetention.stepSetSpecific_preserves_ownedLive
#print axioms QCore.CtxKeyedSlotRetention.c1_refuses_external_pointer_and_tls_keys
#print axioms QCore.CtxKeyedSlotRetention.uncontracted_setspecific_owned_never_safe
#print axioms QCore.CtxKeyedSlotRetention.borrowed_setspecific_without_free_is_unsafe
#print axioms QCore.CtxKeyedSlotRetention.borrowed_setspecific_without_free_never_safe
#print axioms QCore.CtxKeyedSlotRetention.untracked_key_global_retention_owned_never_safe
#print axioms QCore.CtxKeyedSlotRetention.unvalidated_destructor_never_safe
#print axioms QCore.CtxKeyedSlotRetention.overwrite_without_free_never_safe
#print axioms QCore.CtxKeyedSlotRetention.failed_setspecific_without_free_never_safe
#print axioms QCore.CtxKeyedSlotRetention.free_while_held_by_auto_key_never_safe
#print axioms QCore.CtxKeyedSlotRetention.free_getspecific_never_safe
#print axioms QCore.CtxKeyedSlotRetention.unchecked_getspecific_never_safe
#print axioms QCore.CtxKeyedSlotRetention.direct_alloc_free_certifies_safe
#print axioms QCore.CtxKeyedSlotRetention.auto_key_delete_then_free_certifies_safe
