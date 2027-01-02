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

import QCore.IndexTraversalDescriptorPredicate

/-! Card **W43-INDEX-TRAVERSAL-DESCRIPTOR-PREDICATE**: audit of the
custody-carrying descriptor predicate on the traversal scalar-fact join,
unbound scalar copy, and target-free scalar return rules. -/

#print axioms QCore.IndexTraversalDescriptorPredicate.descriptor_never_custody_free_scalar
#print axioms QCore.IndexTraversalDescriptorPredicate.non_descriptor_declared_scalar_is_custody_free
#print axioms QCore.IndexTraversalDescriptorPredicate.descriptor_one_sided_join_left_never_drops
#print axioms QCore.IndexTraversalDescriptorPredicate.descriptor_one_sided_join_right_never_drops
#print axioms QCore.IndexTraversalDescriptorPredicate.descriptor_target_free_join_marks_unknown
#print axioms QCore.IndexTraversalDescriptorPredicate.ordinary_scalar_one_sided_target_free_join_drops
#print axioms QCore.IndexTraversalDescriptorPredicate.targeted_binding_one_sided_join_never_drops
#print axioms QCore.IndexTraversalDescriptorPredicate.descriptor_unbound_copy_refuses_as_source
#print axioms QCore.IndexTraversalDescriptorPredicate.descriptor_unbound_copy_refuses_as_dest
#print axioms QCore.IndexTraversalDescriptorPredicate.ordinary_scalar_unbound_copy_admitted
#print axioms QCore.IndexTraversalDescriptorPredicate.bound_copy_preserves_binding
#print axioms QCore.IndexTraversalDescriptorPredicate.descriptor_return_never_treated_as_no_custody
#print axioms QCore.IndexTraversalDescriptorPredicate.descriptor_target_free_return_refuses_custody_free_shortcut
#print axioms QCore.IndexTraversalDescriptorPredicate.ordinary_scalar_target_free_return_is_no_custody
#print axioms QCore.IndexTraversalDescriptorPredicate.targeted_binding_return_never_no_custody
#print axioms QCore.IndexTraversalDescriptorPredicate.recursion_combination_preserves_descriptor_exclusion
