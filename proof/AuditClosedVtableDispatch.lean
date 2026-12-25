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

import QCore.ClosedVtableDispatch

/-! Audited companion to Unblock Card U9 (§C04.19.4 closed vtable dispatch,
`resource_vtable_invoked`). -/

#print axioms QCore.ClosedVtableDispatch.ImplVerdict.join_comm
#print axioms QCore.ClosedVtableDispatch.ImplVerdict.join_assoc
#print axioms QCore.ClosedVtableDispatch.ImplVerdict.join_idem
#print axioms QCore.ClosedVtableDispatch.ImplVerdict.join_rank_ge_left
#print axioms QCore.ClosedVtableDispatch.ImplVerdict.join_rank_ge_right
#print axioms QCore.ClosedVtableDispatch.joinList_eq_safe_iff
#print axioms QCore.ClosedVtableDispatch.joinList_eq_unsafe_iff
#print axioms QCore.ClosedVtableDispatch.joinList_eq_unknown_iff
#print axioms QCore.ClosedVtableDispatch.closed_all_safe_discharges
#print axioms QCore.ClosedVtableDispatch.closed_safe_iff
#print axioms QCore.ClosedVtableDispatch.closed_any_unknown_not_safe
#print axioms QCore.ClosedVtableDispatch.closed_any_unknown_refuses
#print axioms QCore.ClosedVtableDispatch.closed_any_unsafe_propagates
#print axioms QCore.ClosedVtableDispatch.open_scope_refuses
#print axioms QCore.ClosedVtableDispatch.open_scope_never_safe
#print axioms QCore.ClosedVtableDispatch.closed_empty_refuses
#print axioms QCore.ClosedVtableDispatch.closed_empty_never_safe
#print axioms QCore.ClosedVtableDispatch.adding_unverified_never_safe_cons
#print axioms QCore.ClosedVtableDispatch.adding_unverified_never_safe_append
#print axioms QCore.ClosedVtableDispatch.adding_unverified_never_promotes_unknown
#print axioms QCore.ClosedVtableDispatch.closed_monotone_nonempty
#print axioms QCore.ClosedVtableDispatch.adding_any_impl_never_promotes_nonempty_unknown
#print axioms QCore.ClosedVtableDispatch.decision_reason_discharged_iff
#print axioms QCore.ClosedVtableDispatch.decision_vectors_hold
#print axioms QCore.ClosedVtableDispatch.decision_vectors_count
