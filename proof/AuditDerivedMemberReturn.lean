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

import QCore.DerivedMemberReturn

/-! Card **R135-3** (gateway rule **119**): derived pointer-member, decayed
fixed-size scalar array-member, and `&local->field` returns
(`crates/qcore-c-gateway/src/derived_member_return.rs`).

Audits:
* ordinary CFGs keep refusing derived member returns
  (`ordinary_cfg_refuses_derived_member`);
* stack-local `.` addresses, union members, and non-pointer/pointer-array
  returns stay refused (`stack_local_address_refused`, `union_member_refused`,
  `non_pointer_return_refused`);
* tracked local allocations never satisfy `cleanDerivedBase`
  (`tracked_allocation_never_clean`);
* unguarded `&local->field` and null-joined bases stay refused
  (`unguarded_address_of_member_refused`, `null_joined_refused`);
* multi-formal exits publish no summary (`multi_formal_exits_refused`);
* every published summary is `Derived(Borrowed, nullable)` and never `Owned`,
  and callers attempting to free its result are refused
  (`published_summary_is_borrowed_never_owned`,
  `caller_free_of_derived_member_refused`). -/

#print axioms QCore.DerivedMemberReturn.ordinary_cfg_refuses_derived_member
#print axioms QCore.DerivedMemberReturn.stack_local_address_refused
#print axioms QCore.DerivedMemberReturn.union_member_refused
#print axioms QCore.DerivedMemberReturn.non_pointer_return_refused
#print axioms QCore.DerivedMemberReturn.tracked_allocation_never_clean
#print axioms QCore.DerivedMemberReturn.unguarded_address_of_member_refused
#print axioms QCore.DerivedMemberReturn.null_joined_refused
#print axioms QCore.DerivedMemberReturn.multi_formal_exits_refused
#print axioms QCore.DerivedMemberReturn.published_summary_is_borrowed_never_owned
#print axioms QCore.DerivedMemberReturn.caller_free_of_derived_member_refused
#print axioms QCore.DerivedMemberReturn.offset_confirmation_needs_member_confirmation
#print axioms QCore.DerivedMemberReturn.non_literal_offset_refused
#print axioms QCore.DerivedMemberReturn.non_addition_offset_refused
#print axioms QCore.DerivedMemberReturn.ordinary_cfg_refuses_member_offset
#print axioms QCore.DerivedMemberReturn.member_offset_classifies_as_member1
#print axioms QCore.DerivedMemberReturn.pointer_conversion_needs_member_confirmation
#print axioms QCore.DerivedMemberReturn.non_bitcast_pointer_conversion_refused
#print axioms QCore.DerivedMemberReturn.non_pointer_bitcast_refused
#print axioms QCore.DerivedMemberReturn.ordinary_cfg_refuses_pointer_conversion
#print axioms QCore.DerivedMemberReturn.pointer_conversion_refuses_caller_free
#print axioms QCore.DerivedMemberReturn.indexed_address_confirmation_needs_member_confirmation
#print axioms QCore.DerivedMemberReturn.non_subscript_indexed_address_refused
#print axioms QCore.DerivedMemberReturn.impure_or_non_integer_index_refused
#print axioms QCore.DerivedMemberReturn.ordinary_cfg_refuses_indexed_address
#print axioms QCore.DerivedMemberReturn.indexed_address_classifies_as_address_of_member
#print axioms QCore.DerivedMemberReturn.unguarded_indexed_address_refused
#print axioms QCore.DerivedMemberReturn.tracked_allocation_indexed_address_refused
#print axioms QCore.DerivedMemberReturn.member_address_never_publishes_none
#print axioms QCore.DerivedMemberReturn.indexed_address_refuses_caller_free
