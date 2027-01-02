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

import QCore.CallArgumentNonStatement

/-! Audited Lean companion to card W44-CALL-ARGUMENT-NON-STATEMENT.

Proves fail-closed admission, obligation ordering, and base-liveness soundness
for contracted borrowed-argument calls in non-statement positions (`return`
expressions, branch conditions, and `for` init/condition/increment clauses).
-/

#print axioms QCore.CallArgumentNonStatement.lowerNonStatement_some_iff
#print axioms QCore.CallArgumentNonStatement.non_gate_refusal_stays_refused
#print axioms QCore.CallArgumentNonStatement.descriptor_read_refused
#print axioms QCore.CallArgumentNonStatement.uncontracted_callee_refused
#print axioms QCore.CallArgumentNonStatement.custody_position_refused
#print axioms QCore.CallArgumentNonStatement.releasing_actual_refused
#print axioms QCore.CallArgumentNonStatement.owned_actual_refused
#print axioms QCore.CallArgumentNonStatement.out_actual_refused
#print axioms QCore.CallArgumentNonStatement.untyped_actual_refused
#print axioms QCore.CallArgumentNonStatement.reallocated_result_refused
#print axioms QCore.CallArgumentNonStatement.admitted_actual_is_borrowed_or_tail
#print axioms QCore.CallArgumentNonStatement.reads_precede_call_in_non_return
#print axioms QCore.CallArgumentNonStatement.reads_precede_call_and_exit_in_return
#print axioms QCore.CallArgumentNonStatement.released_base_is_accused
#print axioms QCore.CallArgumentNonStatement.unchecked_nullable_base_not_safe
#print axioms QCore.CallArgumentNonStatement.known_null_base_not_safe
#print axioms QCore.CallArgumentNonStatement.live_or_unbound_bases_are_safe
#print axioms QCore.CallArgumentNonStatement.return_borrowed_member_read_safe
#print axioms QCore.CallArgumentNonStatement.branch_condition_borrowed_member_read_safe
#print axioms QCore.CallArgumentNonStatement.for_init_borrowed_member_read_safe
#print axioms QCore.CallArgumentNonStatement.for_condition_borrowed_member_read_safe
#print axioms QCore.CallArgumentNonStatement.for_increment_borrowed_member_read_safe
