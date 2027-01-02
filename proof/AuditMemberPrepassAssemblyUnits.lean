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

import QCore.MemberPrepassAssemblyUnits

/-! Audited companion to MEMBER-PREPASS-ASSEMBLY-UNITS (gateway rule 12n,
amended in place): assembly units (`.S`, `.s`) and other non-whole-text-C++
units are never skipped by the member pre-pass under C's token-naming premise;
every such unit is recorded as unread without scoping and opens every member,
whether or not its `-E` text names a watched token. -/

#print axioms QCore.MemberPrepassAssemblyUnits.non_whole_text_never_skipped
#print axioms QCore.MemberPrepassAssemblyUnits.assembly_never_skipped
#print axioms QCore.MemberPrepassAssemblyUnits.non_whole_text_reading_is_unread
#print axioms QCore.MemberPrepassAssemblyUnits.silent_assembly_unit_opens_every_member
#print axioms QCore.MemberPrepassAssemblyUnits.naming_assembly_unit_opens_every_member
#print axioms QCore.MemberPrepassAssemblyUnits.assembly_unit_with_hidden_offset_stores_never_closes
#print axioms QCore.MemberPrepassAssemblyUnits.whole_text_cxx_silent_keeps_run_set
#print axioms QCore.MemberPrepassAssemblyUnits.whole_text_cxx_naming_other_token_closes_unrelated_member
#print axioms QCore.MemberPrepassAssemblyUnits.closed_run_contains_no_assembly_unit
#print axioms QCore.MemberPrepassAssemblyUnits.closed_run_covers_every_store_without_assembly_premise
#print axioms QCore.MemberPrepassAssemblyUnits.action_decision_table_holds
