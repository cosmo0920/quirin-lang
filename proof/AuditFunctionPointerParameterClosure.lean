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

import QCore.FunctionPointerParameterClosure

/-! Audited Lean companion to card **CG11-FUNCTION-POINTER-PARAMETER-CLOSURE**
(`crates/qcore-c-gateway/src/typed_field_access.rs`,
`crates/qcore-c-gateway/src/borrowed_actual.rs`,
`crates/qcore-c-gateway/src/legacy_c.rs`).

Every theorem below must depend only on standard Lean axioms (`propext`,
`Classical.choice`, `Quot.sound`) with zero `sorry` and zero project axioms. -/

#print axioms QCore.FunctionPointerParameterClosure.readParams_readable_iff
#print axioms QCore.FunctionPointerParameterClosure.malformed_refuses_all
#print axioms QCore.FunctionPointerParameterClosure.funcPtr_recorded_as_opaque
#print axioms QCore.FunctionPointerParameterClosure.funcPtr_before_preserves_siblings
#print axioms QCore.FunctionPointerParameterClosure.funcPtr_after_preserves_siblings
#print axioms QCore.FunctionPointerParameterClosure.sibling_neverBound_preserved_with_funcPtr
#print axioms QCore.FunctionPointerParameterClosure.declaratorFacts_agrees_with_readParams
#print axioms QCore.FunctionPointerParameterClosure.funcPtr_omitted_from_declaratorFacts
#print axioms QCore.FunctionPointerParameterClosure.unguarded_fp_call_never_safe
#print axioms QCore.FunctionPointerParameterClosure.store_fp_into_tracked_never_safe
#print axioms QCore.FunctionPointerParameterClosure.freed_and_nullable_bases_never_safe
#print axioms QCore.FunctionPointerParameterClosure.witness_fp_after_sibling_safe
#print axioms QCore.FunctionPointerParameterClosure.witness_fp_before_sibling_safe
#print axioms QCore.FunctionPointerParameterClosure.witness_variadic_fp_sibling_safe
#print axioms QCore.FunctionPointerParameterClosure.witness_malformed_fp_refused
#print axioms QCore.FunctionPointerParameterClosure.witness_unguarded_call_unknown
#print axioms QCore.FunctionPointerParameterClosure.witness_tracked_store_unknown
