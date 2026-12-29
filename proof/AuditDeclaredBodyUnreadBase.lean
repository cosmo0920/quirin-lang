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

import QCore.DeclaredBodyUnreadBase

#print axioms QCore.DeclaredBodyUnreadBase.ident_and_designator_are_not_unread
#print axioms QCore.DeclaredBodyUnreadBase.unread_spellings_are_flagged
#print axioms QCore.DeclaredBodyUnreadBase.direct_unread_reaches_at_any_fuel
#print axioms QCore.DeclaredBodyUnreadBase.undeclared_unsummarised_callee_propagates
#print axioms QCore.DeclaredBodyUnreadBase.only_undeclared_unsummarised_callees_propagate
#print axioms QCore.DeclaredBodyUnreadBase.unread_base_no_summary_withdraws
#print axioms QCore.DeclaredBodyUnreadBase.the_old_gate_kept_unread_base_in_force
#print axioms QCore.DeclaredBodyUnreadBase.undefined_keeps_declaration
#print axioms QCore.DeclaredBodyUnreadBase.no_summary_without_unread_base_keeps_declaration
#print axioms QCore.DeclaredBodyUnreadBase.derived_summary_agrees_with_mode_gate
#print axioms QCore.DeclaredBodyUnreadBase.applied_is_always_declared
#print axioms QCore.DeclaredBodyUnreadBase.growing_carried_only_removes
#print axioms QCore.DeclaredBodyUnreadBase.the_unread_base_checksum_is_pinned
#print axioms QCore.DeclaredBodyUnreadBase.a_scalar_store_contradicts_no_borrow
#print axioms QCore.DeclaredBodyUnreadBase.a_contradicting_step_stays_withdrawn
#print axioms QCore.DeclaredBodyUnreadBase.a_declaration_of_more_than_borrows_stays_withdrawn
#print axioms QCore.DeclaredBodyUnreadBase.a_scalar_store_keeps_its_declaration
