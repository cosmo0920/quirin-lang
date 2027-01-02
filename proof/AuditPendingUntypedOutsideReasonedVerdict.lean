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

import QCore.PendingUntypedOutsideReasonedVerdict

/-! Audited companion to `PENDING-UNTYPED-OUTSIDE-REASONEDVERDICT`. -/

-- PendingReason / Category bijection on human-resolvable categories.
#print axioms QCore.PendingUntypedOutsideReasonedVerdict.PendingReason.ofCategory_category
#print axioms QCore.PendingUntypedOutsideReasonedVerdict.PendingReason.category_is_human_resolvable
#print axioms QCore.PendingUntypedOutsideReasonedVerdict.PendingReason.ofCategory_isSome_iff_human_resolvable
#print axioms QCore.PendingUntypedOutsideReasonedVerdict.PendingReason.ofCategory_eq_some_implies_category

-- Read-back fail-closed laws.
#print axioms QCore.PendingUntypedOutsideReasonedVerdict.unreasoned_pending_fails_closed_to_unknown
#print axioms QCore.PendingUntypedOutsideReasonedVerdict.non_human_resolvable_pending_fails_closed_to_unknown
#print axioms QCore.PendingUntypedOutsideReasonedVerdict.typed_pending_reason_preserved
#print axioms QCore.PendingUntypedOutsideReasonedVerdict.read_back_pending_iff_typed_reason
#print axioms QCore.PendingUntypedOutsideReasonedVerdict.read_back_pending_never_safe
#print axioms QCore.PendingUntypedOutsideReasonedVerdict.dropping_reason_never_lowers_verdict
#print axioms QCore.PendingUntypedOutsideReasonedVerdict.folded_unreasoned_pending_at_least_unknown

-- Gateway typed PendingReason parity.
#print axioms QCore.PendingUntypedOutsideReasonedVerdict.gateway_pending_iff_typed_reason

-- Concrete conformance witness.
#print axioms QCore.PendingUntypedOutsideReasonedVerdict.concrete_pending_untyped_witness
