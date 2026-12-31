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

import QCore.ScalarMatchContinuation

#print axioms QCore.ScalarMatchContinuation.postMatchScope_rejects_arm_local
#print axioms QCore.ScalarMatchContinuation.postMatchScope_rejects_arm_error
#print axioms QCore.ScalarMatchContinuation.postMatchScope_preserves_outer_local
#print axioms QCore.ScalarMatchContinuation.postMatchScope_preserves_outer_error
#print axioms QCore.ScalarMatchContinuation.topLevel_cont_refused
#print axioms QCore.ScalarMatchContinuation.topLevel_endMatch_fallthrough_refused
#print axioms QCore.ScalarMatchContinuation.topLevel_matchStmt_missing_terminator_refused
#print axioms QCore.ScalarMatchContinuation.dead_continuation_after_terminating_match_refused
#print axioms QCore.ScalarMatchContinuation.evalMatchCont_ok_early
#print axioms QCore.ScalarMatchContinuation.evalMatchCont_ok_fallthrough
#print axioms QCore.ScalarMatchContinuation.evalMatchCont_err_early
#print axioms QCore.ScalarMatchContinuation.evalMatchCont_err_fallthrough
#print axioms QCore.ScalarMatchContinuation.wellScoped_postMatch_slot_is_outer
#print axioms QCore.ScalarMatchContinuation.wellScoped_continuation_ignores_arm_slots
