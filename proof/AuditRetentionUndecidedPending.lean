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

import QCore.RetentionUndecidedPending
import QCore.Vectors.RetentionUndecidedPendingVectors

/-! Card **FQ-41** (follow-up RETENTION-UNDECIDED-PENDING; gateway rule 12t
amended in place): a named undecided retention is `Pending`, every other
retention refusal stays `Unknown`, and the join keeps a row with any other
`Unknown` leaf `Unknown` and a row with a violation `Unsafe`; the standing
check publishes a held row `Unknown` beside a reason that would stand and
never `Safe`. The Rust boundary is pinned by
`crates/qcore-c-gateway/tests/retention_undecided_pending.rs` and the
single-source vectors
`crates/qcore-c-gateway/tests/vectors/retention_undecided_pending.vectors.json`. -/

#print axioms QCore.RetentionUndecidedPending.the_retention_reason_is_human_resolvable
#print axioms QCore.RetentionUndecidedPending.the_retention_reason_never_supports_unsafe
#print axioms QCore.RetentionUndecidedPending.a_named_hold_is_pending
#print axioms QCore.RetentionUndecidedPending.a_named_descriptor_hold_is_pending
#print axioms QCore.RetentionUndecidedPending.pending_iff_named
#print axioms QCore.RetentionUndecidedPending.every_other_form_is_unknown
#print axioms QCore.RetentionUndecidedPending.no_form_is_safe
#print axioms QCore.RetentionUndecidedPending.no_form_is_unsafe
#print axioms QCore.RetentionUndecidedPending.an_unread_descriptor_retained_is_unknown
#print axioms QCore.RetentionUndecidedPending.an_unread_descriptor_holder_is_unknown
#print axioms QCore.RetentionUndecidedPending.a_row_with_a_hold_is_never_safe
#print axioms QCore.RetentionUndecidedPending.a_row_with_a_descriptor_hold_is_never_safe
#print axioms QCore.RetentionUndecidedPending.an_unknown_leaf_keeps_the_row_above_pending
#print axioms QCore.RetentionUndecidedPending.a_violation_keeps_the_row_unsafe
#print axioms QCore.RetentionUndecidedPending.pending_only_if_every_leaf_is_a_hold
#print axioms QCore.RetentionUndecidedPending.only_named_holds_make_a_pending_row
#print axioms QCore.RetentionUndecidedPending.a_hold_beside_an_exit_refusal_is_unknown
#print axioms QCore.RetentionUndecidedPending.a_descriptor_hold_beside_an_exit_refusal_is_unknown
#print axioms QCore.RetentionUndecidedPending.a_hold_beside_a_standing_refusal_is_unknown
#print axioms QCore.RetentionUndecidedPending.a_descriptor_hold_beside_a_standing_refusal_is_unknown
#print axioms QCore.RetentionUndecidedPending.an_alleged_violation_behind_a_hold_is_unknown
#print axioms QCore.RetentionUndecidedPending.an_alleged_violation_behind_a_descriptor_hold_is_unknown
#print axioms QCore.RetentionUndecidedPending.a_held_row_is_never_published_safe
#print axioms QCore.RetentionUndecidedPending.a_descriptor_held_row_is_never_published_safe
#print axioms QCore.Vectors.RetentionUndecidedPendingVectors.form_vectors_hold
