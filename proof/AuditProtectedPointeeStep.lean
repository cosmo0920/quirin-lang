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

import QCore.ProtectedPointeeStep
import QCore.Vectors.ProtectedPointeeStepVectors

/-! Card **W43-INDIRECT-PROTECTED-FORMAL-INCREMENT** (gateway rule 41
amended): a `for` clause the formal-mutation gate refused is reconsidered only
when it steps what a protected name designates. A write of the name keeps the
refusal, rule 41's types still decide, an admitted clause rebinds no name, and
a step of the name does. Clang extraction and the Rust/model correspondence
are trust boundary 28's. -/

-- The decision.
#print axioms QCore.Vectors.ProtectedPointeeStepVectors.clause_vectors_hold
#print axioms QCore.ProtectedPointeeStep.reconsidered_operands
#print axioms QCore.ProtectedPointeeStep.a_clause_without_a_pointee_step_keeps_its_refusal
#print axioms QCore.ProtectedPointeeStep.a_name_operand_keeps_the_refusal
#print axioms QCore.ProtectedPointeeStep.an_elsewhere_operand_keeps_the_refusal

-- Rule 41 still types every place.
#print axioms QCore.ProtectedPointeeStep.admitted_operand_is_decided
#print axioms QCore.ProtectedPointeeStep.a_pointer_place_is_never_admitted
#print axioms QCore.ProtectedPointeeStep.a_volatile_place_is_never_admitted

-- What a step writes.
#print axioms QCore.ProtectedPointeeStep.member_step_refines_the_write
#print axioms QCore.ProtectedPointeeStep.a_pointee_step_refines_the_write
#print axioms QCore.ProtectedPointeeStep.a_released_pointee_has_no_step
#print axioms QCore.ProtectedPointeeStep.a_name_step_moves_the_name

-- A whole clause.
#print axioms QCore.ProtectedPointeeStep.a_reconsidered_clause_keeps_identities
#print axioms QCore.ProtectedPointeeStep.an_admitted_clause_keeps_identities

-- A parenthesised member write (card FORMAL-MUTATION-PARENTHESISED-MEMBER-WRITE).
#print axioms QCore.Vectors.ProtectedPointeeStepVectors.statement_vectors_hold
#print axioms QCore.ProtectedPointeeStep.a_reconsidered_statement_is_a_member_assignment
#print axioms QCore.ProtectedPointeeStep.a_name_assignment_keeps_the_refusal
#print axioms QCore.ProtectedPointeeStep.a_pointer_member_keeps_the_refusal
#print axioms QCore.ProtectedPointeeStep.a_writing_value_keeps_the_refusal
#print axioms QCore.ProtectedPointeeStep.parentheses_change_nothing
#print axioms QCore.ProtectedPointeeStep.a_member_write_refines_the_path_write
#print axioms QCore.ProtectedPointeeStep.a_reconsidered_member_write_keeps_identities
#print axioms QCore.ProtectedPointeeStep.a_released_base_has_no_member_write
#print axioms QCore.ProtectedPointeeStep.a_name_assignment_rebinds_the_name

-- A cursor step behind a pointer-to-pointer formal (card FORMAL-MUTATION-POINTER-TO-POINTER-STEP).
#print axioms QCore.Vectors.ProtectedPointeeStepVectors.cursor_step_vectors_hold
#print axioms QCore.ProtectedPointeeStep.a_reconsidered_cursor_step_requirements
#print axioms QCore.ProtectedPointeeStep.an_assignment_cursor_step_keeps_the_refusal
#print axioms QCore.ProtectedPointeeStep.a_name_cursor_step_keeps_the_refusal
#print axioms QCore.ProtectedPointeeStep.a_non_cursor_type_keeps_the_refusal
#print axioms QCore.ProtectedPointeeStep.an_owned_or_aliased_formal_keeps_the_refusal
#print axioms QCore.ProtectedPointeeStep.an_impure_offset_keeps_the_refusal
#print axioms QCore.ProtectedPointeeStep.a_tracked_owner_keeps_the_refusal
#print axioms QCore.ProtectedPointeeStep.cursor_slot_step_preserves_object_identity
#print axioms QCore.ProtectedPointeeStep.cursor_slot_step_keeps_identities
#print axioms QCore.ProtectedPointeeStep.cursor_slot_step_on_released_base_fails
#print axioms QCore.ProtectedPointeeStep.cursor_slot_step_moves_nonzero_offset
#print axioms QCore.ProtectedPointeeStep.cursor_step_withholds_borrowed_summary
