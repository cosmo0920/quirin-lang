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

import QCore.IndexTraversalConditionWrite

/-! Audited Lean companion to card W43-INDEX-TRAVERSAL-CONDITION-WRITE. -/

#print axioms QCore.IndexTraversalConditionWrite.call_in_condition_refuses
#print axioms QCore.IndexTraversalConditionWrite.braces_in_condition_refuses
#print axioms QCore.IndexTraversalConditionWrite.unsequenced_write_refuses
#print axioms QCore.IndexTraversalConditionWrite.other_kind_refuses
#print axioms QCore.IndexTraversalConditionWrite.untyped_target_refuses
#print axioms QCore.IndexTraversalConditionWrite.disallowed_target_refuses
#print axioms QCore.IndexTraversalConditionWrite.untyped_read_refuses
#print axioms QCore.IndexTraversalConditionWrite.descriptor_pointer_step_refuses
#print axioms QCore.IndexTraversalConditionWrite.fixed_formal_pointer_step_refuses
#print axioms QCore.IndexTraversalConditionWrite.formal_local_scalar_assign_refuses
#print axioms QCore.IndexTraversalConditionWrite.descriptor_local_scalar_assign_refuses
#print axioms QCore.IndexTraversalConditionWrite.deref_obligation_precedes_pointer_step
#print axioms QCore.IndexTraversalConditionWrite.local_scalar_assign_reads_before_forgetting
#print axioms QCore.IndexTraversalConditionWrite.unbound_pointer_deref_step_is_clean
#print axioms QCore.IndexTraversalConditionWrite.released_pointer_deref_is_diagnosed
#print axioms QCore.IndexTraversalConditionWrite.tracked_sole_identity_step_refuses
#print axioms QCore.IndexTraversalConditionWrite.local_scalar_assign_released_deref_diagnosed
#print axioms QCore.IndexTraversalConditionWrite.scalar_step_preserves_pointer_custody
#print axioms QCore.IndexTraversalConditionWrite.desugared_condition_preserves_short_circuit_writes
#print axioms QCore.IndexTraversalConditionWrite.admission_vectors_hold
