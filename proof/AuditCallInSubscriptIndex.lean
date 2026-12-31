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

import QCore.CallInSubscriptIndex
import QCore.Vectors.CallInSubscriptIndexVectors

/-! Audited companion to K7-CALL-IN-SUBSCRIPT-INDEX. -/

#print axioms QCore.Vectors.CallInSubscriptIndexVectors.decide_vectors_hold
#print axioms QCore.CallInSubscriptIndex.admitted_iff_all_premises
#print axioms QCore.CallInSubscriptIndex.non_scalar_return_is_refused
#print axioms QCore.CallInSubscriptIndex.non_single_direct_subscript_call_is_refused
#print axioms QCore.CallInSubscriptIndex.non_scalar_call_is_refused
#print axioms QCore.CallInSubscriptIndex.refused_read_is_refused
#print axioms QCore.CallInSubscriptIndex.non_none_return_mode_is_refused
#print axioms QCore.CallInSubscriptIndex.non_borrowed_formal_is_refused
#print axioms QCore.CallInSubscriptIndex.effectful_or_held_callee_is_refused
#print axioms QCore.CallInSubscriptIndex.run_identities
#print axioms QCore.CallInSubscriptIndex.checks_identities
#print axioms QCore.CallInSubscriptIndex.call_before_read_preserves_state_and_read_check
#print axioms QCore.CallInSubscriptIndex.call_checks_execute_before_read
#print axioms QCore.CallInSubscriptIndex.releasing_call_does_not_commute
#print axioms QCore.CallInSubscriptIndex.scalar_return_escapes_nothing
