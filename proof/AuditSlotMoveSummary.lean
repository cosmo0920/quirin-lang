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

import QCore.SlotMoveSummary

/-! Audited companion to SLOT-MOVE-SUMMARY-INFERENCE: the slot-move summary of a helper forwarding its slot formal (gateway rule 12x, amended). -/

#print axioms QCore.SlotMoveSummary.a_summary_needs_every_mention_forwarded
#print axioms QCore.SlotMoveSummary.a_nullable_summary_needs_every_forward_nullable
#print axioms QCore.SlotMoveSummary.a_published_move_needs_a_validated_nonrecursive_body
#print axioms QCore.SlotMoveSummary.no_passed_through_formal_is_ordinary
#print axioms QCore.SlotMoveSummary.two_moves_are_one
#print axioms QCore.SlotMoveSummary.the_summary_agrees_with_the_declared_clause
#print axioms QCore.SlotMoveSummary.the_helper_keeps_the_slot_and_its_obligation
#print axioms QCore.SlotMoveSummary.a_path_without_a_forward_is_the_failure_arm
#print axioms QCore.SlotMoveSummary.a_null_slot_moves_nothing_through_a_nullable_summary
#print axioms QCore.SlotMoveSummary.a_null_slot_under_a_nonnull_summary_is_refused
#print axioms QCore.SlotMoveSummary.summary_vectors_hold
#print axioms QCore.SlotMoveSummary.agreement_vectors_hold
