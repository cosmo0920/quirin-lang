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

import QCore.MeasureChainReverse

/-! Audited companion to `CONNECT-CHAIN-SHARED-TIP-COMPARISONS`
(reversed step parity for `quirin-audit measure chain`). -/

#print axioms QCore.MeasureChainReverse.swapPair_involutive
#print axioms QCore.MeasureChainReverse.swapPair_ne_none_iff
#print axioms QCore.MeasureChainReverse.pairMoved_swapPair
#print axioms QCore.MeasureChainReverse.reverseStep_before
#print axioms QCore.MeasureChainReverse.reverseStep_after
#print axioms QCore.MeasureChainReverse.reverseStep_recorded
#print axioms QCore.MeasureChainReverse.reverseStep_drops_declared
#print axioms QCore.MeasureChainReverse.reverseStep_double_sides
#print axioms QCore.MeasureChainReverse.reverseStep_double_recorded
#print axioms QCore.MeasureChainReverse.reverseStep_involutive_of_undeclared
#print axioms QCore.MeasureChainReverse.reverseStep_preserves_listed
#print axioms QCore.MeasureChainReverse.reverseStep_preserves_moved
#print axioms QCore.MeasureChainReverse.reverseStep_preserves_completeness
#print axioms QCore.MeasureChainReverse.reverseStep_faithful
#print axioms QCore.MeasureChainReverse.sharedTipChain_step0
#print axioms QCore.MeasureChainReverse.sharedTipChain_step1
#print axioms QCore.MeasureChainReverse.sharedTipChain_joined_iff
#print axioms QCore.MeasureChainReverse.sharedTipChain_refused_of_differing_tip
#print axioms QCore.MeasureChainReverse.sharedTipChain_refused_of_unrecorded_tip
#print axioms QCore.MeasureChainReverse.sharedTipChain_faithful
#print axioms QCore.MeasureChainReverse.sharedTipChain_recon_sound
#print axioms QCore.MeasureChainReverse.sharedTipChain_reversed_new_safe_reviewed
#print axioms QCore.MeasureChainReverse.negDelta_involutive
#print axioms QCore.MeasureChainReverse.negDelta_swap
