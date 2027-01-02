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

import QCore.AliasCalleeBorrowedClosure

/-! Audited companion to W47-ALIAS-CALLEE-BORROWED-CLOSURE (gateway rules 5b, 10l, 10o). -/

-- Fail-closed binding theorems.
#print axioms QCore.AliasCalleeBorrowedClosure.binding_event_refuses_never_bound
#print axioms QCore.AliasCalleeBorrowedClosure.uncontracted_call_binds_formal
#print axioms QCore.AliasCalleeBorrowedClosure.address_taken_binds_formal
#print axioms QCore.AliasCalleeBorrowedClosure.released_call_binds_formal
#print axioms QCore.AliasCalleeBorrowedClosure.non_borrowed_custody_binds_formal
#print axioms QCore.AliasCalleeBorrowedClosure.reassigned_from_call_binds_formal
#print axioms QCore.AliasCalleeBorrowedClosure.unreadable_function_never_admits
#print axioms QCore.AliasCalleeBorrowedClosure.joined_never_bound_is_fail_closed
#print axioms QCore.AliasCalleeBorrowedClosure.bound_formal_access_is_fail_closed

-- Positive control theorems.
#print axioms QCore.AliasCalleeBorrowedClosure.borrowed_only_formal_stays_never_bound
#print axioms QCore.AliasCalleeBorrowedClosure.concrete_borrowed_call_then_member_store_is_safe

-- Soundness witness.
#print axioms QCore.AliasCalleeBorrowedClosure.uncontracted_callee_soundness_witness
