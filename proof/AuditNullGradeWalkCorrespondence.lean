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

import QCore.NullGradeWalkCorrespondence

/-! Audited companion to card `NULL-GRADE-WALK-CORRESPONDENCE`. -/

#print axioms QCore.NullGradeWalkCorrespondence.non_discharged_member_implies_non_safe
#print axioms QCore.NullGradeWalkCorrespondence.verdict_append_left_non_safe
#print axioms QCore.NullGradeWalkCorrespondence.verdict_append_right_non_safe
#print axioms QCore.NullGradeWalkCorrespondence.concrete_deref_reflected_in_first_and_usage
#print axioms QCore.NullGradeWalkCorrespondence.exitGrade_lower_pos_iff
#print axioms QCore.NullGradeWalkCorrespondence.exitGrade_none_iff
#print axioms QCore.NullGradeWalkCorrespondence.firstSet_usage_correspondence
#print axioms QCore.NullGradeWalkCorrespondence.walkCheck_preserves_other
#print axioms QCore.NullGradeWalkCorrespondence.walkRefine_preserves_dereferenced
#print axioms QCore.NullGradeWalkCorrespondence.walkWiden_fail_closed
#print axioms QCore.NullGradeWalkCorrespondence.walkJoin_preserves_non_safe_left
#print axioms QCore.NullGradeWalkCorrespondence.walkJoin_preserves_non_safe_right
#print axioms QCore.NullGradeWalkCorrespondence.walkJoin_nonnull_with_null_or_maybe_deref_non_safe
#print axioms QCore.NullGradeWalkCorrespondence.deref_before_later_null_check_stays_non_safe
#print axioms QCore.NullGradeWalkCorrespondence.dominating_null_check_before_deref_certifies_safe
#print axioms QCore.NullGradeWalkCorrespondence.walkJoin_preserves_non_inferred_left
#print axioms QCore.NullGradeWalkCorrespondence.walkJoin_preserves_non_inferred_right
#print axioms QCore.NullGradeWalkCorrespondence.walkExit_preserves_non_inferred
#print axioms QCore.NullGradeWalkCorrespondence.walkStep_preserves_non_safe
#print axioms QCore.NullGradeWalkCorrespondence.walkSeq_preserves_non_safe
