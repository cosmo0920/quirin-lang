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

import QCore.K2BuiltinBitCounts

/-! Audited companion to card `K2-BUILTIN-BIT-COUNTS`. -/

-- Four-value verdict lattice properties.
#print axioms QCore.K2BuiltinBitCounts.joinVerdict_unknown_never_safe
#print axioms QCore.K2BuiltinBitCounts.joinVerdict_left_unknown_never_safe
#print axioms QCore.K2BuiltinBitCounts.joinVerdict_unsafe_dominates_left
#print axioms QCore.K2BuiltinBitCounts.joinVerdict_unsafe_dominates_right
#print axioms QCore.K2BuiltinBitCounts.joinVerdict_safe_iff

-- Bit-count builtin zero-UB vs. total pure bitwise loop semantics.
#print axioms QCore.K2BuiltinBitCounts.builtin_undefined_at_zero
#print axioms QCore.K2BuiltinBitCounts.builtin_defined_off_zero
#print axioms QCore.K2BuiltinBitCounts.pureBitwiseClz_zero
#print axioms QCore.K2BuiltinBitCounts.pureBitwiseCtz_zero
#print axioms QCore.K2BuiltinBitCounts.pureLog2Floor_zero
#print axioms QCore.K2BuiltinBitCounts.pureBitwiseClz_agrees_off_zero
#print axioms QCore.K2BuiltinBitCounts.pureBitwiseCtz_agrees_off_zero

-- Fail-closed refusals for undischarged bit-count builtins.
#print axioms QCore.K2BuiltinBitCounts.unguarded_builtin_stays_unknown
#print axioms QCore.K2BuiltinBitCounts.zero_literal_builtin_stays_unknown
#print axioms QCore.K2BuiltinBitCounts.wrong_edge_builtin_stays_unknown
#print axioms QCore.K2BuiltinBitCounts.mutated_operand_builtin_stays_unknown
#print axioms QCore.K2BuiltinBitCounts.narrowed_operand_builtin_stays_unknown
#print axioms QCore.K2BuiltinBitCounts.nonzero_const_eq_guard_stays_unknown
#print axioms QCore.K2BuiltinBitCounts.unstripped_expect_builtin_stays_unknown
#print axioms QCore.K2BuiltinBitCounts.refused_guarded_builtin_stays_unknown
#print axioms QCore.K2BuiltinBitCounts.open_linkage_unguarded_helper_stays_unknown
#print axioms QCore.K2BuiltinBitCounts.premised_callee_unguarded_caller_stays_unknown

-- Positive controls, function-level composition, and runtime soundness.
#print axioms QCore.K2BuiltinBitCounts.pure_bitwise_loop_certifies_safe
#print axioms QCore.K2BuiltinBitCounts.pure_bitwise_function_clean_is_safe
#print axioms QCore.K2BuiltinBitCounts.pure_bitwise_function_leak_is_unsafe
#print axioms QCore.K2BuiltinBitCounts.safe_function_iff
#print axioms QCore.K2BuiltinBitCounts.any_unguarded_site_prevents_safe
#print axioms QCore.K2BuiltinBitCounts.custody_leak_preserved
#print axioms QCore.K2BuiltinBitCounts.guardedBuiltin_safe_implies_defined

-- Concrete conformance witness.
#print axioms QCore.K2BuiltinBitCounts.concrete_k2_builtin_bit_counts_witness
