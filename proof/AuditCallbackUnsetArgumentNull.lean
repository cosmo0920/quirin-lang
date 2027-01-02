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

import QCore.CallbackUnsetArgumentNull

/-! Audited companion to `CALLBACK-UNSET-ARGUMENT-NULL`. -/

-- Verdict lattice helpers.
#print axioms QCore.CallbackUnsetArgumentNull.joinStatus_safe_left
#print axioms QCore.CallbackUnsetArgumentNull.joinStatus_unknown_never_safe

-- Closed-set setter argument nullability derivation.
#print axioms QCore.CallbackUnsetArgumentNull.unset_arg_is_suppliedNullable
#print axioms QCore.CallbackUnsetArgumentNull.any_nullable_reg_is_suppliedNullable
#print axioms QCore.CallbackUnsetArgumentNull.any_open_reg_is_suppliedNullable
#print axioms QCore.CallbackUnsetArgumentNull.all_nonnull_nonempty_is_supplied
#print axioms QCore.CallbackUnsetArgumentNull.adding_nullable_never_strengthens
#print axioms QCore.CallbackUnsetArgumentNull.adding_open_never_strengthens

-- Fail-closed refusal of non-null requirements against unset/nullable arguments.
#print axioms QCore.CallbackUnsetArgumentNull.unset_arg_refuses_nonnull_candidate
#print axioms QCore.CallbackUnsetArgumentNull.nullable_reg_nonnull_candidate_never_safe
#print axioms QCore.CallbackUnsetArgumentNull.unset_arg_nonnull_candidate_never_safe
#print axioms QCore.CallbackUnsetArgumentNull.unset_marking_never_admits_more

-- Positive controls: nullable-accepting, borrowed, and all-nonnull closed registrations.
#print axioms QCore.CallbackUnsetArgumentNull.nullable_accepting_candidate_at_unset_arg_is_safe
#print axioms QCore.CallbackUnsetArgumentNull.borrowed_candidate_at_unset_arg_is_safe
#print axioms QCore.CallbackUnsetArgumentNull.all_nonnull_regs_admit_nonnull_candidate

-- Call-site null-guard discipline for callback and optional argument.
#print axioms QCore.CallbackUnsetArgumentNull.unguarded_callback_never_safe
#print axioms QCore.CallbackUnsetArgumentNull.null_callback_never_safe
#print axioms QCore.CallbackUnsetArgumentNull.null_arg_to_nonnull_requirement_never_safe
#print axioms QCore.CallbackUnsetArgumentNull.unguarded_nullable_arg_to_nonnull_requirement_never_safe
#print axioms QCore.CallbackUnsetArgumentNull.guarded_callback_and_guarded_arg_is_safe
#print axioms QCore.CallbackUnsetArgumentNull.guarded_callback_and_nullable_accepting_arg_is_safe

-- Concrete conformance witness.
#print axioms QCore.CallbackUnsetArgumentNull.concrete_callback_unset_argument_null_witness
