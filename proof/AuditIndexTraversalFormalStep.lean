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

import QCore.IndexTraversalFormalStep

/-! Card **W43-INDEX-TRAVERSAL-FORMAL-STEP**: audit of the narrowed
formal-mutation gate for recognised self-steps on scalar-pointer formals
(`s++`, `++s`, `s += k`, `s = s + k`), proving positive admissions,
fail-closed refusals for out-slot/custody/written-through/released/escaped/
reassigned formals, and custody/caller-slot preservation. -/

#print axioms QCore.IndexTraversalFormalStep.unary_self_step_admitted
#print axioms QCore.IndexTraversalFormalStep.compound_self_step_admitted
#print axioms QCore.IndexTraversalFormalStep.assign_self_step_admitted
#print axioms QCore.IndexTraversalFormalStep.subscript_and_comparison_frame_admitted
#print axioms QCore.IndexTraversalFormalStep.borrowed_contract_formal_step_admitted
#print axioms QCore.IndexTraversalFormalStep.out_slot_formal_refused
#print axioms QCore.IndexTraversalFormalStep.owned_custody_formal_refused
#print axioms QCore.IndexTraversalFormalStep.released_custody_formal_refused
#print axioms QCore.IndexTraversalFormalStep.non_scalar_pointer_formal_refused
#print axioms QCore.IndexTraversalFormalStep.written_through_formal_refused
#print axioms QCore.IndexTraversalFormalStep.released_or_call_actual_formal_refused
#print axioms QCore.IndexTraversalFormalStep.escaped_or_copied_formal_refused
#print axioms QCore.IndexTraversalFormalStep.reassigned_other_in_body_refused
#print axioms QCore.IndexTraversalFormalStep.non_self_step_reassignment_refused
#print axioms QCore.IndexTraversalFormalStep.consumed_step_result_refused
#print axioms QCore.IndexTraversalFormalStep.impure_offset_refused
#print axioms QCore.IndexTraversalFormalStep.admitted_formal_step_preserves_custody_and_caller_slots
#print axioms QCore.IndexTraversalFormalStep.non_self_step_eval_refuses
#print axioms QCore.IndexTraversalFormalStep.unprotected_self_step_reads_no_pointee
#print axioms QCore.IndexTraversalFormalStep.unprotected_self_step_keeps_fixed_formals
