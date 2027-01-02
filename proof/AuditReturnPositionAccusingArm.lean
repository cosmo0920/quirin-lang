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

import QCore.ReturnPositionAccusingArm

/-! Audited Lean companion to card RETURN-POSITION-ACCUSING-UNEXERCISED-IN-CORPUS.

Covers the accusing return-position arm (returning an admitted untracked
field/chain pointer while dropping a locally acquired owned allocation),
multi-exit conditional/early-exit composition, safe controls (transfer,
free-before-return, consume-before-return), fail-closed negative controls
(refused return, released base, bound base chain), and non-vacuity witnesses.
-/

#print axioms QCore.ReturnPositionAccusingArm.accusing_arm_lowers_to_noop
#print axioms QCore.ReturnPositionAccusingArm.accusing_arm_never_discharges_live_site
#print axioms QCore.ReturnPositionAccusingArm.accusing_arm_reports_leak_and_residual
#print axioms QCore.ReturnPositionAccusingArm.accusing_arm_never_safe_when_live
#print axioms QCore.ReturnPositionAccusingArm.accusing_arm_matches_return_position_escape
#print axioms QCore.ReturnPositionAccusingArm.transfer_control_discharges_live_site
#print axioms QCore.ReturnPositionAccusingArm.released_before_accusing_return_is_safe
#print axioms QCore.ReturnPositionAccusingArm.escaped_before_accusing_return_is_safe
#print axioms QCore.ReturnPositionAccusingArm.refused_return_never_safe
#print axioms QCore.ReturnPositionAccusingArm.released_base_never_safe
#print axioms QCore.ReturnPositionAccusingArm.bound_base_chain_refused
#print axioms QCore.ReturnPositionAccusingArm.combineVerdict_comm
#print axioms QCore.ReturnPositionAccusingArm.combineVerdict_assoc
#print axioms QCore.ReturnPositionAccusingArm.combineVerdict_unsafe_left
#print axioms QCore.ReturnPositionAccusingArm.combineVerdict_unsafe_right
#print axioms QCore.ReturnPositionAccusingArm.foldl_unsafe_propagates
#print axioms QCore.ReturnPositionAccusingArm.body_with_accusing_early_exit_is_unsafe
#print axioms QCore.ReturnPositionAccusingArm.foldl_safe_iff
#print axioms QCore.ReturnPositionAccusingArm.body_safe_iff_all_exits_safe
#print axioms QCore.ReturnPositionAccusingArm.witness_backlog_chunk_leak
#print axioms QCore.ReturnPositionAccusingArm.witness_conditional_early_exit_leak
#print axioms QCore.ReturnPositionAccusingArm.witness_transfer_control_safe
#print axioms QCore.ReturnPositionAccusingArm.witness_freed_before_chain_return_safe
#print axioms QCore.ReturnPositionAccusingArm.witness_refused_bound_base_unknown
