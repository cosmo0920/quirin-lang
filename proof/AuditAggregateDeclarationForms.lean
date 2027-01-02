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

import QCore.AggregateDeclarationForms

/-! Audited companion to card CG14-DECLARATION-FORMS (gateway rules 11f / 38h). -/

-- Aggregate declaration refusal boundary (rule 11f).
#print axioms QCore.AggregateDeclarationForms.multi_declarator_aggregate_refused
#print axioms QCore.AggregateDeclarationForms.non_automatic_storage_class_refused
#print axioms QCore.AggregateDeclarationForms.thread_local_declaration_refused
#print axioms QCore.AggregateDeclarationForms.non_vardecl_refused
#print axioms QCore.AggregateDeclarationForms.missing_or_multiple_init_refused
#print axioms QCore.AggregateDeclarationForms.non_record_non_array_refused
#print axioms QCore.AggregateDeclarationForms.firstUnadmittedLeaf_of_mem_unadmitted
#print axioms QCore.AggregateDeclarationForms.init_list_with_unadmitted_leaf_refused
#print axioms QCore.AggregateDeclarationForms.aggregate_init_with_call_refused
#print axioms QCore.AggregateDeclarationForms.aggregate_copy_from_call_refused

-- Multi-declarator initialized call gate (`legacy_classify.rs`).
#print axioms QCore.AggregateDeclarationForms.initialized_multi_declarator_call_refused
#print axioms QCore.AggregateDeclarationForms.uninitialized_multi_declarator_not_blocked
#print axioms QCore.AggregateDeclarationForms.single_declarator_init_not_blocked

-- Positive controls and rule 38h boundary.
#print axioms QCore.AggregateDeclarationForms.single_auto_custody_free_zero_init_admitted
#print axioms QCore.AggregateDeclarationForms.single_auto_pointer_bearing_zero_init_admitted_guarded
#print axioms QCore.AggregateDeclarationForms.uninitialized_auto_multi_declarator_admitted_noop
#print axioms QCore.AggregateDeclarationForms.initialized_multi_declarator_refused_by_rule_38h

-- Concrete vector table and sticky fail-closed composition.
#print axioms QCore.AggregateDeclarationForms.declaration_vectors_hold
#print axioms QCore.AggregateDeclarationForms.joinVerdict_non_safe_left
#print axioms QCore.AggregateDeclarationForms.joinVerdict_non_safe_right
#print axioms QCore.AggregateDeclarationForms.foldl_joinVerdict_non_safe
#print axioms QCore.AggregateDeclarationForms.functionVerdict_refuses_on_any_refusal
