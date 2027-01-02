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

import QCore.CallArgumentUncontracted

/-! Audited companion to `W44-CALL-ARGUMENT-UNCONTRACTED`. -/

-- Verdict lattice helpers.
#print axioms QCore.CallArgumentUncontracted.joinStatus_safe_left
#print axioms QCore.CallArgumentUncontracted.joinStatus_safe_right
#print axioms QCore.CallArgumentUncontracted.joinStatus_unknown_never_safe
#print axioms QCore.CallArgumentUncontracted.joinStatus_safe_unknown

-- Parameter position classification.
#print axioms QCore.CallArgumentUncontracted.uncontracted_position_is_uncontracted
#print axioms QCore.CallArgumentUncontracted.uncontracted_position_never_admits
#print axioms QCore.CallArgumentUncontracted.custody_position_never_admits
#print axioms QCore.CallArgumentUncontracted.beyond_position_never_admits
#print axioms QCore.CallArgumentUncontracted.borrowed_position_admits
#print axioms QCore.CallArgumentUncontracted.tail_position_admits

-- Core fail-closed soundness theorems.
#print axioms QCore.CallArgumentUncontracted.uncontracted_admittedActuals_empty
#print axioms QCore.CallArgumentUncontracted.uncontracted_allActualsAdmitted_false
#print axioms QCore.CallArgumentUncontracted.uncontracted_call_never_admitted
#print axioms QCore.CallArgumentUncontracted.uncontracted_call_status_unknown
#print axioms QCore.CallArgumentUncontracted.uncontracted_call_function_never_safe
#print axioms QCore.CallArgumentUncontracted.clean_function_with_uncontracted_call_is_unknown
#print axioms QCore.CallArgumentUncontracted.rule12k_attribution_preserves_unknown

-- Shape-specific negative controls.
#print axioms QCore.CallArgumentUncontracted.scalarMember_uncontracted_never_safe
#print axioms QCore.CallArgumentUncontracted.subscript_uncontracted_never_safe
#print axioms QCore.CallArgumentUncontracted.pointerMember_uncontracted_never_safe
#print axioms QCore.CallArgumentUncontracted.deref_uncontracted_never_safe

-- Positive and custody-position boundary controls.
#print axioms QCore.CallArgumentUncontracted.contracted_borrowed_scalarMember_admits
#print axioms QCore.CallArgumentUncontracted.contracted_borrowed_scalarMember_certifies_safe
#print axioms QCore.CallArgumentUncontracted.contracted_borrowed_subscript_admits
#print axioms QCore.CallArgumentUncontracted.contracted_borrowed_subscript_certifies_safe
#print axioms QCore.CallArgumentUncontracted.contracted_variadic_tail_certifies_safe
#print axioms QCore.CallArgumentUncontracted.summarised_borrowed_certifies_safe
#print axioms QCore.CallArgumentUncontracted.contracted_released_position_stays_unknown

-- Concrete conformance witness.
#print axioms QCore.CallArgumentUncontracted.concrete_call_argument_uncontracted_witness
