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

import QCore.IndirectScalarAccusingArm

/-! Audited Lean companion to card W43-INDIRECT-ACCUSING-UNEXERCISED-IN-CORPUS. -/

#print axioms QCore.IndirectScalarAccusingArm.unreachable_node_reports_nothing
#print axioms QCore.IndirectScalarAccusingArm.other_instruction_reports_nothing
#print axioms QCore.IndirectScalarAccusingArm.pointer_useAfterRelease_iff
#print axioms QCore.IndirectScalarAccusingArm.useAfterRelease_sound
#print axioms QCore.IndirectScalarAccusingArm.released_base_accuses
#print axioms QCore.IndirectScalarAccusingArm.derived_interior_after_base_release_accuses
#print axioms QCore.IndirectScalarAccusingArm.branch_joined_partial_release_accuses
#print axioms QCore.IndirectScalarAccusingArm.branch_joined_partial_release_symmetric
#print axioms QCore.IndirectScalarAccusingArm.loop_carried_release_accuses
#print axioms QCore.IndirectScalarAccusingArm.pointer_step_after_release_accuses
#print axioms QCore.IndirectScalarAccusingArm.access_reports_accused_base
#print axioms QCore.IndirectScalarAccusingArm.accusing_report_is_never_safe
#print axioms QCore.IndirectScalarAccusingArm.live_base_never_accuses
#print axioms QCore.IndirectScalarAccusingArm.reallocated_base_never_accuses
#print axioms QCore.IndirectScalarAccusingArm.unbound_base_never_accuses
#print axioms QCore.IndirectScalarAccusingArm.unknown_base_never_accuses
#print axioms QCore.IndirectScalarAccusingArm.ambiguous_base_never_accuses
#print axioms QCore.IndirectScalarAccusingArm.unresolved_not_directly_released_never_accuses
#print axioms QCore.IndirectScalarAccusingArm.derived_borrowed_refuses_never_accuses
#print axioms QCore.IndirectScalarAccusingArm.witness_live_not_accused
#print axioms QCore.IndirectScalarAccusingArm.witness_released_accused
#print axioms QCore.IndirectScalarAccusingArm.witness_branch_joined_accused
#print axioms QCore.IndirectScalarAccusingArm.witness_reallocated_not_accused
#print axioms QCore.IndirectScalarAccusingArm.witness_derived_interior_accused
#print axioms QCore.IndirectScalarAccusingArm.witness_derived_borrowed_refused_only
#print axioms QCore.IndirectScalarAccusingArm.witness_unknown_not_accused
#print axioms QCore.IndirectScalarAccusingArm.witness_ambiguous_not_accused
#print axioms QCore.IndirectScalarAccusingArm.witness_pointer_step_accused
