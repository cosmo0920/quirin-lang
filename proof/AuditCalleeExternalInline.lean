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

import QCore.CalleeExternalInline

/-! Audited companion to `W44-CALLEE-EXTERNAL-INLINE-DEFINITION`. -/

-- Specifier classification and summary-publication gate theorems.
#print axioms QCore.CalleeExternalInline.bare_inline_is_external_inline
#print axioms QCore.CalleeExternalInline.extern_inline_is_external_inline
#print axioms QCore.CalleeExternalInline.prior_inline_decl_without_static_is_external_inline
#print axioms QCore.CalleeExternalInline.static_inline_has_internal_linkage
#print axioms QCore.CalleeExternalInline.static_inline_not_external_inline
#print axioms QCore.CalleeExternalInline.external_inline_never_admits_summary_publication
#print axioms QCore.CalleeExternalInline.unselected_non_static_never_admits_summary_publication
#print axioms QCore.CalleeExternalInline.admitted_unselected_always_internal_linkage
#print axioms QCore.CalleeExternalInline.static_inline_admits_summary_publication

-- Verdict lattice helpers.
#print axioms QCore.CalleeExternalInline.joinVerdict_unknown_left
#print axioms QCore.CalleeExternalInline.joinVerdict_unknown_right
#print axioms QCore.CalleeExternalInline.joinVerdict_safe_safe

-- Fail-closed negative control and positive control theorems.
#print axioms QCore.CalleeExternalInline.uncontracted_external_inline_publishes_no_summary
#print axioms QCore.CalleeExternalInline.uncontracted_external_inline_caller_is_unknown
#print axioms QCore.CalleeExternalInline.uncontracted_external_inline_caller_never_safe
#print axioms QCore.CalleeExternalInline.uncontracted_extern_inline_caller_is_unknown
#print axioms QCore.CalleeExternalInline.uncontracted_extern_inline_caller_never_safe
#print axioms QCore.CalleeExternalInline.explicit_contract_governs_even_external_inline
#print axioms QCore.CalleeExternalInline.static_inline_validated_publishes_summary
#print axioms QCore.CalleeExternalInline.static_inline_caller_certifies_safe

-- C11 §6.7.4p7 link-time replacement and concrete conformance witnesses.
#print axioms QCore.CalleeExternalInline.c11_6_7_4_p7_replacement_witness
#print axioms QCore.CalleeExternalInline.concrete_external_inline_boundary_witness
