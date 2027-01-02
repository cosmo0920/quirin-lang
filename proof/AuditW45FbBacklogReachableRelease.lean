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

import QCore.W45FbBacklogReachableRelease

/-! Audited companion to `W45-FB-BACKLOG-REACHABLE-RELEASE`. -/

-- Verdict lattice.
#print axioms QCore.W45FbBacklogReachableRelease.joinStatus_safe_left
#print axioms QCore.W45FbBacklogReachableRelease.joinStatus_safe_right
#print axioms QCore.W45FbBacklogReachableRelease.joinStatus_unknown_never_safe
#print axioms QCore.W45FbBacklogReachableRelease.joinStatus_unknown_left_never_safe
#print axioms QCore.W45FbBacklogReachableRelease.joinStatus_comm

-- Container roots, `ElementsReleased` gate, and v1 `Borrowed` refusal.
#print axioms QCore.W45FbBacklogReachableRelease.requiredFormalRoots_unnamed_withholds
#print axioms QCore.W45FbBacklogReachableRelease.requiredFormalRoots_cons_nonempty
#print axioms QCore.W45FbBacklogReachableRelease.plain_borrowed_refuses_formal_reachable_release
#print axioms QCore.W45FbBacklogReachableRelease.plain_borrowed_refuses_unnamed_reachable_release
#print axioms QCore.W45FbBacklogReachableRelease.checked_borrowed_spec_withdrawn_on_formal_release
#print axioms QCore.W45FbBacklogReachableRelease.checked_borrowed_spec_withdrawn_on_unnamed_release
#print axioms QCore.W45FbBacklogReachableRelease.checked_borrowed_spec_established_when_no_release

-- Derived `ElementsReleased` attachment and OB-6 / OB-7 / OB-10 caller model.
#print axioms QCore.W45FbBacklogReachableRelease.formal_drain_derives_elements_released
#print axioms QCore.W45FbBacklogReachableRelease.unnamed_drain_withholds_summary
#print axioms QCore.W45FbBacklogReachableRelease.withheld_callee_fails_closed
#print axioms QCore.W45FbBacklogReachableRelease.ob6_borrowed_use_after_elements_released_fails_closed
#print axioms QCore.W45FbBacklogReachableRelease.ob6_release_after_elements_released_fails_closed
#print axioms QCore.W45FbBacklogReachableRelease.ob7_ob10_clean_exit_after_elements_released_safe

-- Unlinked / nested member release through a borrowed queue formal.
#print axioms QCore.W45FbBacklogReachableRelease.nested_member_release_fails_closed

-- Concrete conformance witness.
#print axioms QCore.W45FbBacklogReachableRelease.concrete_w45_fb_backlog_reachable_release_witness
