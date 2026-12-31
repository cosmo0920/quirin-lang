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

import QCore.ReviewInheritOwnMarker

/-! Card **W45-REVIEW-INHERIT-OWN-MARKER**: an inheriting declaration may carry
at most one contract-level `requires resource_review_pending(...)` review marker
after `contract inherit PARENT`, deferring the child on its own while leaving an
undeferred parent in force and refusing non-review clauses, duplicate review
markers, or malformed markers fail-closed. -/

-- Fail-closed tail admission.
#print axioms QCore.ReviewInheritOwnMarker.non_review_clause_refused
#print axioms QCore.ReviewInheritOwnMarker.duplicate_review_marker_refused
#print axioms QCore.ReviewInheritOwnMarker.invalid_own_marker_refused

-- Propagation soundness.
#print axioms QCore.ReviewInheritOwnMarker.pending_iff_parent_or_own
#print axioms QCore.ReviewInheritOwnMarker.parent_deferred_implies_child_deferred
#print axioms QCore.ReviewInheritOwnMarker.child_marked_defers_child_leaving_parent_undeferred
#print axioms QCore.ReviewInheritOwnMarker.unmarked_child_equals_plain_inherit
#print axioms QCore.ReviewInheritOwnMarker.grandchild_inherits_own_marker_deferral

-- Agreement up to the child's own marker.
#print axioms QCore.ReviewInheritOwnMarker.admitted_elaboration_agrees_up_to_own_marker
#print axioms QCore.ReviewInheritOwnMarker.agreement_preserves_clause_deferrals
