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

import QCore.RouteTConsumerAdmissions

/-! Audited companion to CG01-T-CONSUMER-ADMISSIONS (gateway rule 10r). -/

#print axioms QCore.RouteTConsumerAdmissions.legacy_admission_valid
#print axioms QCore.RouteTConsumerAdmissions.legacy_admits_scalar_op
#print axioms QCore.RouteTConsumerAdmissions.legacy_admits_pointer_op
#print axioms QCore.RouteTConsumerAdmissions.legacy_admits_call
#print axioms QCore.RouteTConsumerAdmissions.legacy_admits_int_literal
#print axioms QCore.RouteTConsumerAdmissions.legacy_admits_string_ptr_decay
#print axioms QCore.RouteTConsumerAdmissions.legacy_admits_acquire_release_body
#print axioms QCore.RouteTConsumerAdmissions.legacy_refuses_floating_literal
#print axioms QCore.RouteTConsumerAdmissions.legacy_refuses_character_literal
#print axioms QCore.RouteTConsumerAdmissions.legacy_refuses_compound_add
#print axioms QCore.RouteTConsumerAdmissions.legacy_refuses_bitwise_xor
#print axioms QCore.RouteTConsumerAdmissions.legacy_refuses_shift_left
#print axioms QCore.RouteTConsumerAdmissions.legacy_refuses_shift_right
#print axioms QCore.RouteTConsumerAdmissions.legacy_refuses_unary_bitnot
#print axioms QCore.RouteTConsumerAdmissions.legacy_refuses_unary_plus
#print axioms QCore.RouteTConsumerAdmissions.legacy_refuses_all_cg01_table_nodes
#print axioms QCore.RouteTConsumerAdmissions.legacy_refuses_any_cg01_node
#print axioms QCore.RouteTConsumerAdmissions.cg02_comma_always_refused
#print axioms QCore.RouteTConsumerAdmissions.cg02_assign_value_always_refused
#print axioms QCore.RouteTConsumerAdmissions.cg02_compound_value_always_refused
#print axioms QCore.RouteTConsumerAdmissions.cg02_inc_dec_value_always_refused
#print axioms QCore.RouteTConsumerAdmissions.conditional_always_refused
#print axioms QCore.RouteTConsumerAdmissions.imaginary_literal_always_refused
#print axioms QCore.RouteTConsumerAdmissions.string_array_init_always_refused
#print axioms QCore.RouteTConsumerAdmissions.floating_local_decl_always_refused
#print axioms QCore.RouteTConsumerAdmissions.invalid_admission_refuses_all
#print axioms QCore.RouteTConsumerAdmissions.storing_node_only_obligation_bearing
#print axioms QCore.RouteTConsumerAdmissions.refused_never_safe
#print axioms QCore.RouteTConsumerAdmissions.checkBody_admitted_iff
#print axioms QCore.RouteTConsumerAdmissions.any_refused_node_forces_unknown
