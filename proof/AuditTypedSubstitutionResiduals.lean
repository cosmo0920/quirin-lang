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

import QCore.TypedSubstitutionResiduals

/-! Audited companion to CG03-TYPED-SUBSTITUTION-RESIDUALS (gateway rule 10u). -/

-- Bridge to QCore.CallInstantiation.substitute.
#print axioms QCore.TypedSubstitutionResiduals.admitted_implies_substitute_some
#print axioms QCore.TypedSubstitutionResiduals.admitted_implies_arity_match
#print axioms QCore.TypedSubstitutionResiduals.admitted_custody_formal_is_identity_or_out_address

-- Residual Class 1: complex places at custody-taking formals.
#print axioms QCore.TypedSubstitutionResiduals.member_place_at_custody_refused
#print axioms QCore.TypedSubstitutionResiduals.subscript_place_at_custody_refused
#print axioms QCore.TypedSubstitutionResiduals.deref_place_at_custody_refused
#print axioms QCore.TypedSubstitutionResiduals.member_place_at_releasing_call_refused
#print axioms QCore.TypedSubstitutionResiduals.subscript_place_at_releasing_call_refused
#print axioms QCore.TypedSubstitutionResiduals.deref_place_at_releasing_call_refused

-- Residual Class 2: non-value-preserving integer-to-pointer cast.
#print axioms QCore.TypedSubstitutionResiduals.int_to_ptr_cast_refused_at_every_mode
#print axioms QCore.TypedSubstitutionResiduals.int_to_ptr_cast_call_refused

-- Residual Class 3: pointer-arithmetic offset.
#print axioms QCore.TypedSubstitutionResiduals.ptr_arithmetic_refused_at_every_mode
#print axioms QCore.TypedSubstitutionResiduals.ptr_arithmetic_call_refused

-- Residual Class 4: mismatched or untyped custody actuals.
#print axioms QCore.TypedSubstitutionResiduals.scalar_data_at_custody_refused
#print axioms QCore.TypedSubstitutionResiduals.scalar_data_at_releasing_call_refused
#print axioms QCore.TypedSubstitutionResiduals.address_at_releasing_refused
#print axioms QCore.TypedSubstitutionResiduals.address_at_releasing_call_refused
#print axioms QCore.TypedSubstitutionResiduals.other_unmodeled_refused_at_every_mode
#print axioms QCore.TypedSubstitutionResiduals.arity_mismatch_refused
#print axioms QCore.TypedSubstitutionResiduals.binding_mismatch_refused
#print axioms QCore.TypedSubstitutionResiduals.any_refused_formal_rejects_whole_call

-- Positive controls and flow violation.
#print axioms QCore.TypedSubstitutionResiduals.value_preserving_ptr_cast_release_admitted
#print axioms QCore.TypedSubstitutionResiduals.plain_pointer_release_admitted
#print axioms QCore.TypedSubstitutionResiduals.value_preserving_ptr_cast_double_release_is_unsafe
#print axioms QCore.TypedSubstitutionResiduals.out_address_admitted

-- Sticky fail-closed function-level composition.
#print axioms QCore.TypedSubstitutionResiduals.joinVerdict_non_safe_left
#print axioms QCore.TypedSubstitutionResiduals.joinVerdict_non_safe_right
#print axioms QCore.TypedSubstitutionResiduals.foldl_joinVerdict_non_safe
#print axioms QCore.TypedSubstitutionResiduals.functionVerdict_refuses_on_any_refusal
