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

import QCore.CallArgumentAccusingArm

/-! Audited Lean companion to card W44-CALL-ARGUMENT-ACCUSING-UNEXERCISED-IN-CORPUS. -/

#print axioms QCore.CallArgumentAccusingArm.admitted_actual_form_dereferenced_base_mem
#print axioms QCore.CallArgumentAccusingArm.callArg_useAfterRelease_sound
#print axioms QCore.CallArgumentAccusingArm.useAfterRelease_yields_unsafe
#print axioms QCore.CallArgumentAccusingArm.released_admitted_actual_accuses
#print axioms QCore.CallArgumentAccusingArm.released_directDeref_accuses
#print axioms QCore.CallArgumentAccusingArm.released_memberRead_accuses
#print axioms QCore.CallArgumentAccusingArm.released_chainRead_accuses
#print axioms QCore.CallArgumentAccusingArm.released_memberAddress_accuses
#print axioms QCore.CallArgumentAccusingArm.released_variadicTailRead_accuses
#print axioms QCore.CallArgumentAccusingArm.released_variadicTailAddress_accuses
#print axioms QCore.CallArgumentAccusingArm.branch_joined_partial_release_callArg_accuses
#print axioms QCore.CallArgumentAccusingArm.live_callArg_never_accuses
#print axioms QCore.CallArgumentAccusingArm.reallocated_callArg_never_accuses
#print axioms QCore.CallArgumentAccusingArm.nullable_live_callArg_refuses_without_accusing
#print axioms QCore.CallArgumentAccusingArm.ambiguous_callArg_refuses_without_accusing
#print axioms QCore.CallArgumentAccusingArm.custody_position_never_admitted_for_callArg
#print axioms QCore.CallArgumentAccusingArm.witness_directDeref_released_accuses
#print axioms QCore.CallArgumentAccusingArm.witness_memberRead_released_accuses
#print axioms QCore.CallArgumentAccusingArm.witness_chainRead_released_accuses
#print axioms QCore.CallArgumentAccusingArm.witness_memberAddress_released_accuses
#print axioms QCore.CallArgumentAccusingArm.witness_variadicTail_released_accuses
#print axioms QCore.CallArgumentAccusingArm.witness_branchJoined_released_accuses
#print axioms QCore.CallArgumentAccusingArm.witness_live_safe
#print axioms QCore.CallArgumentAccusingArm.witness_reallocated_safe
#print axioms QCore.CallArgumentAccusingArm.witness_nullable_unknown_not_accused
#print axioms QCore.CallArgumentAccusingArm.witness_ambiguous_unknown_not_accused
