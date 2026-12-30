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

import QCore.NullMemberWholeObject
import QCore.Vectors.NullMemberWholeObjectVectors

/-! Card **FQ-64** (follow-up NULL-MEMBER-WHOLE-OBJECT-WRITES; gateway rule
14t amended in place): rule 14t's store check records the attributable
whole-object writes of a declared member as examined stores never proved,
as rule 14x does for a stable member, so one withdraws the declaration and a
row resting on it is never `Safe`; untyped writes are sized and decide
nothing. The Rust boundary is pinned by
`crates/qcore-c-gateway/tests/null_member_whole_object.rs`, the fold tests
of `crates/qcore-audit/src/null_member_scope_fold.rs` and the single-source
vectors `crates/qcore-audit/tests/vectors/null_member_whole_object.vectors.json`. -/

#print axioms QCore.NullMemberWholeObject.a_whole_object_write_fails
#print axioms QCore.NullMemberWholeObject.a_whole_object_write_is_never_kept
#print axioms QCore.NullMemberWholeObject.a_member_store_is_examined
#print axioms QCore.NullMemberWholeObject.a_member_initializer_is_examined
#print axioms QCore.NullMemberWholeObject.a_stable_initializer_is_not_examined
#print axioms QCore.NullMemberWholeObject.a_kept_store_is_discharged
#print axioms QCore.NullMemberWholeObject.failed_count_pos_of_whole_object
#print axioms QCore.NullMemberWholeObject.a_whole_object_write_withdraws_a_member
#print axioms QCore.NullMemberWholeObject.a_whole_object_write_withdraws_a_stable_member
#print axioms QCore.NullMemberWholeObject.more_stores_never_unwithdraw
#print axioms QCore.NullMemberWholeObject.a_whole_object_write_is_an_unproved_store
#print axioms QCore.NullMemberWholeObject.a_whole_object_write_can_null_the_member
#print axioms QCore.NullMemberWholeObject.kept_events_are_proved
#print axioms QCore.NullMemberWholeObject.kept_stores_give_the_invariant
#print axioms QCore.NullMemberWholeObject.encloses_trans
#print axioms QCore.NullMemberWholeObject.encloses_of_mem_enclosedTags
#print axioms QCore.NullMemberWholeObject.encloses_of_enclosesN
#print axioms QCore.NullMemberWholeObject.mem_enclosedTags_of_enclosesN
#print axioms QCore.NullMemberWholeObject.unreadable_layout_is_flagged
#print axioms QCore.NullMemberWholeObject.unreadable_enclosed_propagates
#print axioms QCore.NullMemberWholeObject.enclosing_write_withdraws_member
#print axioms QCore.NullMemberWholeObject.enclosing_write_withdraws_stable_member
#print axioms QCore.Vectors.NullMemberWholeObjectVectors.store_vectors_hold
