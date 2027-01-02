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

import QCore.RscmThreadSpawnLibcCallbacks

/-! Audited Lean companion to card `RSCM-THREAD-SPAWN-AFTER-LIBC-CALLBACKS`.

Proves fail-closed refusal for `pthread_create` entry-argument custody handoff
when uncontracted, when declared only as `resource_borrowed(arg)` without
caller release, or when declared with rule 13u `resource_callback_invoked` over
an unmodeled, effectful, or open-pointer worker, alongside positive controls
for direct single-threaded `q_alloc` + `q_free` flows.
-/

#print axioms QCore.RscmThreadSpawnLibcCallbacks.pthread_create_entry_arg_is_two
#print axioms QCore.RscmThreadSpawnLibcCallbacks.pthread_create_context_arg_is_three
#print axioms QCore.RscmThreadSpawnLibcCallbacks.pthread_create_tid_out_is_zero
#print axioms QCore.RscmThreadSpawnLibcCallbacks.thrd_create_entry_arg_is_one
#print axioms QCore.RscmThreadSpawnLibcCallbacks.sync_callback_clause_does_not_model_thread_spawn
#print axioms QCore.RscmThreadSpawnLibcCallbacks.joinVerdict_safe_right
#print axioms QCore.RscmThreadSpawnLibcCallbacks.joinVerdict_safe_left
#print axioms QCore.RscmThreadSpawnLibcCallbacks.joinVerdict_safe_iff
#print axioms QCore.RscmThreadSpawnLibcCallbacks.spawn_never_discharges_owned_arg
#print axioms QCore.RscmThreadSpawnLibcCallbacks.uncontracted_pthread_create_never_safe
#print axioms QCore.RscmThreadSpawnLibcCallbacks.uncontracted_pthread_create_with_free_is_unknown
#print axioms QCore.RscmThreadSpawnLibcCallbacks.uncontracted_pthread_create_without_free_is_unsafe
#print axioms QCore.RscmThreadSpawnLibcCallbacks.borrowed_pthread_create_without_free_is_unsafe
#print axioms QCore.RscmThreadSpawnLibcCallbacks.borrowed_pthread_create_without_free_never_safe
#print axioms QCore.RscmThreadSpawnLibcCallbacks.sync_callback_unmodeled_worker_never_safe
#print axioms QCore.RscmThreadSpawnLibcCallbacks.sync_callback_effectful_worker_never_safe
#print axioms QCore.RscmThreadSpawnLibcCallbacks.sync_callback_open_fnptr_never_safe
#print axioms QCore.RscmThreadSpawnLibcCallbacks.any_drop_without_free_never_safe
#print axioms QCore.RscmThreadSpawnLibcCallbacks.direct_alloc_then_free_certifies_safe
#print axioms QCore.RscmThreadSpawnLibcCallbacks.direct_alloc_borrowed_helper_then_free_certifies_safe
#print axioms QCore.RscmThreadSpawnLibcCallbacks.direct_alloc_then_leak_is_unsafe
#print axioms QCore.RscmThreadSpawnLibcCallbacks.direct_flow_safe_iff_freed
#print axioms QCore.RscmThreadSpawnLibcCallbacks.non_safe_call_with_trailing_free_never_safe
