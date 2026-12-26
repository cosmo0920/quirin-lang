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

import QCore.DefinedAliasMember
import QCore.Vectors.DefinedAliasMemberVectors

/-! Audited companion to card W44-CALL-RESULT-INDIRECT-DESTINATION (gateway rule 68b). -/

#print axioms QCore.DefinedAliasMember.an_admitted_member_is_one_pointer
#print axioms QCore.DefinedAliasMember.the_decision_fails_closed
#print axioms QCore.DefinedAliasMember.a_non_object_alias_reads_nothing
#print axioms QCore.DefinedAliasMember.another_star_count_reads_nothing
#print axioms QCore.DefinedAliasMember.an_uncontracted_callee_is_refused
#print axioms QCore.DefinedAliasMember.a_callee_releasing_the_record_is_refused
#print axioms QCore.DefinedAliasMember.an_unowned_record_is_refused
#print axioms QCore.DefinedAliasMember.an_overwritten_identity_stays_owed
#print axioms QCore.DefinedAliasMember.a_borrowing_callee_links
#print axioms QCore.Vectors.DefinedAliasMemberVectors.single_pointer_member_vectors_hold
#print axioms QCore.Vectors.DefinedAliasMemberVectors.single_pointer_member_vectors_count
