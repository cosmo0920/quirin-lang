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

import QCore.ReturnCallNullableWrapper

/-! Audited companion to `RETURN-CALL-NULLABLE-WRAPPER`. -/

-- Verdict lattice helpers.
#print axioms QCore.ReturnCallNullableWrapper.joinStatus_safe_left
#print axioms QCore.ReturnCallNullableWrapper.joinStatus_safe_right
#print axioms QCore.ReturnCallNullableWrapper.joinStatus_unknown_never_safe
#print axioms QCore.ReturnCallNullableWrapper.joinStatus_safe_unknown
#print axioms QCore.ReturnCallNullableWrapper.joinStatus_unknown_left

-- Per-exit contract discipline.
#print axioms QCore.ReturnCallNullableWrapper.nonnull_rejects_null_literal
#print axioms QCore.ReturnCallNullableWrapper.nonnull_rejects_owned_nullable
#print axioms QCore.ReturnCallNullableWrapper.nonnull_rejects_ambiguous
#print axioms QCore.ReturnCallNullableWrapper.nonnull_accepts_owned_nonnull
#print axioms QCore.ReturnCallNullableWrapper.nullable_accepts_null_literal
#print axioms QCore.ReturnCallNullableWrapper.nullable_accepts_owned_nullable
#print axioms QCore.ReturnCallNullableWrapper.nullable_accepts_owned_nonnull
#print axioms QCore.ReturnCallNullableWrapper.nullable_rejects_ambiguous

-- Whole-wrapper fail-closed soundness and positive certification.
#print axioms QCore.ReturnCallNullableWrapper.allExitsSatisfy_nonnull_iff
#print axioms QCore.ReturnCallNullableWrapper.any_null_exit_fails_nonnull
#print axioms QCore.ReturnCallNullableWrapper.wrapper_returning_null_never_safe_under_nonnull
#print axioms QCore.ReturnCallNullableWrapper.clean_wrapper_returning_null_is_unknown_under_nonnull
#print axioms QCore.ReturnCallNullableWrapper.propose_nullable_when_owned_and_nullable_exit
#print axioms QCore.ReturnCallNullableWrapper.nullable_wrapper_conflicts_with_nonnull_contract
#print axioms QCore.ReturnCallNullableWrapper.clean_wrapper_certifies_safe_under_nullable
#print axioms QCore.ReturnCallNullableWrapper.prior_refusal_never_promotes_to_safe

-- Concrete negative and positive controls.
#print axioms QCore.ReturnCallNullableWrapper.forward_nullable_callee_under_nonnull_is_unknown
#print axioms QCore.ReturnCallNullableWrapper.forward_nullable_callee_under_nullable_is_safe
#print axioms QCore.ReturnCallNullableWrapper.direct_null_on_error_under_nonnull_is_unknown
#print axioms QCore.ReturnCallNullableWrapper.direct_null_on_error_under_nullable_is_safe
#print axioms QCore.ReturnCallNullableWrapper.null_on_error_and_nullable_callee_under_nonnull_is_unknown
#print axioms QCore.ReturnCallNullableWrapper.null_on_error_and_nullable_callee_under_nullable_is_safe
#print axioms QCore.ReturnCallNullableWrapper.wrapper_with_prior_refusal_stays_unknown

-- Concrete conformance witness.
#print axioms QCore.ReturnCallNullableWrapper.concrete_return_call_nullable_wrapper_witness
