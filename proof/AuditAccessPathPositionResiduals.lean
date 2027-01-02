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

import QCore.AccessPathPositionResiduals

/-! Audited parity for card W47-ACCESS-PATH-POSITION-RESIDUALS. -/

#print axioms QCore.AccessPathPositionResiduals.reader_refuses_pointer_arith_cast_deref
#print axioms QCore.AccessPathPositionResiduals.reader_refuses_member_assignment
#print axioms QCore.AccessPathPositionResiduals.reader_refuses_custody_actual
#print axioms QCore.AccessPathPositionResiduals.reader_refuses_uncontracted_actual
#print axioms QCore.AccessPathPositionResiduals.reader_refuses_typed_place_at_custody_actual
#print axioms QCore.AccessPathPositionResiduals.reader_refuses_unlisted
#print axioms QCore.AccessPathPositionResiduals.reader_refusal_is_unknown
#print axioms QCore.AccessPathPositionResiduals.freed_root_never_safe
#print axioms QCore.AccessPathPositionResiduals.maybe_null_root_never_safe
#print axioms QCore.AccessPathPositionResiduals.safe_iff_admitted_and_valid_root
#print axioms QCore.AccessPathPositionResiduals.condition_freed_pointer_not_safe
#print axioms QCore.AccessPathPositionResiduals.return_freed_pointer_not_safe
#print axioms QCore.AccessPathPositionResiduals.condition_pointer_arith_cast_deref_not_safe
#print axioms QCore.AccessPathPositionResiduals.return_pointer_arith_cast_deref_not_safe
#print axioms QCore.AccessPathPositionResiduals.condition_member_assignment_not_safe
#print axioms QCore.AccessPathPositionResiduals.custody_place_actual_not_safe
#print axioms QCore.AccessPathPositionResiduals.clean_scalar_member_read_condition_safe
#print axioms QCore.AccessPathPositionResiduals.clean_scalar_member_read_return_safe
#print axioms QCore.AccessPathPositionResiduals.clean_scalar_member_read_borrowed_actual_safe
#print axioms QCore.AccessPathPositionResiduals.typed_call_free_plan_refused_never_kept
#print axioms QCore.AccessPathPositionResiduals.typed_call_free_plan_requires_witness
#print axioms QCore.AccessPathPositionResiduals.typed_call_free_plan_kept_implies_desugared_and_witness
