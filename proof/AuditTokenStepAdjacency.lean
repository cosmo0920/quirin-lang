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

import QCore.TokenStepAdjacency
import QCore.Vectors.TokenStepAdjacencyVectors

#print axioms QCore.TokenStepAdjacency.step_pair_implies_text_step
#print axioms QCore.TokenStepAdjacency.an_unflagged_pair_reads_as_the_text_pair
#print axioms QCore.TokenStepAdjacency.a_flagged_pair_is_never_a_step
#print axioms QCore.TokenStepAdjacency.a_splice_changes_nothing
#print axioms QCore.TokenStepAdjacency.splices_change_nothing
#print axioms QCore.TokenStepAdjacency.adjacent_signs_form_a_step
#print axioms QCore.TokenStepAdjacency.a_blank_separates_the_signs
#print axioms QCore.TokenStepAdjacency.a_comment_separates_the_signs
#print axioms QCore.TokenStepAdjacency.a_flag_needs_the_same_sign_and_a_gap
#print axioms QCore.TokenStepAdjacency.stepDecision_matches_isStepPair
#print axioms QCore.TokenStepAdjacency.a_lexed_pair_is_a_step_iff_no_blank
#print axioms QCore.TokenStepAdjacency.hasStepPair_implies_hasTextStep
#print axioms QCore.TokenStepAdjacency.unflagged_hasStepPair_eq_hasTextStep
#print axioms QCore.TokenStepAdjacency.separated_operand_has_no_step
#print axioms QCore.TokenStepAdjacency.adjacent_operand_has_step
#print axioms QCore.Vectors.TokenStepAdjacencyVectors.step_pair_vectors_hold
#print axioms QCore.Vectors.TokenStepAdjacencyVectors.lexed_pair_vectors_hold
