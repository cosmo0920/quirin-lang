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

import QCore.MemberVoidSetterFormal

/-! Card **MEMBER-CLOSURE-VOID-POINTER-SETTER-FORMAL** (gateway rule 12n,
amended in place): a `void *` formal stored into a callback member reads every
actual its calls hand it there. A formal, an unresolved actual, a member read
whose own set is open, an address-taken setter or a written formal opens the
store; a closed store is closed only over designators, nulls and closed member
reads, and holds every candidate they carry. Which actual is which, and that
every call's actual at the position is recorded, is the reading's extraction
premise (rule 28), not modelled here. -/

#print axioms QCore.MemberVoidSetterFormal.a_formal_actual_opens
#print axioms QCore.MemberVoidSetterFormal.an_other_actual_opens
#print axioms QCore.MemberVoidSetterFormal.an_open_member_read_opens
#print axioms QCore.MemberVoidSetterFormal.an_address_taken_setter_opens
#print axioms QCore.MemberVoidSetterFormal.a_written_formal_opens
#print axioms QCore.MemberVoidSetterFormal.closed_only_over_resolved_actuals
#print axioms QCore.MemberVoidSetterFormal.every_designator_is_a_candidate
#print axioms QCore.MemberVoidSetterFormal.every_member_candidate_is_a_candidate
#print axioms QCore.MemberVoidSetterFormal.vectors_hold
#print axioms QCore.MemberVoidSetterFormal.another_units_static_opens
#print axioms QCore.MemberVoidSetterFormal.closed_only_when_unique
#print axioms QCore.MemberVoidSetterFormal.static_vectors_hold
