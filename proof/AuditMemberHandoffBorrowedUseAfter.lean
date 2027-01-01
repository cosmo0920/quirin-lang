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

import QCore.MemberHandoffBorrowedUseAfter

/-! Card **MEMBER-EFFECT-STORES-BORROWED-USE-AFTER**: audit of admitting
strictly borrowed post-store uses of a handed-off member place (`P->F`)
while keeping post-store release, consume, out-slot, rebind/overwrite,
alias/copy escape, uncontracted/indirect calls, intervening formal releases
or aliasing writes, and pre-store non-null-test uses fail-closed. -/

#print axioms QCore.MemberHandoffBorrowedUseAfter.decidePostStoreStmt_none_iff
#print axioms QCore.MemberHandoffBorrowedUseAfter.decidePostStoreTrace_none_iff
#print axioms QCore.MemberHandoffBorrowedUseAfter.admitted_stmt_preserves_sound
#print axioms QCore.MemberHandoffBorrowedUseAfter.post_store_trace_preserves_custody_and_non_dangling
#print axioms QCore.MemberHandoffBorrowedUseAfter.borrowed_call_no_alias_admitted
#print axioms QCore.MemberHandoffBorrowedUseAfter.borrowed_call_alias_discarded_admitted
#print axioms QCore.MemberHandoffBorrowedUseAfter.borrowed_field_access_admitted
#print axioms QCore.MemberHandoffBorrowedUseAfter.null_test_admitted
#print axioms QCore.MemberHandoffBorrowedUseAfter.release_place_refused
#print axioms QCore.MemberHandoffBorrowedUseAfter.consume_place_refused
#print axioms QCore.MemberHandoffBorrowedUseAfter.out_slot_refused
#print axioms QCore.MemberHandoffBorrowedUseAfter.rebind_place_refused
#print axioms QCore.MemberHandoffBorrowedUseAfter.copy_escape_refused
#print axioms QCore.MemberHandoffBorrowedUseAfter.alias_return_escaped_refused
#print axioms QCore.MemberHandoffBorrowedUseAfter.uncontracted_call_refused
#print axioms QCore.MemberHandoffBorrowedUseAfter.indirect_call_refused
#print axioms QCore.MemberHandoffBorrowedUseAfter.subscript_access_refused
#print axioms QCore.MemberHandoffBorrowedUseAfter.deep_field_hop_refused
#print axioms QCore.MemberHandoffBorrowedUseAfter.intervening_release_formal_refused
#print axioms QCore.MemberHandoffBorrowedUseAfter.intervening_consume_formal_refused
#print axioms QCore.MemberHandoffBorrowedUseAfter.intervening_alias_formal_refused
#print axioms QCore.MemberHandoffBorrowedUseAfter.intervening_uncontracted_call_refused
#print axioms QCore.MemberHandoffBorrowedUseAfter.intervening_indirect_member_call_refused
#print axioms QCore.MemberHandoffBorrowedUseAfter.intervening_aliasing_write_refused
#print axioms QCore.MemberHandoffBorrowedUseAfter.pre_store_non_null_use_still_refused
#print axioms QCore.MemberHandoffBorrowedUseAfter.refused_post_store_trace_never_safe
#print axioms QCore.MemberHandoffBorrowedUseAfter.possibly_null_unguarded_use_refused
#print axioms QCore.MemberHandoffBorrowedUseAfter.null_check_only_refuses_more
#print axioms QCore.MemberHandoffBorrowedUseAfter.non_null_value_keeps_the_decision
#print axioms QCore.MemberHandoffBorrowedUseAfter.admitted_uses_never_dereference_null
