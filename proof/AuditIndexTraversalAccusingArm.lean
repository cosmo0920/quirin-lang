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

import QCore.IndexTraversalAccusingArm

/-! Audited Lean companion to card W43-INDEX-TRAVERSAL-ACCUSING-UNEXERCISED-IN-CORPUS. -/

#print axioms QCore.IndexTraversalAccusingArm.derived_invalidRelease_iff
#print axioms QCore.IndexTraversalAccusingArm.derived_useAfterRelease_iff
#print axioms QCore.IndexTraversalAccusingArm.indirect_useAfterRelease_iff
#print axioms QCore.IndexTraversalAccusingArm.invalidRelease_sound
#print axioms QCore.IndexTraversalAccusingArm.forward_stepped_invalidRelease_offset_nonzero
#print axioms QCore.IndexTraversalAccusingArm.derived_useAfterRelease_sound
#print axioms QCore.IndexTraversalAccusingArm.indirect_useAfterRelease_sound
#print axioms QCore.IndexTraversalAccusingArm.useAfterRelease_takes_precedence_over_invalidRelease
#print axioms QCore.IndexTraversalAccusingArm.forward_stepped_release_accuses_invalidRelease
#print axioms QCore.IndexTraversalAccusingArm.loop_forward_stepped_release_accuses_invalidRelease
#print axioms QCore.IndexTraversalAccusingArm.stepped_borrowed_call_after_release_accuses_useAfterRelease
#print axioms QCore.IndexTraversalAccusingArm.stepped_read_after_release_accuses_useAfterRelease
#print axioms QCore.IndexTraversalAccusingArm.branch_joined_partial_release_stepped_read_accuses
#print axioms QCore.IndexTraversalAccusingArm.live_stepped_borrowed_use_never_accuses
#print axioms QCore.IndexTraversalAccusingArm.live_stepped_indirect_read_never_accuses
#print axioms QCore.IndexTraversalAccusingArm.conditional_step_release_never_accuses
#print axioms QCore.IndexTraversalAccusingArm.backward_step_release_never_accuses
#print axioms QCore.IndexTraversalAccusingArm.unknown_stepped_never_accuses
#print axioms QCore.IndexTraversalAccusingArm.ambiguous_stepped_never_accuses
#print axioms QCore.IndexTraversalAccusingArm.borrowed_extent_stepped_after_release_refuses_not_accuses
#print axioms QCore.IndexTraversalAccusingArm.unresolved_site_indirect_read_never_accuses
#print axioms QCore.IndexTraversalAccusingArm.witness_forward_release_invalidRelease
#print axioms QCore.IndexTraversalAccusingArm.witness_forward_release_after_base_free_useAfterRelease
#print axioms QCore.IndexTraversalAccusingArm.witness_forward_borrowed_after_base_free_useAfterRelease
#print axioms QCore.IndexTraversalAccusingArm.witness_forward_read_after_base_free_useAfterRelease
#print axioms QCore.IndexTraversalAccusingArm.witness_any_read_after_base_free_useAfterRelease
#print axioms QCore.IndexTraversalAccusingArm.witness_conditional_step_release_not_accused
#print axioms QCore.IndexTraversalAccusingArm.witness_live_forward_borrowed_safe
#print axioms QCore.IndexTraversalAccusingArm.witness_live_forward_read_safe
