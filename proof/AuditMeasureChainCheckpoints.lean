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

import QCore.MeasureChainCheckpoints

/-! Audited companion to `CONNECT-CHAIN-FIGURE-CHECKPOINTS`
(unjoined figure/row checkpoints for `quirin-audit measure chain`). -/

#print axioms QCore.MeasureChainCheckpoints.checkpoints_preserve_joined_iff
#print axioms QCore.MeasureChainCheckpoints.checkpoints_never_bridge_broken_link
#print axioms QCore.MeasureChainCheckpoints.checkpoints_preserve_verdict
#print axioms QCore.MeasureChainCheckpoints.checkpoints_preserve_completeness
#print axioms QCore.MeasureChainCheckpoints.checkpoints_preserve_review
#print axioms QCore.MeasureChainCheckpoints.placement_refused_of_differing_inputs
#print axioms QCore.MeasureChainCheckpoints.placement_refused_of_unrecorded_inputs
#print axioms QCore.MeasureChainCheckpoints.placement_refused_of_unrecorded_totals
#print axioms QCore.MeasureChainCheckpoints.placement_refused_of_mismatched_totals
#print axioms QCore.MeasureChainCheckpoints.unlisted_move_surfaces_cancellation
#print axioms QCore.MeasureChainCheckpoints.unlisted_return_surfaces_cancellation
#print axioms QCore.MeasureChainCheckpoints.complete_cancellation_pair_surfaces_both
#print axioms QCore.MeasureChainCheckpoints.step_matching_move_not_divergent
#print axioms QCore.MeasureChainCheckpoints.unchanged_checkpoint_row_not_divergent
#print axioms QCore.MeasureChainCheckpoints.cancellation_requires_placement
#print axioms QCore.MeasureChainCheckpoints.intra_step_cancellation_faithful_to_intermediate
