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

import QCore.NumericArithmeticBoundary

/-! Audited companion to CG20-NUMERIC-CORPUS-CENSUS. -/

#print axioms QCore.NumericArithmeticBoundary.functionVerdict_eq_safe_iff
#print axioms QCore.NumericArithmeticBoundary.refused_nonempty_yields_unknown
#print axioms QCore.NumericArithmeticBoundary.non_discharged_obligation_yields_unknown
#print axioms QCore.NumericArithmeticBoundary.open_obligation_not_safe
#print axioms QCore.NumericArithmeticBoundary.violated_obligation_not_safe
#print axioms QCore.NumericArithmeticBoundary.unguarded_signed_add_open
#print axioms QCore.NumericArithmeticBoundary.unguarded_signed_add_not_safe
#print axioms QCore.NumericArithmeticBoundary.unguarded_signed_div_open
#print axioms QCore.NumericArithmeticBoundary.unguarded_signed_div_not_safe
#print axioms QCore.NumericArithmeticBoundary.unguarded_signed_shl_open
#print axioms QCore.NumericArithmeticBoundary.unguarded_signed_shl_not_safe
#print axioms QCore.NumericArithmeticBoundary.int32_unguarded_add_unknown
#print axioms QCore.NumericArithmeticBoundary.int32_unguarded_div_unknown
#print axioms QCore.NumericArithmeticBoundary.int32_unguarded_shl_unknown
#print axioms QCore.NumericArithmeticBoundary.int32_const_overflow_violated_unknown
#print axioms QCore.NumericArithmeticBoundary.int32_const_div_by_zero_violated_unknown
#print axioms QCore.NumericArithmeticBoundary.int32_const_invalid_shift_violated_unknown
#print axioms QCore.NumericArithmeticBoundary.int32_const_in_range_add_and_div_certifies_safe
#print axioms QCore.NumericArithmeticBoundary.int32_positive_control_no_concrete_fault
#print axioms QCore.NumericArithmeticBoundary.numeric_arithmetic_boundary_soundness
