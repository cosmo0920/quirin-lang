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

import QCore.RetentionStaticObject

/-! Card **FQ-13** (`RETENTION-FILE-SCOPE-OBJECT-ADDRESS`; gateway rule 12t,
amended in place): a retained `&G`, `G` an unshadowed file-scope object of
static storage duration, outlives every holder.

Only that declaration class is read as static storage; it decides outright
with no record in every holder class, and every other declaration class (a
thread-local, a local or formal, a non-object, an unresolved reference) is
refused as before. Every other actual is decided exactly as
`QCore.RetentionPath` decides it; the reading only removes refusals and a
static-object retention never changes a replay. The Rust boundary is pinned
by `retained_by.rs`'s `STATIC_OBJECT_DECISION_VECTORS` /
`STATIC_OBJECT_SPELLING_VECTORS`, `retention_static_object.rs` and
`crates/qcore-c-gateway/tests/retention_static_object.rs`. -/

#print axioms QCore.RetentionStaticObject.only_a_file_scope_static_object_is_read_static
#print axioms QCore.RetentionStaticObject.a_file_scope_static_object_outlives_every_holder
#print axioms QCore.RetentionStaticObject.a_static_object_never_records
#print axioms QCore.RetentionStaticObject.a_static_object_keys_no_removal
#print axioms QCore.RetentionStaticObject.every_other_address_still_refuses
#print axioms QCore.RetentionStaticObject.a_thread_local_object_in_the_global_holder_still_refuses
#print axioms QCore.RetentionStaticObject.a_shadowing_local_in_the_global_holder_still_refuses
#print axioms QCore.RetentionStaticObject.every_other_actual_is_decided_as_before
#print axioms QCore.RetentionStaticObject.the_reading_only_removes_refusals
#print axioms QCore.RetentionStaticObject.a_static_retention_is_the_identity_on_records
#print axioms QCore.RetentionStaticObject.a_static_retention_never_changes_a_replay
#print axioms QCore.RetentionStaticObject.static_object_decision_vectors_hold
#print axioms QCore.RetentionStaticObject.the_path_vectors_hold_through_the_reading
