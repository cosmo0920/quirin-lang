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

import QCore.ExternRouteReviewCategory

/-! Card **W47-EXTERN-ROUTE-REVIEW-CATEGORY**: the checked extern-call route's
`Q023` refusal (`qcore_contract::extern_bridge::pending_review_refusal`)
preserves every review marker's target (`contract` or deferred clause), verbatim
reason, and structural category (`acceptable-as-written-after-review` or
`must-be-rewritten-before-acceptance`, contract spec §C06.1), and never admits a
withheld extern callee.

The Rust boundary is pinned by
`crates/qcore-contract/tests/contract_deferred_review.rs`. -/

#print axioms QCore.ExternRouteReviewCategory.classifyDisposition_rewrite_iff
#print axioms QCore.ExternRouteReviewCategory.classifyDisposition_plain_iff
#print axioms QCore.ExternRouteReviewCategory.disposition_asStr_injective
#print axioms QCore.ExternRouteReviewCategory.rewrite_marker_has_rewrite_category_str
#print axioms QCore.ExternRouteReviewCategory.plain_marker_has_acceptable_category_str
#print axioms QCore.ExternRouteReviewCategory.pendingReviewRefusal_preserves_every_marker
#print axioms QCore.ExternRouteReviewCategory.pendingReviewRefusal_invents_nothing
#print axioms QCore.ExternRouteReviewCategory.pendingReviewRefusal_preserves_clause_target
#print axioms QCore.ExternRouteReviewCategory.pendingReviewRefusal_preserves_contract_target
#print axioms QCore.ExternRouteReviewCategory.pendingReviewRefusal_entry_count
#print axioms QCore.ExternRouteReviewCategory.pendingReviewRefusal_none_when_not_pending
#print axioms QCore.ExternRouteReviewCategory.pending_callee_is_always_refused_Q023
#print axioms QCore.ExternRouteReviewCategory.multi_marker_entries_witness
