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

import QCore.ReturnAccessOperands

/-! Audited companion to card W43-RETURN-ACCESS-OPERANDS. -/

#print axioms QCore.ReturnAccessOperands.qualifier_vectors_hold
#print axioms QCore.ReturnAccessOperands.declarator_vectors_hold
#print axioms QCore.ReturnAccessOperands.return_vectors_hold
#print axioms QCore.ReturnAccessOperands.volatile_pointer_qualifier_rejected
#print axioms QCore.ReturnAccessOperands.atomic_pointer_qualifier_rejected
#print axioms QCore.ReturnAccessOperands.rejected_declarator_never_admits_return
#print axioms QCore.ReturnAccessOperands.pointer_return_through_bound_root_refused
#print axioms QCore.ReturnAccessOperands.tracked_nullable_or_unresolved_binding_refused
#print axioms QCore.ReturnAccessOperands.widened_rooted_refused_or_ineligible_bound_scalar_refused
#print axioms QCore.ReturnAccessOperands.admitted_return_preserves_custody
