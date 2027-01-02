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

import QCore.OpaqueBoundaries

/-! Audited companion to CG21-OPAQUE-BOUNDARIES (gateway rule 11o). -/
#print axioms QCore.OpaqueBoundaries.all_opaque_boundaries_complete
#print axioms QCore.OpaqueBoundaries.all_opaque_boundaries_named
#print axioms QCore.OpaqueBoundaries.decide_opaque_always_refuses
#print axioms QCore.OpaqueBoundaries.named_goto_is_admitted
#print axioms QCore.OpaqueBoundaries.named_label_is_admitted
#print axioms QCore.OpaqueBoundaries.all_six_boundaries_refuse
#print axioms QCore.OpaqueBoundaries.refused_is_sticky
#print axioms QCore.OpaqueBoundaries.hasOpaque_forces_refused
#print axioms QCore.OpaqueBoundaries.hasOpaque_refuses_fail_closed
#print axioms QCore.OpaqueBoundaries.hasOpaque_never_safe
#print axioms QCore.OpaqueBoundaries.opaque_in_dead_branch_never_safe
#print axioms QCore.OpaqueBoundaries.opaque_in_conditional_branch_never_safe
#print axioms QCore.OpaqueBoundaries.opaque_beside_clean_allocation_never_safe
#print axioms QCore.OpaqueBoundaries.inlineAsm_refuses
#print axioms QCore.OpaqueBoundaries.asmGoto_refuses
#print axioms QCore.OpaqueBoundaries.seh_refuses
#print axioms QCore.OpaqueBoundaries.computedGoto_refuses
#print axioms QCore.OpaqueBoundaries.labelAddress_refuses
#print axioms QCore.OpaqueBoundaries.setjmpLongjmp_refuses
#print axioms QCore.OpaqueBoundaries.named_goto_cleanup_is_safe
#print axioms QCore.OpaqueBoundaries.conditional_named_goto_cleanup_is_safe
#print axioms QCore.OpaqueBoundaries.clean_acquire_release_is_safe
