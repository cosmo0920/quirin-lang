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

import QCore.MemberDefinitionIdentity

/-! Card **MEMBER-CLOSURE-DEFINITION-IDENTITY** (gateway rule 12n, amended in
place): a member closure's candidate whose name another unit gives a static
function names its definition (the storing unit's static, by the unit's
identity, or the external function), and a deciding unit reads it by name only
where the name denotes that same definition (C11 6.2.2). An unresolved
definition opens the member. The unit's identity and which definitions are
static are the reading's extraction premise (rule 28), not modelled here. -/

#print axioms QCore.MemberDefinitionIdentity.an_unshared_name_stays_plain
#print axioms QCore.MemberDefinitionIdentity.an_unresolved_definition_opens
#print axioms QCore.MemberDefinitionIdentity.a_qualified_candidate_is_its_definition
#print axioms QCore.MemberDefinitionIdentity.read_by_name_only_where_it_denotes_it
#print axioms QCore.MemberDefinitionIdentity.decided_by_name_only_for_the_same_definition
#print axioms QCore.MemberDefinitionIdentity.another_units_static_is_never_read_by_name
#print axioms QCore.MemberDefinitionIdentity.a_shadowed_external_is_never_read_by_name
#print axioms QCore.MemberDefinitionIdentity.vectors_hold
#print axioms QCore.MemberDefinitionIdentity.resolve_vectors_hold
#print axioms QCore.MemberDefinitionIdentity.static_decl_is_internal
#print axioms QCore.MemberDefinitionIdentity.prior_static_makes_redecl_internal
#print axioms QCore.MemberDefinitionIdentity.external_without_prior_static_is_not_internal
#print axioms QCore.MemberDefinitionIdentity.prior_internal_never_read_by_name_in_other_unit
#print axioms QCore.MemberDefinitionIdentity.linkage_vectors_hold
