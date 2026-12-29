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
import QCore.DeclarationBody
import QCore.Vectors.DeclarationBodyVectors

-- Follow-up SOURCE-DECLARATION-BODY-TOKENS-UNREAD (row R07).
#print axioms QCore.DeclarationBody.skip_is_optional
#print axioms QCore.DeclarationBody.settle_derives
#print axioms QCore.DeclarationBody.settle_finished
#print axioms QCore.DeclarationBody.run_derives
#print axioms QCore.DeclarationBody.reading_derives
#print axioms QCore.DeclarationBody.step_wants_ordinary
#print axioms QCore.DeclarationBody.step_never_wants
#print axioms QCore.DeclarationBody.step_refuses
#print axioms QCore.DeclarationBody.derives_none
#print axioms QCore.DeclarationBody.other_is_never_read
#print axioms QCore.DeclarationBody.run_refused_le
#print axioms QCore.DeclarationBody.run_refusal_stands
#print axioms QCore.DeclarationBody.refusal_ignores_what_follows
#print axioms QCore.DeclarationBody.derives_split
#print axioms QCore.DeclarationBody.derives_one
#print axioms QCore.DeclarationBody.constant_shape
#print axioms QCore.DeclarationBody.alias_shape
#print axioms QCore.DeclarationBody.condition_shape
#print axioms QCore.DeclarationBody.repeated_member_is_refused
#print axioms QCore.DeclarationBody.incomplete_resource_is_refused
#print axioms QCore.DeclarationBody.repeated_clause_is_refused
-- Follow-up SOURCE-STATEMENT-HEAD-TOKENS-UNREAD (row R07).
#print axioms QCore.DeclarationBody.body_ends_the_head
#print axioms QCore.DeclarationBody.derives_cons
#print axioms QCore.DeclarationBody.derives_name
#print axioms QCore.DeclarationBody.derives_bound
#print axioms QCore.DeclarationBody.lock_shape
#print axioms QCore.DeclarationBody.loop_shape
#print axioms QCore.DeclarationBody.task_local_shape
#print axioms QCore.DeclarationBody.derives_body
#print axioms QCore.DeclarationBody.derives_scope_words
#print axioms QCore.DeclarationBody.derives_scope_clause
#print axioms QCore.DeclarationBody.scope_shape

