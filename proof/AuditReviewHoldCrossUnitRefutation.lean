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

import QCore.ReviewHoldCrossUnitRefutation

/-! Card **W45-REVIEW-HOLD-CROSS-UNIT-REFUTATION**: cross-unit refutation of
review-held declarations (gateway rules 10g & 10i as amended, spec §L21.2,
contract spec §C06.1 & §C06.4).

Audited properties:
1. A held declaration refuted by its defining unit under the in-force check
   enters the first-phase cross-unit refutation table, and every cross-unit
   caller whose held verdict is `Pending` is withdrawn to `Unknown`.
2. If no defining unit refutes any held declaration the caller invokes and the
   caller has no standing source reason, the caller stays `Pending`.
3. Cross-unit refutation is monotone in the refutation table, never lowers the
   held verdict, never publishes `Unsafe` from a refutation, and never upgrades
   any non-`Safe` verdict to `Safe`.
4. An empty cross-unit refutation table leaves the single-unit review-standing
   verdict unchanged.

The Rust boundary is pinned by `crates/qcore-audit/src/refuted_contracts.rs`,
`crates/qcore-audit/src/projection.rs`, `crates/qcore-schemas/src/contract.rs`,
and `crates/qcore-audit/tests/pending_review_report.rs`. -/

#print axioms QCore.ReviewHoldCrossUnitRefutation.mem_crossUnitTable_of_heldRefute
#print axioms QCore.ReviewHoldCrossUnitRefutation.mem_crossUnitTable_of_inForceRefute
#print axioms QCore.ReviewHoldCrossUnitRefutation.Caller.caller_calling_refuted_held_decl_is_withdrawn_to_unknown
#print axioms QCore.ReviewHoldCrossUnitRefutation.Caller.caller_of_unrefuted_held_decl_stays_pending
#print axioms QCore.ReviewHoldCrossUnitRefutation.Caller.held_caller_never_published_safe
#print axioms QCore.ReviewHoldCrossUnitRefutation.Caller.cross_unit_refutation_is_monotone_in_table
#print axioms QCore.ReviewHoldCrossUnitRefutation.Caller.cross_unit_refutation_never_upgrades_to_safe
#print axioms QCore.ReviewHoldCrossUnitRefutation.Caller.withdrawal_never_upgrades_non_safe_to_safe
#print axioms QCore.ReviewHoldCrossUnitRefutation.Caller.never_lowers_held_verdict
#print axioms QCore.ReviewHoldCrossUnitRefutation.Caller.never_publishes_unsafe_from_refutation
#print axioms QCore.ReviewHoldCrossUnitRefutation.Caller.empty_table_preserves_caller_verdict
#print axioms QCore.ReviewHoldCrossUnitRefutation.Caller.two_unit_refuted_held_declaration_withdraws_caller
#print axioms QCore.ReviewHoldCrossUnitRefutation.Caller.two_unit_conforming_held_declaration_keeps_caller_pending
