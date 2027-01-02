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

import QCore.ResultAliasAccusingArm

-- Card `W43-RESULT-ALIAS-ACCUSING-UNEXERCISED-IN-CORPUS`: Lean 4 audit for the
-- settled-state derived-pointer accusing arms (`invalidRelease` and
-- `useAfterRelease`), their precedence over branch joins, refusal boundaries,
-- safe controls, and concrete non-vacuity witnesses.

-- Settled-status join preserves the RELEASED bit.
#print axioms QCore.ResultAliasAccusingArm.join_preserves_released_left
#print axioms QCore.ResultAliasAccusingArm.join_preserves_released_right

-- Soundness and precedence of the two accusing arms.
#print axioms QCore.ResultAliasAccusingArm.invalid_release_characterization
#print axioms QCore.ResultAliasAccusingArm.use_after_release_takes_precedence_over_invalid_release
#print axioms QCore.ResultAliasAccusingArm.branch_joined_release_accuses_every_use

-- Refusal and safe-control boundaries.
#print axioms QCore.ResultAliasAccusingArm.stepped_any_interior_release_is_refused
#print axioms QCore.ResultAliasAccusingArm.exact_alias_live_release_is_refused
#print axioms QCore.ResultAliasAccusingArm.ambiguous_binding_never_accuses
#print axioms QCore.ResultAliasAccusingArm.non_derived_binding_never_accuses
#print axioms QCore.ResultAliasAccusingArm.live_borrowed_or_read_use_is_safe_control
#print axioms QCore.ResultAliasAccusingArm.accusing_or_refusing_outcome_is_never_safe

-- Concrete non-vacuity witnesses.
#print axioms QCore.ResultAliasAccusingArm.witness_direct_invalid_release
#print axioms QCore.ResultAliasAccusingArm.witness_rederived_invalid_release
#print axioms QCore.ResultAliasAccusingArm.witness_branch_joined_invalid_release
#print axioms QCore.ResultAliasAccusingArm.witness_direct_use_after_release
#print axioms QCore.ResultAliasAccusingArm.witness_branch_joined_use_after_release
#print axioms QCore.ResultAliasAccusingArm.witness_safe_control
#print axioms QCore.ResultAliasAccusingArm.witness_fail_closed_exact_alias_release
