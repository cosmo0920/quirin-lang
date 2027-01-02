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

import QCore.ResultAliasConditionalRetained

/-! Audited companion to `W43-RESULT-ALIAS-CONDITIONAL-AND-RETAINED`. -/

-- Verdict lattice helpers.
#print axioms QCore.ResultAliasConditionalRetained.joinStatus_safe_left
#print axioms QCore.ResultAliasConditionalRetained.joinStatus_safe_right
#print axioms QCore.ResultAliasConditionalRetained.joinStatus_unknown_never_safe
#print axioms QCore.ResultAliasConditionalRetained.joinStatus_unsafe_never_safe
#print axioms QCore.ResultAliasConditionalRetained.joinStatus_safe_unknown
#print axioms QCore.ResultAliasConditionalRetained.joinStatus_safe_unsafe

-- Contract admission boundary theorems.
#print axioms QCore.ResultAliasConditionalRetained.conditional_never_admitted_as_unconditional_alias
#print axioms QCore.ResultAliasConditionalRetained.retained_never_admitted_as_unconditional_alias
#print axioms QCore.ResultAliasConditionalRetained.exact_alias_admitted_by_returnAlias
#print axioms QCore.ResultAliasConditionalRetained.interior_alias_admitted_by_returnInterior

-- Fail-closed negative control theorems.
#print axioms QCore.ResultAliasConditionalRetained.uncontracted_never_safe
#print axioms QCore.ResultAliasConditionalRetained.uncontracted_clean_is_unknown
#print axioms QCore.ResultAliasConditionalRetained.conditional_never_safe_under_any_v1_contract
#print axioms QCore.ResultAliasConditionalRetained.conditional_clean_is_unknown_under_any_v1_contract
#print axioms QCore.ResultAliasConditionalRetained.retained_uncontracted_never_safe
#print axioms QCore.ResultAliasConditionalRetained.retained_return_none_free_never_safe
#print axioms QCore.ResultAliasConditionalRetained.retained_return_none_free_clean_is_unknown
#print axioms QCore.ResultAliasConditionalRetained.free_derived_exact_alias_never_safe
#print axioms QCore.ResultAliasConditionalRetained.free_derived_exact_alias_clean_is_unknown
#print axioms QCore.ResultAliasConditionalRetained.free_derived_interior_alias_never_safe
#print axioms QCore.ResultAliasConditionalRetained.free_derived_interior_alias_clean_is_unsafe

-- Positive control theorems.
#print axioms QCore.ResultAliasConditionalRetained.unconditional_exact_alias_borrow_certifies_safe
#print axioms QCore.ResultAliasConditionalRetained.unconditional_interior_alias_borrow_certifies_safe

-- Concrete conformance witness.
#print axioms QCore.ResultAliasConditionalRetained.concrete_result_alias_conditional_retained_witness
