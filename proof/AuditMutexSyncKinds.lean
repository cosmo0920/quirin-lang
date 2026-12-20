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

import QCore.MutexSyncKinds
import QCore.Vectors.MutexSyncKindsVectors

-- Card CONF-13 (`CONF-MUTEX-SYNC-KINDS`): every synchronization kind
-- `CheckedMutexInvariantV1` refuses stays refused, each with a stated ground
-- (`qcore_core::mutex_sync_kinds`).

-- Kinds, grounds and disposition, bound to Rust by
-- `mutex_sync_kinds.vectors.json`.
#print axioms QCore.MutexSyncKinds.every_kind_is_refused
#print axioms QCore.MutexSyncKinds.every_ground_is_used
#print axioms QCore.Vectors.MutexSyncKindsVectors.refusal_ground_vectors_hold
#print axioms QCore.Vectors.MutexSyncKindsVectors.refusal_ground_vectors_count

-- Source forms: each lowers to a refused kind, and the two are distinct.
#print axioms QCore.MutexSyncKinds.every_source_form_lowers_to_a_refusal
#print axioms QCore.MutexSyncKinds.source_forms_are_distinguished
#print axioms QCore.Vectors.MutexSyncKindsVectors.form_kind_vectors_hold
#print axioms QCore.Vectors.MutexSyncKindsVectors.form_kind_vectors_count

-- A represented refusal refuses the whole trace.
#print axioms QCore.MutexSyncKinds.run_append
#print axioms QCore.MutexSyncKinds.an_unsupported_construct_refuses_the_whole_trace

-- The model has no blocking state (the ground of three refusals, and why
-- deadlock freedom is out of scope), and a wait's only checkable reading.
#print axioms QCore.MutexSyncKinds.lock_of_a_held_generation_is_refused
#print axioms QCore.MutexSyncKinds.a_wait_read_as_release_then_acquire_needs_a_closed_guard
