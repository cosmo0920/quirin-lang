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

import QCore.CallResultUnionPath
import QCore.Vectors.CallResultUnionPathVectors

/-! Audited companion to card W44-CALL-RESULT-UNION-PATH. -/

#print axioms QCore.CallResultUnionPath.admitsPlain_fails_closed
#print axioms QCore.CallResultUnionPath.union_record_is_refused
#print axioms QCore.CallResultUnionPath.unreadable_member_refuses_record
#print axioms QCore.CallResultUnionPath.inline_aggregate_disjoint_from_plain_members
#print axioms QCore.CallResultUnionPath.read_plain_pointer_is_top_level
#print axioms QCore.CallResultUnionPath.admitsUnionPath_fails_closed
#print axioms QCore.CallResultUnionPath.other_arm_access_breaks_exclusivity
#print axioms QCore.CallResultUnionPath.whole_or_address_breaks_exclusivity
#print axioms QCore.CallResultUnionPath.overlapping_arm_write_clobbers_link
#print axioms QCore.CallResultUnionPath.exclusive_arm_preserves_link_across_sibling_writes
#print axioms QCore.CallResultUnionPath.overwriting_same_leaf_keeps_old_identity_owed
#print axioms QCore.CallResultUnionPath.non_vacuity
#print axioms QCore.Vectors.CallResultUnionPathVectors.admits_plain_member_vectors_hold
#print axioms QCore.Vectors.CallResultUnionPathVectors.admits_plain_member_vectors_count
#print axioms QCore.Vectors.CallResultUnionPathVectors.admits_union_path_member_vectors_hold
#print axioms QCore.Vectors.CallResultUnionPathVectors.admits_union_path_member_vectors_count
