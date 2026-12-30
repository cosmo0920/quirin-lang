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

import QCore.TypeSwitchedReleaseEntry

/-! Audited companion to RK-OP-DESTROY-FORMAL-IDENTITY: formal-identity entry seeding for type-switched releases (rule 12o). -/

#print axioms QCore.TypeSwitchedReleaseEntry.borrowed_formal_never_eligible
#print axioms QCore.TypeSwitchedReleaseEntry.missing_otherwise_never_eligible
#print axioms QCore.TypeSwitchedReleaseEntry.withdrawn_callbacks_never_eligible
#print axioms QCore.TypeSwitchedReleaseEntry.other_side_clauses_never_eligible
#print axioms QCore.TypeSwitchedReleaseEntry.eligible_implies_released_formal
#print axioms QCore.TypeSwitchedReleaseEntry.arms_withdrawn_does_not_block_self_entry
#print axioms QCore.TypeSwitchedReleaseEntry.matching_safe_wrapper_discharges
#print axioms QCore.TypeSwitchedReleaseEntry.double_release_stays_unsafe
#print axioms QCore.TypeSwitchedReleaseEntry.unmatched_exit_never_safe
#print axioms QCore.TypeSwitchedReleaseEntry.unknown_candidate_never_safe
#print axioms QCore.TypeSwitchedReleaseEntry.ineligible_falls_back
#print axioms QCore.TypeSwitchedReleaseEntry.non_released_formal_never_discharges_via_entry
#print axioms QCore.TypeSwitchedReleaseEntry.entry_verdict_vectors_hold
