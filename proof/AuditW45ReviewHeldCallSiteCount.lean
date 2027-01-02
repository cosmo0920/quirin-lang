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

import QCore.W45ReviewHeldCallSiteCount

/-! Audited companion to `W45-REVIEW-HELD-CALL-SITE-COUNT`. -/

-- Token-stream hold rewrite and exact per-callee count.
#print axioms QCore.W45ReviewHeldCallSiteCount.rewrittenCount_eq_markedCount
#print axioms QCore.W45ReviewHeldCallSiteCount.rewrittenCount_non_pending_is_zero
#print axioms QCore.W45ReviewHeldCallSiteCount.rewrittenCount_empty_pending_is_zero
#print axioms QCore.W45ReviewHeldCallSiteCount.non_call_position_not_rewritten
#print axioms QCore.W45ReviewHeldCallSiteCount.not_followed_by_lparen_not_rewritten
#print axioms QCore.W45ReviewHeldCallSiteCount.rewrittenCount_append

-- Recorded refusals lower-bound rewritten call sites.
#print axioms QCore.W45ReviewHeldCallSiteCount.FunctionHeldCounts.recorded_le_rewritten
#print axioms QCore.W45ReviewHeldCallSiteCount.unitRecorded_le_unitRewritten

-- Multi-unit / checkpoint composition (`HeldCalls::absorb`).
#print axioms QCore.W45ReviewHeldCallSiteCount.absorbTally_preserves_lower_bound
#print axioms QCore.W45ReviewHeldCallSiteCount.absorbTally_comm
#print axioms QCore.W45ReviewHeldCallSiteCount.absorbTally_assoc

-- Review-standing settlement monotonicity and count preservation.
#print axioms QCore.W45ReviewHeldCallSiteCount.settlePending_never_safe
#print axioms QCore.W45ReviewHeldCallSiteCount.settlePending_never_unsafe
#print axioms QCore.W45ReviewHeldCallSiteCount.settleUnitStanding_preserves_rewritten

-- Concrete repeated-call witness (2 recorded < 3 rewritten).
#print axioms QCore.W45ReviewHeldCallSiteCount.repeatedCallFixture_counts_witness
