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

import QCore.RefusedBindingPoison
import QCore.Vectors.RefusedBindingPoisonVectors

/-! Audited companion to gateway rule 10a (`QCore.RefusedBindingPoison`). -/

#print axioms QCore.RefusedBindingPoison.non_plain_not_protected
#print axioms QCore.RefusedBindingPoison.undeclared_not_protected
#print axioms QCore.RefusedBindingPoison.static_local_not_protected
#print axioms QCore.RefusedBindingPoison.file_scope_unconditionally_not_protected
#print axioms QCore.RefusedBindingPoison.address_taken_not_protected
#print axioms QCore.RefusedBindingPoison.block_scope_extern_has_static_duration
#print axioms QCore.RefusedBindingPoison.block_scope_extern_not_protected
#print axioms QCore.RefusedBindingPoison.automatic_iff_no_storage_class
#print axioms QCore.RefusedBindingPoison.prefix_inc_dec_is_write
#print axioms QCore.RefusedBindingPoison.dot_member_is_write
#print axioms QCore.RefusedBindingPoison.postfix_inc_dec_is_write
#print axioms QCore.RefusedBindingPoison.assign_op_is_write
#print axioms QCore.RefusedBindingPoison.comparison_without_prefix_or_dot_is_read
#print axioms QCore.RefusedBindingPoison.unbounded_always_poisons
#print axioms QCore.RefusedBindingPoison.unprotected_always_poisons
#print axioms QCore.RefusedBindingPoison.written_always_poisons
#print axioms QCore.RefusedBindingPoison.spared_iff_all_three_premises

#print axioms QCore.Vectors.RefusedBindingPoisonVectors.frame_protected_vectors_hold
#print axioms QCore.Vectors.RefusedBindingPoisonVectors.frame_protected_vectors_count
#print axioms QCore.Vectors.RefusedBindingPoisonVectors.write_position_vectors_hold
#print axioms QCore.Vectors.RefusedBindingPoisonVectors.write_position_vectors_count
#print axioms QCore.Vectors.RefusedBindingPoisonVectors.poison_decision_vectors_hold
#print axioms QCore.Vectors.RefusedBindingPoisonVectors.poison_decision_vectors_count
#print axioms QCore.Vectors.RefusedBindingPoisonVectors.static_duration_vectors_hold
#print axioms QCore.Vectors.RefusedBindingPoisonVectors.static_duration_vectors_count
