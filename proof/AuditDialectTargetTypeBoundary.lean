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

import QCore.DialectTargetTypeBoundary

/-! Audited companion to CG30-DIALECTS-FLAGS-TYPES. -/

#print axioms QCore.DialectTargetTypeBoundary.unsupported_dialect_flag_refused
#print axioms QCore.DialectTargetTypeBoundary.unsupported_semantic_flag_refused
#print axioms QCore.DialectTargetTypeBoundary.invalid_or_conflicting_target_refused
#print axioms QCore.DialectTargetTypeBoundary.ilp32_triple_refused
#print axioms QCore.DialectTargetTypeBoundary.ilp32_abi_overrides_and_refuses_any_triple
#print axioms QCore.DialectTargetTypeBoundary.complex_extension_always_refused
#print axioms QCore.DialectTargetTypeBoundary.uncontracted_vector_extension_refused
#print axioms QCore.DialectTargetTypeBoundary.bit_precise_extension_always_refused
#print axioms QCore.DialectTargetTypeBoundary.fixed_point_extension_always_refused
#print axioms QCore.DialectTargetTypeBoundary.c23_difference_refused_under_c23_and_c2y
#print axioms QCore.DialectTargetTypeBoundary.digit_separator_refused_under_c23_and_c2y
#print axioms QCore.DialectTargetTypeBoundary.extension_refusal_preserves_violated
#print axioms QCore.DialectTargetTypeBoundary.standard_c11_lp64_and_llp64_certify_safe
#print axioms QCore.DialectTargetTypeBoundary.safe_requires_admitted_boundary
#print axioms QCore.DialectTargetTypeBoundary.alignment_with_identity_admit_data_model
#print axioms QCore.DialectTargetTypeBoundary.alignment_with_identity_evidence_separation
#print axioms QCore.DialectTargetTypeBoundary.alignment_with_identity_target_separation
