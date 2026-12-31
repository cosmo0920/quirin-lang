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

import QCore.ContractRequireBundle

#print axioms QCore.ContractRequireBundle.lookupUnique_sound
#print axioms QCore.ContractRequireBundle.lookupUnique_unknown_refused
#print axioms QCore.ContractRequireBundle.lookupUnique_duplicate_refused
#print axioms QCore.ContractRequireBundle.checkSignature_arity_mismatch_refused
#print axioms QCore.ContractRequireBundle.checkSignature_return_mismatch_refused
#print axioms QCore.ContractRequireBundle.alias_bundle_name_refused
#print axioms QCore.ContractRequireBundle.cycle_member_refused
#print axioms QCore.ContractRequireBundle.fuel_exhausted_refused
#print axioms QCore.ContractRequireBundle.checkNoDuplicateClauses_sound
#print axioms QCore.ContractRequireBundle.checkNoDuplicateClauses_refuses_duplicate
#print axioms QCore.ContractRequireBundle.expandBundle_invariants
#print axioms QCore.ContractRequireBundle.expanded_never_grants_call_permission
#print axioms QCore.ContractRequireBundle.expanded_never_emits_executable_marker
#print axioms QCore.ContractRequireBundle.expanded_preserves_provenance
#print axioms QCore.ContractRequireBundle.expandItems_leaf_exact_order
#print axioms QCore.ContractRequireBundle.expandItems_leaf_preserves_clause_identities
