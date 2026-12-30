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

import QCore.FragmentPartialLink

/-! Audited companion to card `FRAGMENT-PARTIAL-LINK`
(`QCore.FragmentPartialLink`). -/

#print axioms QCore.FragmentPartialLink.allDischarged_iff
#print axioms QCore.FragmentPartialLink.allDischarged_false_of_mem_ne
#print axioms QCore.FragmentPartialLink.mergeDefEntry_comm
#print axioms QCore.FragmentPartialLink.mergeDefEntry_assoc
#print axioms QCore.FragmentPartialLink.mergeDefEntry_idem
#print axioms QCore.FragmentPartialLink.mergeDefEntry_refused_left
#print axioms QCore.FragmentPartialLink.mergeDefEntry_refused_right
#print axioms QCore.FragmentPartialLink.merge_partial_links_comm
#print axioms QCore.FragmentPartialLink.merge_partial_links_assoc
#print axioms QCore.FragmentPartialLink.merge_partial_links_idem
#print axioms QCore.FragmentPartialLink.refusal_monotone_under_merge
#print axioms QCore.FragmentPartialLink.weak_definition_refuses
#print axioms QCore.FragmentPartialLink.common_definition_refuses
#print axioms QCore.FragmentPartialLink.internal_definition_refuses
#print axioms QCore.FragmentPartialLink.duplicate_different_definition_refuses
#print axioms QCore.FragmentPartialLink.type_mismatch_refuses
#print axioms QCore.FragmentPartialLink.layout_mismatch_refuses
#print axioms QCore.FragmentPartialLink.target_mismatch_refuses
#print axioms QCore.FragmentPartialLink.resolved_without_discharge_is_not_discharged
#print axioms QCore.FragmentPartialLink.linked_safe_iff
#print axioms QCore.FragmentPartialLink.linked_safe_requires_all_discharged_and_safe_non_obligation
#print axioms QCore.FragmentPartialLink.non_obligation_floor_preserved
#print axioms QCore.FragmentPartialLink.relinked_floor_preserved
#print axioms QCore.FragmentPartialLink.unsafe_never_promoted
#print axioms QCore.FragmentPartialLink.non_safe_non_obligation_never_safe
#print axioms QCore.FragmentPartialLink.undischarged_obligation_keeps_unknown_floor
#print axioms QCore.FragmentPartialLink.undischarged_obligation_never_safe
#print axioms QCore.FragmentPartialLink.open_plugins_with_waiting_never_safe
