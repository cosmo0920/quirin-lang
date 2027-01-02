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

import QCore.BorrowEndingPrecision

/-! Audited companion to `BORROW-ENDING-PRECISION` (rule 12y). -/

-- Verdict lattice helpers.
#print axioms QCore.BorrowEndingPrecision.joinStatus_safe_left
#print axioms QCore.BorrowEndingPrecision.joinStatus_safe_right
#print axioms QCore.BorrowEndingPrecision.joinStatus_unknown_never_safe
#print axioms QCore.BorrowEndingPrecision.joinStatus_unsafe_never_safe

-- Sticky refusal and trace composition.
#print axioms QCore.BorrowEndingPrecision.run_append
#print axioms QCore.BorrowEndingPrecision.step_keeps_refused
#print axioms QCore.BorrowEndingPrecision.run_keeps_refused

-- Admitted family membership and preservation.
#print axioms QCore.BorrowEndingPrecision.in_own_family
#print axioms QCore.BorrowEndingPrecision.alias_in_family
#print axioms QCore.BorrowEndingPrecision.nested_child_in_parent_family
#print axioms QCore.BorrowEndingPrecision.non_borrow_not_in_family
#print axioms QCore.BorrowEndingPrecision.mutation_none_preserves_borrow
#print axioms QCore.BorrowEndingPrecision.scalar_only_call_preserves_borrow
#print axioms QCore.BorrowEndingPrecision.in_family_call_preserves_borrow
#print axioms QCore.BorrowEndingPrecision.in_family_store_preserves_borrow

-- Fail-closed termination outside admitted family and branch-join soundness.
#print axioms QCore.BorrowEndingPrecision.outside_family_call_ends_borrow
#print axioms QCore.BorrowEndingPrecision.parent_call_ends_borrow
#print axioms QCore.BorrowEndingPrecision.outside_family_store_ends_borrow
#print axioms QCore.BorrowEndingPrecision.unseen_actual_call_ends_borrow
#print axioms QCore.BorrowEndingPrecision.unseen_store_ends_borrow
#print axioms QCore.BorrowEndingPrecision.joinState_preserves_ended_left
#print axioms QCore.BorrowEndingPrecision.joinState_preserves_ended_right
#print axioms QCore.BorrowEndingPrecision.use_after_ended_is_refused
#print axioms QCore.BorrowEndingPrecision.safe_path_never_uses_ended_borrow
#print axioms QCore.BorrowEndingPrecision.use_after_outside_call_never_safe

-- Concrete conformance witness.
#print axioms QCore.BorrowEndingPrecision.concrete_borrow_ending_precision_witness