#print axioms QCore.Vectors.DeclarationBodyVectors.constant_0_vectors_hold
#print axioms QCore.Vectors.DeclarationBodyVectors.constant_0_vectors_count
#print axioms QCore.Vectors.DeclarationBodyVectors.constant_1_vectors_hold
#print axioms QCore.Vectors.DeclarationBodyVectors.constant_1_vectors_count
#print axioms QCore.Vectors.DeclarationBodyVectors.constant_2_vectors_hold
#print axioms QCore.Vectors.DeclarationBodyVectors.constant_2_vectors_count
#print axioms QCore.Vectors.DeclarationBodyVectors.constant_3_vectors_hold
#print axioms QCore.Vectors.DeclarationBodyVectors.constant_3_vectors_count
#print axioms QCore.Vectors.DeclarationBodyVectors.alias_0_vectors_hold
#print axioms QCore.Vectors.DeclarationBodyVectors.alias_0_vectors_count
#print axioms QCore.Vectors.DeclarationBodyVectors.alias_1_vectors_hold
#print axioms QCore.Vectors.DeclarationBodyVectors.alias_1_vectors_count
#print axioms QCore.Vectors.DeclarationBodyVectors.alias_2_vectors_hold
#print axioms QCore.Vectors.DeclarationBodyVectors.alias_2_vectors_count
#print axioms QCore.Vectors.DeclarationBodyVectors.alias_3_vectors_hold
#print axioms QCore.Vectors.DeclarationBodyVectors.alias_3_vectors_count
#print axioms QCore.Vectors.DeclarationBodyVectors.alias_4_vectors_hold
#print axioms QCore.Vectors.DeclarationBodyVectors.alias_4_vectors_count
#print axioms QCore.Vectors.DeclarationBodyVectors.alias_5_vectors_hold
#print axioms QCore.Vectors.DeclarationBodyVectors.alias_5_vectors_count
#print axioms QCore.Vectors.DeclarationBodyVectors.alias_6_vectors_hold
#print axioms QCore.Vectors.DeclarationBodyVectors.alias_6_vectors_count
#print axioms QCore.Vectors.DeclarationBodyVectors.alias_7_vectors_hold
#print axioms QCore.Vectors.DeclarationBodyVectors.alias_7_vectors_count
#print axioms QCore.Vectors.DeclarationBodyVectors.error_0_vectors_hold
#print axioms QCore.Vectors.DeclarationBodyVectors.error_0_vectors_count
#print axioms QCore.Vectors.DeclarationBodyVectors.error_1_vectors_hold
#print axioms QCore.Vectors.DeclarationBodyVectors.error_1_vectors_count
#print axioms QCore.Vectors.DeclarationBodyVectors.error_2_vectors_hold
#print axioms QCore.Vectors.DeclarationBodyVectors.error_2_vectors_count
#print axioms QCore.Vectors.DeclarationBodyVectors.error_3_vectors_hold
#print axioms QCore.Vectors.DeclarationBodyVectors.error_3_vectors_count
#print axioms QCore.Vectors.DeclarationBodyVectors.error_4_vectors_hold
#print axioms QCore.Vectors.DeclarationBodyVectors.error_4_vectors_count
#print axioms QCore.Vectors.DeclarationBodyVectors.resource_0_vectors_hold
#print axioms QCore.Vectors.DeclarationBodyVectors.resource_0_vectors_count
#print axioms QCore.Vectors.DeclarationBodyVectors.resource_1_vectors_hold
#print axioms QCore.Vectors.DeclarationBodyVectors.resource_1_vectors_count
#print axioms QCore.Vectors.DeclarationBodyVectors.resource_2_vectors_hold
#print axioms QCore.Vectors.DeclarationBodyVectors.resource_2_vectors_count
#print axioms QCore.Vectors.DeclarationBodyVectors.resource_3_vectors_hold
#print axioms QCore.Vectors.DeclarationBodyVectors.resource_3_vectors_count
#print axioms QCore.Vectors.DeclarationBodyVectors.resource_4_vectors_hold
#print axioms QCore.Vectors.DeclarationBodyVectors.resource_4_vectors_count
#print axioms QCore.Vectors.DeclarationBodyVectors.resource_5_vectors_hold
#print axioms QCore.Vectors.DeclarationBodyVectors.resource_5_vectors_count
#print axioms QCore.Vectors.DeclarationBodyVectors.resource_6_vectors_hold
#print axioms QCore.Vectors.DeclarationBodyVectors.resource_6_vectors_count
#print axioms QCore.Vectors.DeclarationBodyVectors.resource_7_vectors_hold
#print axioms QCore.Vectors.DeclarationBodyVectors.resource_7_vectors_count
#print axioms QCore.Vectors.DeclarationBodyVectors.resource_8_vectors_hold
#print axioms QCore.Vectors.DeclarationBodyVectors.resource_8_vectors_count
#print axioms QCore.Vectors.DeclarationBodyVectors.externTail_0_vectors_hold
#print axioms QCore.Vectors.DeclarationBodyVectors.externTail_0_vectors_count
#print axioms QCore.Vectors.DeclarationBodyVectors.externTail_1_vectors_hold
#print axioms QCore.Vectors.DeclarationBodyVectors.externTail_1_vectors_count
#print axioms QCore.Vectors.DeclarationBodyVectors.externTail_2_vectors_hold
#print axioms QCore.Vectors.DeclarationBodyVectors.externTail_2_vectors_count
#print axioms QCore.Vectors.DeclarationBodyVectors.parameters_0_vectors_hold
#print axioms QCore.Vectors.DeclarationBodyVectors.parameters_0_vectors_count
#print axioms QCore.Vectors.DeclarationBodyVectors.condition_0_vectors_hold
#print axioms QCore.Vectors.DeclarationBodyVectors.condition_0_vectors_count
#print axioms QCore.Vectors.DeclarationBodyVectors.statement_0_vectors_hold
#print axioms QCore.Vectors.DeclarationBodyVectors.statement_0_vectors_count
#print axioms QCore.Vectors.DeclarationBodyVectors.drop_0_vectors_hold
#print axioms QCore.Vectors.DeclarationBodyVectors.drop_0_vectors_count
#print axioms QCore.Vectors.DeclarationBodyVectors.drop_1_vectors_hold
#print axioms QCore.Vectors.DeclarationBodyVectors.drop_1_vectors_count
#print axioms QCore.Vectors.DeclarationBodyVectors.drop_2_vectors_hold
#print axioms QCore.Vectors.DeclarationBodyVectors.drop_2_vectors_count
#print axioms QCore.Vectors.DeclarationBodyVectors.move_0_vectors_hold
#print axioms QCore.Vectors.DeclarationBodyVectors.move_0_vectors_count
#print axioms QCore.Vectors.DeclarationBodyVectors.move_1_vectors_hold
#print axioms QCore.Vectors.DeclarationBodyVectors.move_1_vectors_count
#print axioms QCore.Vectors.DeclarationBodyVectors.discharge_0_vectors_hold
#print axioms QCore.Vectors.DeclarationBodyVectors.discharge_0_vectors_count
#print axioms QCore.Vectors.DeclarationBodyVectors.block_0_vectors_hold
#print axioms QCore.Vectors.DeclarationBodyVectors.block_0_vectors_count
#print axioms QCore.Vectors.DeclarationBodyVectors.region_0_vectors_hold
#print axioms QCore.Vectors.DeclarationBodyVectors.region_0_vectors_count
#print axioms QCore.Vectors.DeclarationBodyVectors.scope_0_vectors_hold
#print axioms QCore.Vectors.DeclarationBodyVectors.scope_0_vectors_count
#print axioms QCore.Vectors.DeclarationBodyVectors.scope_1_vectors_hold
#print axioms QCore.Vectors.DeclarationBodyVectors.scope_1_vectors_count
#print axioms QCore.Vectors.DeclarationBodyVectors.scope_2_vectors_hold
#print axioms QCore.Vectors.DeclarationBodyVectors.scope_2_vectors_count
#print axioms QCore.Vectors.DeclarationBodyVectors.scope_3_vectors_hold
#print axioms QCore.Vectors.DeclarationBodyVectors.scope_3_vectors_count
#print axioms QCore.Vectors.DeclarationBodyVectors.scope_4_vectors_hold
#print axioms QCore.Vectors.DeclarationBodyVectors.scope_4_vectors_count
#print axioms QCore.Vectors.DeclarationBodyVectors.lock_0_vectors_hold
#print axioms QCore.Vectors.DeclarationBodyVectors.lock_0_vectors_count
#print axioms QCore.Vectors.DeclarationBodyVectors.lock_1_vectors_hold
#print axioms QCore.Vectors.DeclarationBodyVectors.lock_1_vectors_count
#print axioms QCore.Vectors.DeclarationBodyVectors.loop_0_vectors_hold
#print axioms QCore.Vectors.DeclarationBodyVectors.loop_0_vectors_count
#print axioms QCore.Vectors.DeclarationBodyVectors.loop_1_vectors_hold
#print axioms QCore.Vectors.DeclarationBodyVectors.loop_1_vectors_count
#print axioms QCore.Vectors.DeclarationBodyVectors.loop_2_vectors_hold
#print axioms QCore.Vectors.DeclarationBodyVectors.loop_2_vectors_count
#print axioms QCore.Vectors.DeclarationBodyVectors.loop_3_vectors_hold
#print axioms QCore.Vectors.DeclarationBodyVectors.loop_3_vectors_count
#print axioms QCore.Vectors.DeclarationBodyVectors.loop_4_vectors_hold
#print axioms QCore.Vectors.DeclarationBodyVectors.loop_4_vectors_count
#print axioms QCore.Vectors.DeclarationBodyVectors.loop_5_vectors_hold
#print axioms QCore.Vectors.DeclarationBodyVectors.loop_5_vectors_count
#print axioms QCore.Vectors.DeclarationBodyVectors.taskLocal_0_vectors_hold
#print axioms QCore.Vectors.DeclarationBodyVectors.taskLocal_0_vectors_count
